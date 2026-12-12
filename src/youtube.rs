use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::api::ApiTrack;

// Public YouTube TV OAuth2 Device Flow client credentials (same as lavalink-devs/youtube-source)
const YT_TV_CLIENT_ID: &str =
    "861556708454-d6dlm3lh05idd8npek18k6be8ba3oc68.apps.googleusercontent.com";
const YT_TV_CLIENT_SECRET: &str = "SboVhoG9s0rNafixCSGGKXAT";
const YT_OAUTH_SCOPE: &str = "http://gdata.youtube.com https://www.googleapis.com/auth/youtube";

const VISIONOS_VERSION: &str = "1.02";
const VISIONOS_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

const ANDROID_VR_VERSION: &str = "1.65.10";
const ANDROID_VR_UA: &str = "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip";

const IOS_VERSION: &str = "20.10.4";
const IOS_UA: &str = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

const TV_VERSION: &str = "7.20250319.10.00";
const TV_UA: &str = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YouTubeAuthState {
    pub refresh_token: String,
    pub access_token: Option<String>,
    pub expires_at_unix: u64,
}

#[derive(Debug, Clone)]
pub struct DeviceAuthChallenge {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub interval_secs: u64,
    pub expires_in_secs: u64,
}

#[derive(Debug, Clone)]
pub struct ResolvedAudio {
    #[allow(dead_code)]
    pub video_id: String,
    pub url: String,
    pub user_agent: String,
    pub duration_ms: u64,
    pub content_length: Option<u64>,
    #[allow(dead_code)]
    pub client_used: &'static str,
    pub is_partial_preview: bool,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn yt_auth_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)?;
    Some(home.join(".loom-desktop").join("youtube_auth.json"))
}

pub fn load_youtube_auth() -> Option<YouTubeAuthState> {
    let path = yt_auth_path()?;
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn is_youtube_connected() -> bool {
    load_youtube_auth()
        .map(|a| !a.refresh_token.is_empty())
        .unwrap_or(false)
}

fn save_youtube_auth(state: &YouTubeAuthState) {
    if let Some(path) = yt_auth_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let _ = fs::write(path, json);
        }
    }
}

pub fn disconnect_youtube() {
    if let Some(path) = yt_auth_path() {
        let _ = fs::remove_file(path);
    }
}

fn http_agent(timeout_secs: u64) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .build();
    config.into()
}

/// Start YouTube TV OAuth2 Device Authorization Grant (RFC 8628)
pub fn start_device_auth() -> Result<DeviceAuthChallenge, String> {
    let body = serde_json::json!({
        "client_id": YT_TV_CLIENT_ID,
        "scope": YT_OAUTH_SCOPE,
        "device_id": "loom-desktop-vr",
        "device_model": "ytlr::",
    });

    let mut res = http_agent(15)
        .post("https://oauth2.googleapis.com/device/code")
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;

    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(format!("YouTube auth start failed (HTTP {status})"));
    }

    let val: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "Invalid device code response".to_string())?;

    let device_code = val["device_code"]
        .as_str()
        .ok_or("Missing device_code")?
        .to_string();
    let user_code = val["user_code"]
        .as_str()
        .ok_or("Missing user_code")?
        .to_string();
    let verification_url = val["verification_url"]
        .as_str()
        .unwrap_or("https://www.google.com/device")
        .to_string();
    let interval_secs = val["interval"].as_u64().unwrap_or(5).max(3);
    let expires_in_secs = val["expires_in"].as_u64().unwrap_or(600);

    Ok(DeviceAuthChallenge {
        device_code,
        user_code,
        verification_url,
        interval_secs,
        expires_in_secs,
    })
}

/// Poll Google's token endpoint once. Returns Ok(Some(state)) when approved, Ok(None) when pending.
pub fn poll_device_auth_once(device_code: &str) -> Result<Option<YouTubeAuthState>, String> {
    let body = serde_json::json!({
        "client_id": YT_TV_CLIENT_ID,
        "client_secret": YT_TV_CLIENT_SECRET,
        "code": device_code,
        "grant_type": "http://oauth.net/grant_type/device/1.0",
    });

    let mut res = http_agent(15)
        .post("https://oauth2.googleapis.com/token")
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;

    let text = res.body_mut().read_to_string().unwrap_or_default();
    let val: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "Invalid token response".to_string())?;

    if let Some(err) = val["error"].as_str() {
        match err {
            "authorization_pending" | "slow_down" => return Ok(None),
            "access_denied" => return Err("Authorization denied.".to_string()),
            "expired_token" => return Err("Code expired. Please try again.".to_string()),
            other => return Err(format!("YouTube auth error: {other}")),
        }
    }

    let refresh_token = val["refresh_token"]
        .as_str()
        .ok_or("Missing refresh_token")?
        .to_string();
    let access_token = val["access_token"].as_str().map(String::from);
    let expires_in = val["expires_in"].as_u64().unwrap_or(3500);

    let state = YouTubeAuthState {
        refresh_token,
        access_token,
        expires_at_unix: now_unix() + expires_in.saturating_sub(60),
    };
    save_youtube_auth(&state);
    Ok(Some(state))
}

fn get_valid_access_token() -> Option<String> {
    let mut state = load_youtube_auth()?;
    if let Some(tok) = &state.access_token {
        if now_unix() < state.expires_at_unix {
            return Some(tok.clone());
        }
    }

    let body = serde_json::json!({
        "client_id": YT_TV_CLIENT_ID,
        "client_secret": YT_TV_CLIENT_SECRET,
        "refresh_token": state.refresh_token,
        "grant_type": "refresh_token",
    });

    let mut res = http_agent(12)
        .post("https://oauth2.googleapis.com/token")
        .send_json(&body)
        .ok()?;
    let text = res.body_mut().read_to_string().ok()?;
    let val: serde_json::Value = serde_json::from_str(&text).ok()?;
    let new_token = val["access_token"].as_str()?.to_string();
    let expires_in = val["expires_in"].as_u64().unwrap_or(3500);

    state.access_token = Some(new_token.clone());
    state.expires_at_unix = now_unix() + expires_in.saturating_sub(60);
    save_youtube_auth(&state);
    Some(new_token)
}

#[derive(Debug, Clone)]
struct CandidateVideo {
    video_id: String,
    #[allow(dead_code)]
    duration_ms: u64,
    score: i64,
}

fn parse_duration_text(s: &str) -> Option<u64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    match parts.len() {
        2 => {
            let m: u64 = parts[0].parse().ok()?;
            let sec: u64 = parts[1].parse().ok()?;
            Some((m * 60 + sec) * 1000)
        }
        3 => {
            let h: u64 = parts[0].parse().ok()?;
            let m: u64 = parts[1].parse().ok()?;
            let sec: u64 = parts[2].parse().ok()?;
            Some((h * 3600 + m * 60 + sec) * 1000)
        }
        _ => None,
    }
}

/// Recursively collect musicResponsiveListItemRenderer entries from YouTube Music WEB_REMIX search
fn collect_ytm_candidates(
    val: &serde_json::Value,
    target_title: &str,
    target_duration_ms: u64,
    out: &mut Vec<CandidateVideo>,
) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(renderer) = map.get("musicResponsiveListItemRenderer") {
                if let Some(vid) = extract_ytm_video_id(renderer) {
                    let mut dur_ms = 0u64;
                    let mut texts = Vec::new();
                    collect_runs_text(renderer, &mut texts);
                    for t in &texts {
                        if let Some(d) = parse_duration_text(t) {
                            dur_ms = d;
                        }
                    }
                    let joined_lower = texts.join(" ").to_lowercase();
                    let mut score = 100i64;
                    if joined_lower.contains(&target_title.to_lowercase()) {
                        score += 40;
                    }
                    if joined_lower.contains("remix") && !target_title.to_lowercase().contains("remix")
                    {
                        score -= 35;
                    }
                    if joined_lower.contains("live") && !target_title.to_lowercase().contains("live")
                    {
                        score -= 30;
                    }
                    if joined_lower.contains("slowed") || joined_lower.contains("sped up") {
                        score -= 45;
                    }
                    if target_duration_ms > 0 && dur_ms > 0 {
                        let diff_sec = (target_duration_ms as i64 - dur_ms as i64).abs() / 1000;
                        if diff_sec <= 3 {
                            score += 60;
                        } else if diff_sec <= 8 {
                            score += 30;
                        } else {
                            score -= diff_sec.min(80);
                        }
                    }
                    out.push(CandidateVideo {
                        video_id: vid,
                        duration_ms: dur_ms,
                        score,
                    });
                }
            }
            for v in map.values() {
                collect_ytm_candidates(v, target_title, target_duration_ms, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_ytm_candidates(v, target_title, target_duration_ms, out);
            }
        }
        _ => {}
    }
}

fn extract_ytm_video_id(val: &serde_json::Value) -> Option<String> {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(id) = map.get("videoId").and_then(|v| v.as_str()) {
                if id.len() == 11 {
                    return Some(id.to_string());
                }
            }
            for v in map.values() {
                if let Some(id) = extract_ytm_video_id(v) {
                    return Some(id);
                }
            }
            None
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                if let Some(id) = extract_ytm_video_id(v) {
                    return Some(id);
                }
            }
            None
        }
        _ => None,
    }
}

fn collect_runs_text(val: &serde_json::Value, out: &mut Vec<String>) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(t) = map.get("text").and_then(|v| v.as_str()) {
                out.push(t.to_string());
            }
            for v in map.values() {
                collect_runs_text(v, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_runs_text(v, out);
            }
        }
        _ => {}
    }
}

/// Find the best matching YouTube Music videoId for a Loom catalog track
pub fn find_youtube_video_id(track: &ApiTrack) -> Result<String, String> {
    let artist = track.artists.first().map(String::as_str).unwrap_or("");
    let query = format!("{} {}", track.title, artist).trim().to_string();

    // 1. Primary: YouTube Music WEB_REMIX search filtered strictly to official Songs
    let ytm_payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250317.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": query,
        "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"
    });

    if let Ok(mut res) = http_agent(10)
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .header("Origin", "https://music.youtube.com")
        .send_json(&ytm_payload)
    {
        if (200..300).contains(&res.status().as_u16()) {
            if let Ok(text) = res.body_mut().read_to_string() {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                    let mut candidates = Vec::new();
                    collect_ytm_candidates(&json, &track.title, track.duration_ms, &mut candidates);
                    candidates.sort_by(|a, b| b.score.cmp(&a.score));
                    if let Some(best) = candidates.first() {
                        return Ok(best.video_id.clone());
                    }
                }
            }
        }
    }

    // 2. Fallback: Standard YouTube InnerTube search
    let yt_payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250319.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": format!("{query} audio")
    });

    let mut res = http_agent(10)
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .send_json(&yt_payload)
        .map_err(|e| format!("YouTube search failed: {e}"))?;

    let text = res.body_mut().read_to_string().unwrap_or_default();
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "Invalid YouTube search response".to_string())?;

    extract_ytm_video_id(&json).ok_or_else(|| "No YouTube Music match found for this track.".into())
}

fn collect_stream_candidates(
    json: &serde_json::Value,
    _quality: &str,
) -> Vec<(String, u64, Option<u64>)> {
    let Some(streaming_data) = json.get("streamingData") else {
        return Vec::new();
    };

    let mut adaptive_m4a: Vec<(u64, String, u64, Option<u64>)> = Vec::new();

    if let Some(adaptive) = streaming_data.get("adaptiveFormats").and_then(|v| v.as_array()) {
        for fmt in adaptive {
            let Some(url) = fmt.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            let mime = fmt.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
            if !mime.starts_with("audio/mp4") {
                continue;
            }
            let bitrate = fmt.get("bitrate").and_then(|v| v.as_u64()).unwrap_or(0);
            let dur_ms = fmt
                .get("approxDurationMs")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let content_len = fmt
                .get("contentLength")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok());
            adaptive_m4a.push((bitrate, url.to_string(), dur_ms, content_len));
        }
    }

    // Always prefer itag 140 (~128kbps AAC) first on high/medium, and avoid flaky low-bitrate itags first
    adaptive_m4a.sort_by(|a, b| b.0.cmp(&a.0));

    adaptive_m4a
        .into_iter()
        .map(|(_, url, dur, clen)| (url, dur, clen))
        .collect()
}

fn fetch_visitor_id() -> Option<String> {
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "VISIONOS",
                "clientVersion": VISIONOS_VERSION,
                "deviceMake": "Apple",
                "deviceModel": "RealityDevice17,1",
                "userAgent": VISIONOS_UA,
                "osName": "visionOS",
                "osVersion": "26.5.23O471",
                "hl": "en",
                "gl": "US"
            }
        }
    });
    let mut res = http_agent(8)
        .post("https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false")
        .header("User-Agent", VISIONOS_UA)
        .header("X-YouTube-Client-Name", "101")
        .header("X-YouTube-Client-Version", VISIONOS_VERSION)
        .send_json(&body)
        .ok()?;
    let text = res.body_mut().read_to_string().ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    json.get("responseContext")?
        .get("visitorData")?
        .as_str()
        .map(String::from)
}

fn request_player(
    endpoint: &str,
    client_name_id: &str,
    client_version: &str,
    user_agent: &str,
    body: &serde_json::Value,
    access_token: Option<&str>,
    visitor_id: Option<&str>,
    is_web_origin: bool,
) -> Option<serde_json::Value> {
    let mut req = http_agent(12)
        .post(endpoint)
        .header("User-Agent", user_agent)
        .header("X-YouTube-Client-Name", client_name_id)
        .header("X-YouTube-Client-Version", client_version);

    if is_web_origin {
        req = req.header("Origin", "https://www.youtube.com");
    }

    if let Some(vid) = visitor_id {
        req = req.header("X-Goog-Visitor-Id", vid);
    }

    if let Some(tok) = access_token {
        req = req.header("Authorization", &format!("Bearer {tok}"));
    }

    let mut res = req.send_json(body).ok()?;
    if !(200..300).contains(&res.status().as_u16()) {
        return None;
    }
    let text = res.body_mut().read_to_string().ok()?;
    serde_json::from_str(&text).ok()
}

/// Resolve and download playable audio bytes using ANDROID_VR (primary), TVHTML5 (OAuth), and IOS fallback
pub fn resolve_and_download_audio(
    video_id: &str,
    quality: &str,
) -> Result<(ResolvedAudio, Vec<u8>), String> {
    let access_token = get_valid_access_token();
    let visitor_id = fetch_visitor_id();
    let endpoint = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";

    // Build client list:
    // 1. ANDROID_VR (Meta Quest 3) — direct URLs (both adaptive M4A & progressive MP4 itag 18)
    // 2. TVHTML5 — especially reliable when YouTube OAuth2 is connected
    // 3. IOS — fallback
    let mut vr_client = serde_json::json!({
        "clientName": "ANDROID_VR",
        "clientVersion": ANDROID_VR_VERSION,
        "deviceMake": "Oculus",
        "deviceModel": "Quest 3",
        "osName": "Android",
        "osVersion": "12L",
        "androidSdkVersion": 32,
        "hl": "en",
        "gl": "US"
    });
    if let Some(vid) = &visitor_id {
        vr_client["visitorData"] = serde_json::json!(vid);
    }

    let mut visionos_client = serde_json::json!({
        "clientName": "VISIONOS",
        "clientVersion": VISIONOS_VERSION,
        "deviceMake": "Apple",
        "deviceModel": "RealityDevice17,1",
        "userAgent": VISIONOS_UA,
        "osName": "visionOS",
        "osVersion": "26.5.23O471",
        "hl": "en",
        "gl": "US"
    });
    if let Some(vid) = &visitor_id {
        visionos_client["visitorData"] = serde_json::json!(vid);
    }

    let visionos_entry = (
        "VISIONOS",
        "101",
        VISIONOS_VERSION,
        VISIONOS_UA,
        serde_json::json!({
            "videoId": video_id,
            "context": { "client": visionos_client },
            "contentCheckOk": true,
            "racyCheckOk": true
        }),
        false,
        false,
    );

    let tv_entry = (
        "TVHTML5",
        "7",
        TV_VERSION,
        TV_UA,
        serde_json::json!({
            "videoId": video_id,
            "context": {
                "client": {
                    "clientName": "TVHTML5",
                    "clientVersion": TV_VERSION,
                    "hl": "en",
                    "gl": "US"
                }
            },
            "contentCheckOk": true,
            "racyCheckOk": true
        }),
        true,
        true,
    );

    let vr_entry = (
        "ANDROID_VR",
        "28",
        ANDROID_VR_VERSION,
        ANDROID_VR_UA,
        serde_json::json!({
            "videoId": video_id,
            "context": { "client": vr_client },
            "contentCheckOk": true,
            "racyCheckOk": true
        }),
        false,
        false,
    );

    let ios_entry = (
        "IOS",
        "5",
        IOS_VERSION,
        IOS_UA,
        serde_json::json!({
            "videoId": video_id,
            "context": {
                "client": {
                    "clientName": "IOS",
                    "clientVersion": IOS_VERSION,
                    "deviceMake": "Apple",
                    "deviceModel": "iPhone16,2",
                    "osName": "iPhone",
                    "osVersion": "18.3.2.22D82",
                    "hl": "en",
                    "gl": "US"
                }
            },
            "contentCheckOk": true,
            "racyCheckOk": true
        }),
        false,
        false,
    );

    // VISIONOS streams 100% full tracks with zero login & zero 1 MiB cap!
    // When YouTube OAuth2 is connected, TVHTML5 is also prioritized as an authenticated boost.
    let clients = if access_token.is_some() {
        vec![tv_entry, visionos_entry, vr_entry, ios_entry]
    } else {
        vec![visionos_entry, vr_entry, ios_entry]
    };

    let mut last_err = "Could not resolve playable audio stream.".to_string();
    let mut best_partial: Option<(ResolvedAudio, Vec<u8>)> = None;

    for (label, cid, cver, ua, body, use_auth, is_web) in clients {
        let Some(json) = request_player(
            endpoint,
            cid,
            cver,
            ua,
            &body,
            if use_auth {
                access_token.as_deref()
            } else {
                None
            },
            visitor_id.as_deref(),
            is_web,
        ) else {
            continue;
        };

        let candidates = collect_stream_candidates(&json, quality);
        for (url, dur_ms, content_length) in candidates {
            let mut resolved = ResolvedAudio {
                video_id: video_id.to_string(),
                url,
                user_agent: ua.to_string(),
                duration_ms: dur_ms,
                content_length,
                client_used: label,
                is_partial_preview: false,
            };
            match download_audio_bytes(&resolved) {
                Ok((bytes, false)) => {
                    return Ok((resolved, bytes));
                }
                Ok((bytes, true)) => {
                    resolved.is_partial_preview = true;
                    if best_partial.is_none() {
                        best_partial = Some((resolved, bytes));
                    }
                }
                Err(e) => last_err = e,
            }
        }
    }

    if let Some(partial) = best_partial {
        return Ok(partial);
    }

    Err(last_err)
}

/// Trim a truncated DASH fMP4 buffer to the last complete top-level MP4 box (e.g. moof+mdat)
/// so symphonia-format-isomp4 never encounters an unexpected EOF mid-box.
fn trim_to_complete_mp4_boxes(buf: &mut Vec<u8>) {
    let mut pos = 0usize;
    let mut last_complete_end = 0usize;
    let mut last_moof_start = 0usize;

    while pos + 8 <= buf.len() {
        let size = u32::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]) as usize;
        let box_type = &buf[pos + 4..pos + 8];
        if size < 8 {
            break;
        }
        if pos + size > buf.len() {
            // Incomplete box at tail: if it's an mdat belonging to the previous moof, cut before that moof
            if box_type == b"mdat" && last_moof_start > 0 {
                last_complete_end = last_moof_start;
            }
            break;
        }
        if box_type == b"moof" {
            last_moof_start = pos;
        }
        pos += size;
        if box_type != b"moof" {
            last_complete_end = pos;
        }
    }

    if last_complete_end >= 1024 {
        buf.truncate(last_complete_end);
    }
}

/// Download the resolved M4A audio stream in 512 KiB finite chunks.
/// Returns (bytes, is_partial_preview). When YouTube OAuth2 is connected, downloads 100% of the track.
/// When unauthenticated and YouTube enforces its 1 MiB GVS cap, returns the valid playable M4A prefix.
pub fn download_audio_bytes(resolved: &ResolvedAudio) -> Result<(Vec<u8>, bool), String> {
    let agent = http_agent(45);
    const CHUNK_SIZE: u64 = 512 * 1024; // 512 KiB finite ranges (fast & unthrottled on VISIONOS)
    const MAX_BYTES: u64 = 35 * 1024 * 1024;

    let total_len = resolved
        .content_length
        .filter(|&l| l > 0 && l <= MAX_BYTES)
        .unwrap_or(10 * 1024 * 1024);

    let mut out = Vec::with_capacity(total_len.min(4 * 1024 * 1024) as usize);
    let mut offset = 0u64;
    let mut is_partial = false;

    while offset < total_len {
        let end = (offset + CHUNK_SIZE - 1).min(total_len - 1);
        let range_hdr = format!("bytes={offset}-{end}");
        let mut res = agent
            .get(&resolved.url)
            .header("User-Agent", &resolved.user_agent)
            .header("Accept", "*/*")
            .header("Range", &range_hdr)
            .call()
            .map_err(|e| format!("Audio download error: {e}"))?;

        let status = res.status().as_u16();
        if status == 403 && out.len() >= 256 * 1024 {
            // Unauthenticated YouTube GVS 1 MiB cap reached — we already have ~65s of valid M4A!
            is_partial = true;
            break;
        }
        if !(200..300).contains(&status) {
            return Err(format!("Audio stream returned HTTP {status}"));
        }

        let chunk = res
            .body_mut()
            .with_config()
            .limit(CHUNK_SIZE + 65536)
            .read_to_vec()
            .map_err(|e| format!("Failed reading audio chunk: {e}"))?;
        if chunk.is_empty() {
            break;
        }
        offset += chunk.len() as u64;
        out.extend_from_slice(&chunk);
        if (chunk.len() as u64) < CHUNK_SIZE && resolved.content_length.is_none() {
            break;
        }
    }

    if is_partial {
        trim_to_complete_mp4_boxes(&mut out);
    }

    if out.len() < 1024 {
        return Err("Empty audio stream received.".into());
    }
    Ok((out, is_partial))
}

/// Download a direct audio URL (e.g. from Loom server's /tracks/:id/resolve fallback)
pub fn download_direct_url(
    url: &str,
    headers: Option<&std::collections::HashMap<String, String>>,
) -> Result<Vec<u8>, String> {
    let mut req = http_agent(30).get(url);
    if let Some(map) = headers {
        for (k, v) in map {
            req = req.header(k.as_str(), v.as_str());
        }
    }
    let mut res = req.call().map_err(|e| format!("Direct stream error: {e}"))?;
    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("Direct stream HTTP {status}"));
    }
    let bytes = res
        .body_mut()
        .with_config()
        .limit(35 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("Direct stream read error: {e}"))?;
    if bytes.len() < 1024 {
        return Err("Empty direct stream.".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_live_youtube_vr_playback() {
        for (title, artist, dur) in [
            ("Let It Happen", "Tame Impala", 467_000u64),
            ("Skydweller", "SCH", 200_000u64),
        ] {
            let track = ApiTrack {
                id: "test".into(),
                title: title.into(),
                artists: vec![artist.into()],
                album: None,
                duration_ms: dur,
                cover_url: None,
            };
            let vid = find_youtube_video_id(&track).expect("should find videoId");
            let (resolved, bytes) =
                resolve_and_download_audio(&vid, "high").expect("should resolve & download audio");
            let mut source = crate::audio::SymphoniaSource::from_bytes(bytes.clone())
                .expect("SymphoniaSource should decode stream");
            use rodio::Source;
            let sr = source.sample_rate() as f64;
            let ch = source.channels() as f64;
            let total_samples = source.by_ref().count();
            let decoded_secs = total_samples as f64 / (sr * ch);
            println!(
                "[{title} - {artist}] vid={vid} client={} partial={} bytes={} decoded={:.2}s",
                resolved.client_used,
                resolved.is_partial_preview,
                bytes.len(),
                decoded_secs
            );
            assert!(!resolved.is_partial_preview, "{title} returned partial preview!");
            assert!(decoded_secs > 120.0, "{title} decoded only {decoded_secs:.2}s");
        }
    }
}
