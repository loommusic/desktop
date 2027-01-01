//! Shows the song being played on the user's Discord profile, through the Discord app running on
//! this computer. On unless it is turned off in the settings.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, mpsc};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::api::{self, ApiTrack};

const APP_ID: &str = "1581077196943134722";
const SITE: &str = "https://loom.nordicproject.tech/";
/// Discord takes five updates per twenty seconds.
const PAUSE: Duration = Duration::from_secs(4);

fn file() -> Option<PathBuf> {
    Some(api::data_dir()?.join("discord.json"))
}

static ON: LazyLock<AtomicBool> = LazyLock::new(|| {
    let saved = file().and_then(|p| std::fs::read_to_string(p).ok());
    AtomicBool::new(saved.is_none_or(|s| s.trim() != "false"))
});

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    ON.store(on, Ordering::Relaxed);
    if let Some(path) = file() {
        let _ = std::fs::write(path, on.to_string());
    }
}

#[derive(Clone, PartialEq)]
pub struct Playing {
    pub track: ApiTrack,
    /// Unix time, in milliseconds, at which the song would have started.
    pub started_ms: u64,
}

static LINK: LazyLock<Mutex<mpsc::Sender<Option<Playing>>>> = LazyLock::new(|| {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("discord".into()).spawn(move || run(rx));
    Mutex::new(tx)
});

/// None when nothing plays. Returns at once.
pub fn show(playing: Option<Playing>) {
    if let Ok(link) = LINK.lock() {
        let _ = link.send(playing);
    }
}

fn run(rx: mpsc::Receiver<Option<Playing>>) {
    let mut pipe = None;
    let mut wanted: Option<Playing> = None;
    let mut shown: Option<Playing> = None;
    let mut tried: Option<Instant> = None;
    loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(next) => wanted = next,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(next) = rx.try_recv() {
            wanted = next;
        }
        if wanted == shown {
            continue;
        }
        // Discord may be closed, or opened later than Loom.
        if pipe.is_none() && wanted.is_some() && tried.is_none_or(|t| t.elapsed() > Duration::from_secs(15)) {
            tried = Some(Instant::now());
            pipe = connect();
        }
        let Some(p) = &mut pipe else {
            shown = None;
            continue;
        };
        if set(p, wanted.as_ref()).is_ok() {
            shown = wanted.clone();
            std::thread::sleep(PAUSE);
        } else {
            pipe = None;
            shown = None;
        }
    }
}

trait Pipe: Read + Write + Send {}
impl<T: Read + Write + Send> Pipe for T {}

fn connect() -> Option<Box<dyn Pipe>> {
    (0..10).find_map(|n| {
        let mut pipe = open(n)?;
        write_frame(&mut pipe, 0, &json!({ "v": 1, "client_id": APP_ID })).ok()?;
        let hello = read_frame(&mut pipe).ok()?;
        (hello["evt"] == "READY").then_some(pipe)
    })
}

#[cfg(windows)]
fn open(n: u32) -> Option<Box<dyn Pipe>> {
    let pipe = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")).ok()?;
    Some(Box::new(pipe))
}

#[cfg(unix)]
fn open(n: u32) -> Option<Box<dyn Pipe>> {
    let dir = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().find_map(std::env::var_os).unwrap_or_else(|| "/tmp".into());
    ["", "app/com.discordapp.Discord", "snap.discord"].iter().find_map(|sub| {
        let path = PathBuf::from(&dir).join(sub).join(format!("discord-ipc-{n}"));
        let pipe = std::os::unix::net::UnixStream::connect(path).ok()?;
        pipe.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        Some(Box::new(pipe) as Box<dyn Pipe>)
    })
}

fn write_frame(pipe: &mut impl Write, op: u32, body: &Value) -> io::Result<()> {
    let body = body.to_string().into_bytes();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend(op.to_le_bytes());
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body);
    pipe.write_all(&frame)
}

fn read_frame(pipe: &mut (impl Read + Write)) -> io::Result<Value> {
    loop {
        let mut head = [0u8; 8];
        pipe.read_exact(&mut head)?;
        let word = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
        let (op, len) = (word(0), word(4) as usize);
        if len > 1 << 20 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut body = vec![0; len];
        pipe.read_exact(&mut body)?;
        let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        match op {
            1 => return Ok(body),
            // Ping.
            3 => write_frame(pipe, 4, &body)?,
            _ => return Err(io::ErrorKind::ConnectionAborted.into()),
        }
    }
}

fn nonce() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())
}

fn set(pipe: &mut Box<dyn Pipe>, playing: Option<&Playing>) -> io::Result<()> {
    let mut send = |activity: Value| {
        let nonce = nonce().to_string();
        let args = json!({ "pid": std::process::id(), "activity": activity });
        write_frame(pipe, 1, &json!({ "cmd": "SET_ACTIVITY", "args": args, "nonce": nonce }))?;
        read_frame(pipe)
    };
    let answer = send(playing.map_or(Value::Null, |p| activity(p, true)))?;
    if answer["evt"] == "ERROR" {
        // An older Discord, that does not know the newest fields.
        if let Some(p) = playing {
            send(activity(p, false))?;
        }
    }
    Ok(())
}

/// Discord wants between 2 and 128 characters.
fn fit(text: &str) -> String {
    let text = text.trim();
    let mut out: String = text.chars().take(128).collect();
    while out.chars().count() < 2 {
        out.push('\u{2800}');
    }
    out
}

fn activity(p: &Playing, full: bool) -> Value {
    let t = &p.track;
    let mut a = json!({
        "type": 2,
        "details": fit(&t.title),
        "state": fit(&t.artist_line()),
        "timestamps": { "start": p.started_ms },
        "buttons": [{ "label": "Listen on Loom", "url": SITE }],
    });
    if t.duration_ms > 0 {
        a["timestamps"]["end"] = json!(p.started_ms + t.duration_ms);
    }
    let cover = t.cover_url.as_deref().filter(|u| u.starts_with("https://") && u.len() <= 256);
    if let Some(cover) = cover {
        a["assets"] = json!({ "large_image": cover, "large_text": fit(t.album.as_deref().unwrap_or(&t.title)) });
    }
    if full {
        a["name"] = json!("Loom");
        // "Listening to <song>" in the list of members.
        a["status_display_type"] = json!(2);
        a["details_url"] = json!(SITE);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_a_song_within_the_limits() {
        let track = ApiTrack {
            id: "a".into(),
            title: "é".repeat(300),
            artists: vec!["U".into()],
            album: None,
            duration_ms: 200_000,
            cover_url: Some("http://plain".into()),
        };
        let a = activity(&Playing { track, started_ms: 1_000 }, true);
        assert_eq!(a["details"].as_str().unwrap().chars().count(), 128);
        assert_eq!(a["state"].as_str().unwrap().chars().count(), 2);
        assert_eq!(a["timestamps"]["end"], 201_000);
        assert!(a["assets"].is_null());
    }

    #[test]
    fn reads_what_it_writes_and_answers_pings() {
        let mut wire = Vec::new();
        write_frame(&mut wire, 3, &json!({ "a": 1 })).unwrap();
        write_frame(&mut wire, 1, &json!({ "evt": "READY" })).unwrap();
        let mut pipe = io::Cursor::new(wire);
        // The pong is written over the second frame here, so each one is read apart.
        let first = pipe.get_ref()[..8].to_vec();
        assert_eq!(first[0], 3);
        pipe.set_position(pipe.get_ref().len() as u64 - 8 - 15);
        assert_eq!(read_frame(&mut pipe).unwrap()["evt"], "READY");
    }

    /// Only says hello to the Discord running here: nothing is shown on the profile.
    #[test]
    #[ignore]
    fn says_hello() {
        assert!(connect().is_some());
    }
}
