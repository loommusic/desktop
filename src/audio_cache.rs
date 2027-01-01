//! Complete songs kept on this computer: they start at once, online or not. The least recently
//! played ones make room for new ones.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::api::{self, ApiTrack};
use crate::youtube;

pub const GB: u64 = 1024 * 1024 * 1024;
pub const LIMITS: [u64; 4] = [GB, 2 * GB, 5 * GB, 10 * GB];
const DAY: u64 = 24 * 60 * 60;

#[derive(Clone, Serialize, Deserialize)]
struct Song {
    track: ApiTrack,
    file: String,
    #[serde(default)]
    video_id: String,
    bytes: u64,
    added_at: u64,
    last_used: u64,
    /// False for songs saved ahead and never played: they leave first.
    #[serde(default)]
    played: bool,
    /// Last time the server was asked for a corrected version of this song.
    #[serde(default)]
    checked_at: u64,
}

#[derive(Serialize, Deserialize)]
struct Store {
    limit: u64,
    save_ahead: bool,
    songs: Vec<Song>,
    #[serde(skip)]
    playing: String,
    #[serde(skip)]
    dir: PathBuf,
}

/// What a play needs to know about its audio.
pub struct Loaded {
    pub bytes: Vec<u8>,
    pub video_id: String,
    pub duration_ms: u64,
    pub partial: bool,
    pub artists: Vec<String>,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| {
    let dir = api::data_dir().unwrap_or_else(std::env::temp_dir).join("audio");
    Mutex::new(Store::open(dir))
});
static REVISION: AtomicU64 = AtomicU64::new(1);
/// Songs being downloaded: a second request for one of them waits instead of downloading it again.
static BUSY: LazyLock<(Mutex<HashSet<String>>, Condvar)> = LazyLock::new(Default::default);

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Store {
    fn open(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        let mut store = std::fs::read_to_string(dir.join("index.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Store>(&s).ok())
            .unwrap_or(Store { limit: 2 * GB, save_ahead: true, songs: Vec::new(), playing: String::new(), dir: PathBuf::new() });
        store.dir = dir;
        store.songs.retain(|s| file_len(&store.dir.join(&s.file)) == s.bytes);
        // Files left by a write that never finished.
        for entry in std::fs::read_dir(&store.dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name != "index.json" && !store.songs.iter().any(|s| s.file == name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        store
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string(self) {
            let tmp = self.dir.join("index.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(tmp, self.dir.join("index.json"));
            }
        }
        REVISION.fetch_add(1, Ordering::Relaxed);
    }

    fn used(&self) -> u64 {
        self.songs.iter().map(|s| s.bytes).sum()
    }

    fn remove(&mut self, id: &str) {
        if let Some(i) = self.songs.iter().position(|s| s.track.id == id) {
            let _ = std::fs::remove_file(self.dir.join(&self.songs.remove(i).file));
        }
    }

    fn evict(&mut self, keep: &str) {
        while self.used() > self.limit {
            let Some(id) = self
                .songs
                .iter()
                .filter(|s| s.track.id != keep && s.track.id != self.playing)
                .min_by_key(|s| (s.played, s.last_used))
                .map(|s| s.track.id.clone())
            else {
                break;
            };
            self.remove(&id);
        }
    }

    fn insert(&mut self, track: &ApiTrack, bytes: &[u8], video_id: &str) {
        let t = now();
        // A new name each time: replacing a song never touches a file being read.
        let file = format!("{:016x}-{t:x}.audio", api::stable_hash(&track.id));
        let tmp = self.dir.join("song.tmp");
        if std::fs::write(&tmp, bytes).is_err() || std::fs::rename(&tmp, self.dir.join(&file)).is_err() {
            return;
        }
        let old = self.songs.iter().find(|s| s.track.id == track.id).cloned();
        if old.as_ref().is_some_and(|o| o.file == file) {
            self.songs.retain(|s| s.track.id != track.id);
        } else {
            self.remove(&track.id);
        }
        self.songs.push(Song {
            track: track.clone(),
            file,
            video_id: video_id.to_string(),
            bytes: bytes.len() as u64,
            added_at: old.as_ref().map_or(t, |o| o.added_at),
            last_used: t,
            played: old.is_some_and(|o| o.played),
            checked_at: t,
        });
        self.evict(&track.id);
        self.save();
    }
}

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

/// Changes each time a song comes or goes.
pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

/// Most recently added first.
pub fn tracks() -> Vec<ApiTrack> {
    let mut songs: Vec<(u64, ApiTrack)> = lock(&STORE).songs.iter().map(|s| (s.added_at, s.track.clone())).collect();
    songs.reverse();
    songs.sort_by_key(|s| std::cmp::Reverse(s.0));
    songs.into_iter().map(|s| s.1).collect()
}

pub fn used_bytes() -> u64 {
    lock(&STORE).used()
}

/// Space taken by songs saved ahead and not played yet.
pub fn ahead_bytes() -> u64 {
    lock(&STORE).songs.iter().filter(|s| !s.played).map(|s| s.bytes).sum()
}

pub fn limit() -> u64 {
    lock(&STORE).limit
}

pub fn set_limit(bytes: u64) {
    let mut s = lock(&STORE);
    s.limit = bytes;
    s.evict("");
    s.save();
}

pub fn save_ahead() -> bool {
    lock(&STORE).save_ahead
}

pub fn set_save_ahead(on: bool) {
    let mut s = lock(&STORE);
    s.save_ahead = on;
    s.save();
}

/// Songs saved ahead never push out the ones already listened to.
pub fn has_room_ahead() -> bool {
    let s = lock(&STORE);
    s.save_ahead && s.used() < s.limit / 10 * 7
}

pub fn contains(id: &str) -> bool {
    lock(&STORE).songs.iter().any(|s| s.track.id == id)
}

pub fn remove(id: &str) {
    let mut s = lock(&STORE);
    s.remove(id);
    s.save();
}

pub fn clear() {
    let mut s = lock(&STORE);
    for song in std::mem::take(&mut s.songs) {
        let _ = std::fs::remove_file(s.dir.join(song.file));
    }
    s.save();
}

pub fn mark_playing(id: &str) {
    let mut s = lock(&STORE);
    s.playing = id.to_string();
    if let Some(song) = s.songs.iter_mut().find(|s| s.track.id == id) {
        song.played = true;
        song.last_used = now();
        s.save();
    }
}

fn read(token: &str, track: &ApiTrack) -> Option<Loaded> {
    let (path, song) = {
        let s = lock(&STORE);
        let song = s.songs.iter().find(|s| s.track.id == track.id)?.clone();
        (s.dir.join(&song.file), song)
    };
    let bytes = std::fs::read(path).ok().filter(|b| b.len() as u64 == song.bytes);
    let Some(bytes) = bytes else {
        remove(&track.id);
        return None;
    };
    if now().saturating_sub(song.checked_at) > DAY {
        recheck(token, track);
    }
    Some(Loaded { bytes, video_id: song.video_id, duration_ms: song.track.duration_ms, partial: false, artists: song.track.artists })
}

/// Once a day at most, looks for a corrected version. It is used from the next play on.
fn recheck(token: &str, track: &ApiTrack) {
    if let Some(song) = lock(&STORE).songs.iter_mut().find(|s| s.track.id == track.id) {
        song.checked_at = now();
    }
    let (token, track) = (token.to_string(), track.clone());
    std::thread::spawn(move || {
        if let Some(bytes) = api::fetch_audio_override(&token, &track) {
            lock(&STORE).insert(&track, &bytes, "");
        }
    });
}

struct Turn(String);

impl Turn {
    fn take(id: &str) -> Turn {
        let mut busy = lock(&BUSY.0);
        while busy.contains(id) {
            busy = BUSY.1.wait(busy).unwrap_or_else(|e| e.into_inner());
        }
        busy.insert(id.to_string());
        Turn(id.to_string())
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        lock(&BUSY.0).remove(&self.0);
        BUSY.1.notify_all();
    }
}

/// The audio of a song: from this computer, else from the network. Blocks: call it off the UI thread.
pub fn load(token: &str, track: &ApiTrack, video_id: Option<String>, quality: &str) -> Result<Loaded, String> {
    if let Some(hit) = read(token, track) {
        return Ok(hit);
    }
    let _turn = Turn::take(&track.id);
    if let Some(hit) = read(token, track) {
        return Ok(hit);
    }
    let loaded = download(token, track, video_id, quality)?;
    if !loaded.partial {
        let mut full = track.clone();
        if loaded.artists.len() > full.artists.len() {
            full.artists = loaded.artists.clone();
        }
        if full.duration_ms == 0 {
            full.duration_ms = loaded.duration_ms;
        }
        lock(&STORE).insert(&full, &loaded.bytes, &loaded.video_id);
    }
    Ok(loaded)
}

fn download(token: &str, track: &ApiTrack, video_id: Option<String>, quality: &str) -> Result<Loaded, String> {
    // A version uploaded by hand on the server wins. Both are fetched at once, to save a wait.
    let (found, corrected) = mpsc::channel();
    let (sent, resolved) = mpsc::channel();
    {
        let (token, track) = (token.to_string(), track.clone());
        std::thread::spawn(move || found.send(api::fetch_audio_override(&token, &track)));
    }
    {
        let (track, quality) = (track.clone(), quality.to_string());
        std::thread::spawn(move || sent.send(youtube::resolve_track_audio_with_fallback(&track, video_id, &quality)));
    }
    let from_server = |bytes| Loaded { bytes, video_id: String::new(), duration_ms: track.duration_ms, partial: false, artists: Vec::new() };
    if let Ok(Some(bytes)) = corrected.recv_timeout(Duration::from_secs(8)) {
        return Ok(from_server(bytes));
    }
    let error = match resolved.recv() {
        Ok(Ok((vid, audio, bytes, artists))) => {
            return Ok(Loaded { bytes, video_id: vid, duration_ms: audio.duration_ms, partial: audio.is_partial_preview, artists });
        }
        Ok(Err(e)) => e,
        Err(_) => "Could not play this track.".to_string(),
    };
    if !track.id.starts_with("yt:") {
        if let Ok(stream) = api::resolve_track_stream(token, &track.id, quality) {
            if let Ok(bytes) = youtube::download_direct_url(&stream.url, stream.headers.as_ref()) {
                return Ok(from_server(bytes));
            }
        }
    }
    Err(error)
}

pub fn format_size(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    let gb = mb / 1024.0;
    if mb < 1000.0 {
        format!("{mb:.0} MB")
    } else if gb % 1.0 < 0.05 {
        format!("{gb:.0} GB")
    } else {
        format!("{gb:.1} GB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> ApiTrack {
        ApiTrack { id: id.into(), title: id.into(), artists: vec![], album: None, duration_ms: 1000, cover_url: None }
    }

    fn ids(s: &Store) -> Vec<&str> {
        s.songs.iter().map(|s| s.track.id.as_str()).collect()
    }

    #[test]
    fn survives_a_restart_and_drops_broken_files() {
        let dir = std::env::temp_dir().join(format!("loom-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Store::open(dir.clone());
        for id in ["a", "b", "c"] {
            s.insert(&track(id), &[7; 100], "vid");
        }
        std::fs::write(dir.join(&s.songs[1].file), [7; 3]).unwrap();
        std::fs::write(dir.join("song.tmp"), [7; 3]).unwrap();
        let mut again = Store::open(dir.clone());
        assert_eq!(ids(&again), ["a", "c"]);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);

        // Same song again: one entry, one file.
        again.insert(&track("a"), &[1; 50], "");
        assert_eq!(ids(&again), ["c", "a"]);
        assert_eq!(std::fs::read(dir.join(&again.songs[1].file)).unwrap(), [1; 50]);
        assert_eq!(again.used(), 150);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn makes_room_with_the_least_useful_songs() {
        let dir = std::env::temp_dir().join(format!("loom-evict-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Store::open(dir.clone());
        for (i, id) in ["old", "ahead", "recent", "playing"].iter().enumerate() {
            s.insert(&track(id), &[0; 100], "");
            let song = s.songs.last_mut().unwrap();
            song.last_used = i as u64;
            song.played = *id != "ahead";
        }
        s.playing = "playing".into();
        s.limit = 300;
        s.evict("");
        assert_eq!(ids(&s), ["old", "recent", "playing"]);
        s.limit = 150;
        s.evict("");
        assert_eq!(ids(&s), ["playing"]);
        s.limit = 10;
        s.evict("");
        assert_eq!(ids(&s), ["playing"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
