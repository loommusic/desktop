use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::api::{ApiConnectDevice, ApiTrack, DEFAULT_API_URL};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectPlaybackState {
    pub track: Option<ApiTrack>,
    #[serde(rename = "isPlaying", default)]
    pub is_playing: bool,
    #[serde(rename = "positionMs", default)]
    pub position_ms: u64,
    #[serde(rename = "durationMs", default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub volume: f32,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub repeat: bool,
}

#[derive(Debug, Clone)]
pub enum ConnectEvent {
    Connected,
    Disconnected,
    DevicesUpdated(Vec<ApiConnectDevice>),
    StateSync {
        #[allow(dead_code)]
        from_device_id: String,
        state: ConnectPlaybackState,
    },
    TransferPlayback {
        target_device_id: String,
        play: bool,
        devices: Vec<ApiConnectDevice>,
    },
    Command {
        command: String,
        payload: serde_json::Value,
    },
}

pub struct LoomConnectClient {
    pub device_id: String,
    pub device_name: String,
    out_tx: Sender<String>,
    in_rx: Receiver<ConnectEvent>,
    stop_flag: Arc<AtomicBool>,
}

impl LoomConnectClient {
    pub fn start(token: String) -> Self {
        let device_id = load_or_create_device_id();
        let host_name = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "Windows PC".to_string());
        let device_name = format!("{host_name} • Loom Desktop");

        let (out_tx, out_rx) = mpsc::channel::<String>();
        let (in_tx, in_rx) = mpsc::channel::<ConnectEvent>();
        let stop_flag = Arc::new(AtomicBool::new(false));

        let dev_id = device_id.clone();
        let dev_name = device_name.clone();
        let stop_c = Arc::clone(&stop_flag);

        thread::Builder::new()
            .name("loom-connect-ws".into())
            .spawn(move || {
                run_ws_loop(token, dev_id, dev_name, out_rx, in_tx, stop_c);
            })
            .ok();

        Self {
            device_id,
            device_name,
            out_tx,
            in_rx,
            stop_flag,
        }
    }

    pub fn poll_events(&self) -> Vec<ConnectEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.in_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn send_state_sync(&self, state: &ConnectPlaybackState) {
        let msg = serde_json::json!({
            "type": "state_sync",
            "payload": state,
        });
        let _ = self.out_tx.send(msg.to_string());
    }

    pub fn send_command(&self, target_device_id: &str, command: &str, payload: serde_json::Value) {
        let msg = serde_json::json!({
            "type": "command",
            "targetDeviceId": target_device_id,
            "command": command,
            "payload": payload,
        });
        let _ = self.out_tx.send(msg.to_string());
    }

    pub fn shutdown(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

impl Drop for LoomConnectClient {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

/// REST helper: POST /api/v1/connect/transfer
pub fn transfer_playback_rest(token: &str, target_device_id: &str, play: bool) -> Result<(), String> {
    let url = format!("{DEFAULT_API_URL}/connect/transfer");
    let body = serde_json::json!({
        "targetDeviceId": target_device_id,
        "play": play,
    });
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(10)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut res = agent
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(format!("Transfer failed (HTTP {status}): {text}"));
    }
    Ok(())
}

fn load_or_create_device_id() -> String {
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let path = std::path::PathBuf::from(home)
            .join(".loom-desktop")
            .join("device_id.txt");
        if let Ok(existing) = std::fs::read_to_string(&path) {
            let trimmed = existing.trim();
            if trimmed.len() >= 8 {
                return trimmed.to_string();
            }
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1);
        let id = format!("desk-{:x}-{:x}", nanos, std::process::id());
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(&path, &id);
        return id;
    }
    format!("desk-{}", std::process::id())
}

// ─── Minimal RFC 6455 TLS WebSocket Client over rustls ──────────────────────

fn run_ws_loop(
    token: String,
    device_id: String,
    device_name: String,
    out_rx: Receiver<String>,
    in_tx: Sender<ConnectEvent>,
    stop: Arc<AtomicBool>,
) {
    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls_cfg = Arc::new(
        rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .expect("rustls safe protocol versions")
        .with_root_certificates(root_store)
        .with_no_client_auth(),
    );

    let mut backoff_secs = 2u64;
    while !stop.load(Ordering::Relaxed) {
        if let Ok(mut ws) = connect_wss(&tls_cfg, "api.nordicproject.tech", 443, &format!("/api/v1/connect/ws?token={token}")) {
            backoff_secs = 2;

            let reg = serde_json::json!({
                "type": "register",
                "deviceId": device_id,
                "deviceName": device_name,
                "deviceType": "desktop",
            })
            .to_string();
            if write_ws_frame(&mut ws, 0x1, reg.as_bytes()).is_err() {
                let _ = in_tx.send(ConnectEvent::Disconnected);
                continue;
            }

            let mut registered = false;
            let mut last_reg_attempt = Instant::now();
            let mut last_ping = Instant::now();
            loop {
                if stop.load(Ordering::Relaxed) {
                    let _ = write_ws_frame(&mut ws, 0x8, &[]);
                    return;
                }

                if !registered && last_reg_attempt.elapsed() >= Duration::from_millis(600) {
                    last_reg_attempt = Instant::now();
                    if write_ws_frame(&mut ws, 0x1, reg.as_bytes()).is_err() {
                        break;
                    }
                }

                let mut send_err = false;
                while let Ok(msg) = out_rx.try_recv() {
                    if write_ws_frame(&mut ws, 0x1, msg.as_bytes()).is_err() {
                        send_err = true;
                        break;
                    }
                }
                if send_err {
                    break;
                }

                if last_ping.elapsed() >= Duration::from_secs(25) {
                    last_ping = Instant::now();
                    if write_ws_frame(&mut ws, 0x9, b"ping").is_err() {
                        break;
                    }
                }

                match read_ws_frame(&mut ws) {
                    Ok(Some((opcode, payload))) => match opcode {
                        0x1 => {
                            if let Ok(text) = String::from_utf8(payload) {
                                if handle_server_json(&text, &device_id, &in_tx) && !registered {
                                    registered = true;
                                    let _ = in_tx.send(ConnectEvent::Connected);
                                }
                            }
                        }
                        0x9 => {
                            let _ = write_ws_frame(&mut ws, 0xA, &payload);
                        }
                        0x8 => break,
                        _ => {}
                    },
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
            let _ = in_tx.send(ConnectEvent::Disconnected);
        }

        // Sleep with stop responsiveness before reconnecting
        let wait_until = Instant::now() + Duration::from_secs(backoff_secs);
        backoff_secs = (backoff_secs * 2).min(15);
        while Instant::now() < wait_until && !stop.load(Ordering::Relaxed) {
            // Drain stale outgoing messages while offline
            while out_rx.try_recv().is_ok() {}
            thread::sleep(Duration::from_millis(200));
        }
    }
}

fn connect_wss(
    tls_cfg: &Arc<rustls::ClientConfig>,
    host: &str,
    port: u16,
    path: &str,
) -> Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>, String> {
    let tcp = TcpStream::connect((host, port)).map_err(|e| e.to_string())?;
    tcp.set_read_timeout(Some(Duration::from_secs(8))).ok();
    tcp.set_write_timeout(Some(Duration::from_secs(8))).ok();

    let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|e| e.to_string())?;
    let conn = rustls::ClientConnection::new(Arc::clone(tls_cfg), server_name)
        .map_err(|e| e.to_string())?;
    let mut tls = rustls::StreamOwned::new(conn, tcp);

    let req = format!(
        "GET {path} HTTP/1.1\r\n\
         Host: {host}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\
         User-Agent: LoomDesktop/1.0\r\n\r\n"
    );
    tls.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    tls.flush().map_err(|e| e.to_string())?;

    // Read HTTP 101 response headers byte-by-byte until \r\n\r\n
    let mut hdr = Vec::with_capacity(512);
    let mut b = [0u8; 1];
    while hdr.len() < 4096 {
        tls.read_exact(&mut b).map_err(|e| e.to_string())?;
        hdr.push(b[0]);
        if hdr.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let hdr_str = String::from_utf8_lossy(&hdr);
    if !hdr_str.contains(" 101 ") {
        return Err(format!("WebSocket upgrade rejected: {}", hdr_str.lines().next().unwrap_or("")));
    }

    // Short read timeout so our loop can flush outgoing messages promptly (~40ms latency)
    tls.sock.set_read_timeout(Some(Duration::from_millis(40))).ok();
    Ok(tls)
}

fn write_ws_frame<W: Write>(w: &mut W, opcode: u8, payload: &[u8]) -> std::io::Result<()> {
    let mut frame = Vec::with_capacity(14 + payload.len());
    frame.push(0x80 | (opcode & 0x0F));
    let mask_key: [u8; 4] = [0x37, 0xFA, 0x21, 0x3D];
    let len = payload.len();
    if len < 126 {
        frame.push(0x80 | (len as u8));
    } else if len <= 65535 {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }
    frame.extend_from_slice(&mask_key);
    for (i, &byte) in payload.iter().enumerate() {
        frame.push(byte ^ mask_key[i & 3]);
    }
    w.write_all(&frame)?;
    w.flush()
}

fn read_ws_frame<R: Read>(r: &mut R) -> Result<Option<(u8, Vec<u8>)>, ()> {
    let mut hdr = [0u8; 2];
    match r.read(&mut hdr[0..1]) {
        Ok(0) => return Err(()),
        Ok(_) => {}
        Err(e)
            if e.kind() == std::io::ErrorKind::WouldBlock
                || e.kind() == std::io::ErrorKind::TimedOut =>
        {
            return Ok(None);
        }
        Err(_) => return Err(()),
    }
    // We got the first byte; read the rest of this frame blocking briefly
    read_exact_retry(r, &mut hdr[1..2])?;
    let opcode = hdr[0] & 0x0F;
    let masked = (hdr[1] & 0x80) != 0;
    let len7 = (hdr[1] & 0x7F) as u64;
    let payload_len: usize = if len7 < 126 {
        len7 as usize
    } else if len7 == 126 {
        let mut ext = [0u8; 2];
        read_exact_retry(r, &mut ext)?;
        u16::from_be_bytes(ext) as usize
    } else {
        let mut ext = [0u8; 8];
        read_exact_retry(r, &mut ext)?;
        (u64::from_be_bytes(ext) as usize).min(2 * 1024 * 1024)
    };

    let mut mask = [0u8; 4];
    if masked {
        read_exact_retry(r, &mut mask)?;
    }
    let mut payload = vec![0u8; payload_len];
    if payload_len > 0 {
        read_exact_retry(r, &mut payload)?;
        if masked {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= mask[i & 3];
            }
        }
    }
    Ok(Some((opcode, payload)))
}

fn read_exact_retry<R: Read>(r: &mut R, mut buf: &mut [u8]) -> Result<(), ()> {
    let deadline = Instant::now() + Duration::from_secs(4);
    while !buf.is_empty() {
        match r.read(buf) {
            Ok(0) => return Err(()),
            Ok(n) => {
                let tmp = buf;
                buf = &mut tmp[n..];
            }
            Err(e)
                if (e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut)
                    && Instant::now() < deadline =>
            {
                continue;
            }
            Err(_) => return Err(()),
        }
    }
    Ok(())
}

fn handle_server_json(raw: &str, my_device_id: &str, tx: &Sender<ConnectEvent>) -> bool {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return false;
    };
    let Some(msg_type) = val.get("type").and_then(|v| v.as_str()) else {
        return false;
    };
    match msg_type {
        "devices_updated" => {
            if let Some(arr) = val.get("devices") {
                if let Ok(devs) = serde_json::from_value::<Vec<ApiConnectDevice>>(arr.clone()) {
                    let has_me = devs.iter().any(|d| d.device_id == my_device_id);
                    let _ = tx.send(ConnectEvent::DevicesUpdated(devs));
                    return has_me;
                }
            }
            false
        }
        "state_sync" => {
            let from_id = val
                .get("fromDeviceId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if let Some(p) = val.get("payload") {
                if let Ok(state) = serde_json::from_value::<ConnectPlaybackState>(p.clone()) {
                    let _ = tx.send(ConnectEvent::StateSync {
                        from_device_id: from_id,
                        state,
                    });
                }
            }
            false
        }
        "transfer_playback" => {
            let target = val
                .get("targetDeviceId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let play = val.get("play").and_then(|v| v.as_bool()).unwrap_or(true);
            let devs = val
                .get("devices")
                .and_then(|d| serde_json::from_value::<Vec<ApiConnectDevice>>(d.clone()).ok())
                .unwrap_or_default();
            let _ = tx.send(ConnectEvent::TransferPlayback {
                target_device_id: target,
                play,
                devices: devs,
            });
            false
        }
        "command" => {
            let cmd = val
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let payload = val
                .get("payload")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            if !cmd.is_empty() {
                let _ = tx.send(ConnectEvent::Command {
                    command: cmd,
                    payload,
                });
            }
            false
        }
        _ => false,
    }
}
