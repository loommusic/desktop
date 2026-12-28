use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

#[allow(dead_code)]
const TV_VERSION: &str = "7.20250319.10.00";
#[allow(dead_code)]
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

#[allow(dead_code)]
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
    artists: Vec<String>,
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

fn fold_diacritics_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => out.push('u'),
            'ç' | 'Ç' => out.push('c'),
            'ñ' | 'Ñ' => out.push('n'),
            'ý' | 'ÿ' | 'Ý' => out.push('y'),
            'œ' | 'Œ' => out.push_str("oe"),
            'æ' | 'Æ' => out.push_str("ae"),
            _ => {
                for lc in ch.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

fn normalize_for_scoring(s: &str) -> String {
    let folded = fold_diacritics_ascii(s);
    let base = folded
        .split('(')
        .next()
        .unwrap_or(&folded)
        .split('[')
        .next()
        .unwrap_or(&folded);
    base.chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn score_title_and_artist(
    cand_title: &str,
    cand_all_text: &str,
    target_title: &str,
    target_artist: &str,
) -> i64 {
    let t_norm = normalize_for_scoring(target_title);
    let a_norm = normalize_for_scoring(target_artist);
    let ct_norm = normalize_for_scoring(cand_title);
    let all_norm = fold_diacritics_ascii(cand_all_text)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let mut score = 0i64;

    if !t_norm.is_empty() {
        if ct_norm == t_norm {
            score += 140;
        } else if ct_norm.contains(&t_norm) || all_norm.contains(&t_norm) {
            score += 105;
        } else {
            let t_words: Vec<&str> = t_norm.split_whitespace().filter(|w| w.len() >= 2).collect();
            if !t_words.is_empty() {
                let matched = t_words.iter().filter(|w| all_norm.contains(*w)).count();
                if matched * 4 >= t_words.len() * 3 {
                    score += 70;
                } else {
                    // Candidate title does not match target track -> strongly penalize!
                    score -= 220;
                }
            } else {
                score -= 220;
            }
        }
    }

    if !a_norm.is_empty() {
        if all_norm.contains(&a_norm) {
            score += 90;
        } else {
            let a_words: Vec<&str> = a_norm.split_whitespace().filter(|w| w.len() >= 2).collect();
            let matched = a_words.iter().filter(|w| all_norm.contains(*w)).count();
            if !a_words.is_empty() && matched * 2 >= a_words.len() {
                score += 45;
            } else {
                score -= 150;
            }
        }
    }

    score
}

/// Recursively collect musicResponsiveListItemRenderer entries from YouTube Music WEB_REMIX search
fn collect_ytm_candidates(
    val: &serde_json::Value,
    target_title: &str,
    target_artist: &str,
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
                    let cols = renderer.get("flexColumns").and_then(|v| v.as_array());
                    let cand_title = cols
                        .and_then(|c| c.first())
                        .and_then(|c0| {
                            c0.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
                        })
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let joined_lower = fold_diacritics_ascii(&texts.join(" "));
                    let title_low = fold_diacritics_ascii(target_title);
                    // +145 base (100 + 45 official YTM studio bonus)
                    let mut score = 145i64
                        + score_title_and_artist(
                            cand_title,
                            &texts.join(" "),
                            target_title,
                            target_artist,
                        );
                    if joined_lower.contains("remix") && !title_low.contains("remix") {
                        score -= 140;
                    }
                    if (joined_lower.contains("live")
                        || joined_lower.contains("concert")
                        || joined_lower.contains("session"))
                        && !title_low.contains("live")
                        && !title_low.contains("concert")
                    {
                        score -= 140;
                    }
                    if (joined_lower.contains("acoustic") && !title_low.contains("acoustic"))
                        || (joined_lower.contains("cover") && !title_low.contains("cover"))
                        || (joined_lower.contains("instrumental")
                            && !title_low.contains("instrumental"))
                        || joined_lower.contains("slowed")
                        || joined_lower.contains("sped up")
                        || joined_lower.contains("speed up")
                        || joined_lower.contains("reverb")
                        || joined_lower.contains("karaoke")
                        || joined_lower.contains("nightcore")
                        || joined_lower.contains("pitched")
                        || joined_lower.contains("8d audio")
                        || joined_lower.contains(" 8d")
                        || joined_lower.contains("(8d")
                        || joined_lower.contains("mashup")
                        || joined_lower.contains("type beat")
                    {
                        score -= 250;
                    }
                    if target_duration_ms > 0 && dur_ms > 0 {
                        let diff_sec = (target_duration_ms as i64 - dur_ms as i64).abs() / 1000;
                        if diff_sec <= 3 {
                            score += 80;
                        } else if diff_sec <= 8 {
                            score += 50;
                        } else if diff_sec <= 15 {
                            score += 20;
                        } else {
                            score -= diff_sec.min(90);
                        }
                    }
                    let artists = cols
                        .and_then(|c| c.get(1))
                        .and_then(|c1| {
                            c1.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
                        })
                        .and_then(|v| v.as_array())
                        .map(|runs| extract_artists_from_runs(Some(runs)))
                        .unwrap_or_default();
                    out.push(CandidateVideo {
                        video_id: vid,
                        duration_ms: dur_ms,
                        score,
                        artists,
                    });
                }
            }
            for v in map.values() {
                collect_ytm_candidates(v, target_title, target_artist, target_duration_ms, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_ytm_candidates(v, target_title, target_artist, target_duration_ms, out);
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

/// Collect scored videoRenderer candidates from standard YouTube WEB search
fn collect_web_video_candidates(
    val: &serde_json::Value,
    target_title: &str,
    target_artist: &str,
    target_duration_ms: u64,
    out: &mut Vec<CandidateVideo>,
) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(r) = map.get("videoRenderer") {
                if let Some(vid) = r.get("videoId").and_then(|v| v.as_str()) {
                    if vid.len() == 11 {
                        let title = r
                            .pointer("/title/runs/0/text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let owner = r
                            .pointer("/ownerText/runs/0/text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let dur_ms = r
                            .pointer("/lengthText/simpleText")
                            .and_then(|v| v.as_str())
                            .and_then(parse_duration_text)
                            .unwrap_or(0);

                        let joined = fold_diacritics_ascii(&format!("{title} {owner}"));
                        let t_low = fold_diacritics_ascii(target_title);
                        let mut score = 80i64
                            + score_title_and_artist(
                                title,
                                &format!("{title} {owner}"),
                                target_title,
                                target_artist,
                            );
                        if owner.to_lowercase().contains("topic")
                            || joined.contains("official audio")
                            || joined.contains("audio officiel")
                        {
                            score += 35;
                        } else if joined.contains("official") || joined.contains("officiel") {
                            score += 12;
                        }
                        if joined.contains("non-officiel") || joined.contains("non officiel") {
                            score -= 25;
                        }
                        if (joined.contains("live")
                            || joined.contains("concert")
                            || joined.contains("festival")
                            || joined.contains("zenith")
                            || joined.contains("accorhotels")
                            || joined.contains("bercy"))
                            && !t_low.contains("live")
                            && !t_low.contains("concert")
                        {
                            score -= 160;
                        }
                        if joined.contains("remix") && !t_low.contains("remix") {
                            score -= 160;
                        }
                        if joined.contains("slowed")
                            || joined.contains("sped up")
                            || joined.contains("speed up")
                            || joined.contains("reverb")
                            || joined.contains("nightcore")
                            || joined.contains("pitched")
                            || joined.contains("8d audio")
                            || joined.contains(" 8d")
                            || joined.contains("(8d")
                            || joined.contains("mashup")
                            || joined.contains("type beat")
                            || (joined.contains("cover") && !t_low.contains("cover"))
                            || (joined.contains("acoustic") && !t_low.contains("acoustic"))
                            || joined.contains("karaoke")
                            || (joined.contains("instrumental") && !t_low.contains("instrumental"))
                        {
                            score -= 250;
                        }
                        if target_duration_ms > 0 && dur_ms > 0 {
                            let diff_sec =
                                (target_duration_ms as i64 - dur_ms as i64).abs() / 1000;
                            if diff_sec <= 3 {
                                score += 80;
                            } else if diff_sec <= 8 {
                                score += 50;
                            } else if diff_sec <= 15 {
                                score += 20;
                            } else {
                                score -= diff_sec.min(90);
                            }
                        }
                        out.push(CandidateVideo {
                            video_id: vid.to_string(),
                            duration_ms: dur_ms,
                            score,
                            artists: Vec::new(),
                        });
                    }
                }
            }
            for v in map.values() {
                collect_web_video_candidates(
                    v,
                    target_title,
                    target_artist,
                    target_duration_ms,
                    out,
                );
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_web_video_candidates(
                    v,
                    target_title,
                    target_artist,
                    target_duration_ms,
                    out,
                );
            }
        }
        _ => {}
    }
}

/// Return (ytm_studio_vids, web_fallback_vids, resolved_artists) strictly separated
/// so playback tries: 1. YTM official studio Songs -> 2. SoundCloud 160k AAC -> 3. YouTube Web ONLY as last resort.
fn find_youtube_video_candidates_tiered(
    track: &ApiTrack,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let artist = track.artists.first().map(String::as_str).unwrap_or("");
    let query = format!("{} {}", track.title, artist).trim().to_string();
    let mut ytm_vids: Vec<String> = Vec::new();
    let mut web_vids: Vec<String> = Vec::new();
    let mut resolved_artists: Vec<String> = Vec::new();

    // 1. YouTube Music WEB_REMIX search filtered to official Songs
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
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .header("Origin", "https://music.youtube.com")
        .send_json(&ytm_payload)
    {
        if (200..300).contains(&res.status().as_u16()) {
            if let Ok(text) = res.body_mut().read_to_string() {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                    let mut ytm_cands = Vec::new();
                    collect_ytm_candidates(
                        &json,
                        &track.title,
                        artist,
                        track.duration_ms,
                        &mut ytm_cands,
                    );
                    ytm_cands.sort_by(|a, b| b.score.cmp(&a.score));
                    if let Some(best) = ytm_cands.first() {
                        if best.score >= 180 && !best.artists.is_empty() {
                            resolved_artists = best.artists.clone();
                        }
                    }
                    // Only keep YTM studio candidates that genuinely matched title & artist (score >= 180)
                    for c in ytm_cands.into_iter().filter(|c| c.score >= 180).take(3) {
                        if !ytm_vids.contains(&c.video_id) {
                            ytm_vids.push(c.video_id);
                        }
                    }
                }
            }
        }
    }

    // 2. Standard YouTube WEB candidates (kept strictly separate as Tier 3 fallback after SoundCloud)
    let yt_payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250319.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": query
    });

    if let Ok(mut res) = http_agent(10)
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .send_json(&yt_payload)
    {
        if let Ok(text) = res.body_mut().read_to_string() {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                let mut web_cands = Vec::new();
                collect_web_video_candidates(
                    &json,
                    &track.title,
                    artist,
                    track.duration_ms,
                    &mut web_cands,
                );
                web_cands.sort_by(|a, b| b.score.cmp(&a.score));
                for c in web_cands.into_iter().take(4) {
                    if !ytm_vids.contains(&c.video_id) && !web_vids.contains(&c.video_id) {
                        web_vids.push(c.video_id);
                    }
                }
            }
        }
    }

    (ytm_vids, web_vids, resolved_artists)
}

/// Find ordered fallback YouTube videoIds for a track (primary YTM official song + alternate
/// standard YouTube official audio/video candidates).
pub fn find_youtube_video_candidates(track: &ApiTrack) -> Result<Vec<String>, String> {
    let (mut ytm_vids, web_vids, _) = find_youtube_video_candidates_tiered(track);
    for v in web_vids {
        if !ytm_vids.contains(&v) {
            ytm_vids.push(v);
        }
    }
    if ytm_vids.is_empty() {
        Err("No YouTube Music match found for this track.".into())
    } else {
        Ok(ytm_vids)
    }
}

/// Split combined artist strings ("A & B") and extract "(feat. C)" / "(ft. C)" artists from track title.
pub fn extract_feat_artists(title: &str, existing: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in existing {
        for name in split_artist_names(raw) {
            if !out.iter().any(|e| e.eq_ignore_ascii_case(&name)) {
                out.push(name);
            }
        }
    }
    let lower = title.to_lowercase();
    for marker in ["(feat. ", "(ft. ", "(feat ", "(ft ", "[feat. ", "[ft. "] {
        if let Some(start) = lower.find(marker) {
            let after = &title[start + marker.len()..];
            let end_char = if marker.starts_with('[') { ']' } else { ')' };
            let slice = after.split(end_char).next().unwrap_or(after);
            for name in split_artist_names(slice) {
                if !out.iter().any(|e| e.eq_ignore_ascii_case(&name)) {
                    out.push(name);
                }
            }
        }
    }
    out
}

fn collect_ytm_songs_meta(
    val: &serde_json::Value,
    out: &mut Vec<(String, Vec<String>, String)>,
    seen: &mut std::collections::HashSet<String>,
) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(r) = map.get("musicResponsiveListItemRenderer") {
                if let Some(vid) = extract_ytm_video_id(r) {
                    if seen.insert(vid.clone()) {
                        let cols = r.get("flexColumns").and_then(|v| v.as_array());
                        let title = cols
                            .and_then(|c| c.first())
                            .and_then(|c0| {
                                c0.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
                            })
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let artists = cols
                            .and_then(|c| c.get(1))
                            .and_then(|c1| {
                                c1.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
                            })
                            .and_then(|v| v.as_array())
                            .map(|runs| extract_artists_from_runs(Some(runs)))
                            .unwrap_or_default();
                        if !title.is_empty() && !artists.is_empty() {
                            out.push((title, artists, vid));
                        }
                    }
                }
            }
            for v in map.values() {
                collect_ytm_songs_meta(v, out, seen);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_ytm_songs_meta(v, out, seen);
            }
        }
        _ => {}
    }
}

/// Fast YouTube Music songs search returning (title, all_artists, video_id) for enriching catalog search results.
pub fn search_ytm_songs_meta(query: &str) -> Vec<(String, Vec<String>, String)> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Ok(j) = ytm_post(
        "search",
        &serde_json::json!({
            "context": ytm_client_ctx(),
            "query": q,
            "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"
        }),
    ) {
        collect_ytm_songs_meta(&j, &mut out, &mut seen);
    }
    out
}

fn normalize_match_title(s: &str) -> String {
    let lower = s.to_lowercase();
    let base = lower
        .split('(')
        .next()
        .unwrap_or(&lower)
        .split('[')
        .next()
        .unwrap_or(&lower);
    base.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Enrich Loom catalog tracks with featuring artists from YouTube Music song search results.
pub fn enrich_tracks_from_ytm(
    tracks: &mut [ApiTrack],
    ytm_songs: &[(String, Vec<String>, String)],
) {
    for t in tracks.iter_mut() {
        let parsed = extract_feat_artists(&t.title, &t.artists);
        if parsed.len() > t.artists.len() {
            t.artists = parsed;
        }
        let norm_t = normalize_match_title(&t.title);
        let primary_artist = t
            .artists
            .first()
            .map(|a| a.to_lowercase())
            .unwrap_or_default();
        if norm_t.is_empty() || primary_artist.is_empty() {
            continue;
        }
        if let Some((_, best_artists, _)) = ytm_songs.iter().find(|(yt_title, yt_artists, _)| {
            if yt_artists.len() <= t.artists.len() {
                return false;
            }
            let norm_y = normalize_match_title(yt_title);
            let title_ok = norm_y == norm_t
                || (norm_t.len() >= 4 && (norm_y.contains(&norm_t) || norm_t.contains(&norm_y)));
            let artist_ok = yt_artists.iter().any(|a| {
                let al = a.to_lowercase();
                al == primary_artist || al.contains(&primary_artist) || primary_artist.contains(&al)
            });
            title_ok && artist_ok
        }) {
            t.artists = best_artists.clone();
        }
    }
}

/// Find the single best matching YouTube Music videoId for a Loom catalog track
pub fn find_youtube_video_id(track: &ApiTrack) -> Result<String, String> {
    find_youtube_video_candidates(track)?
        .into_iter()
        .next()
        .ok_or_else(|| "No YouTube Music match found for this track.".into())
}

fn soundcloud_client_id() -> Option<String> {
    static SC_CID: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    let lock = SC_CID.get_or_init(|| Mutex::new(None));
    if let Ok(g) = lock.lock() {
        if let Some(cid) = g.as_ref() {
            return Some(cid.clone());
        }
    }
    let html = http_agent(10)
        .get("https://soundcloud.com")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    let mut scripts: Vec<&str> = Vec::new();
    let mut rest = html.as_str();
    while let Some(pos) = rest.find("https://a-v2.sndcdn.com/assets/") {
        let tail = &rest[pos..];
        if let Some(end) = tail.find('"') {
            let url = &tail[..end];
            if url.ends_with(".js") {
                scripts.push(url);
            }
            rest = &tail[end..];
        } else {
            break;
        }
    }
    for script_url in scripts.into_iter().rev().take(5) {
        let Ok(mut res) = http_agent(10)
            .get(script_url)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .call()
        else {
            continue;
        };
        let Ok(js) = res.body_mut().read_to_string() else {
            continue;
        };
        if let Some(idx) = js.find("client_id:\"") {
            let after = &js[idx + "client_id:\"".len()..];
            if let Some(end) = after.find('"') {
                let cid = &after[..end];
                if (20..=40).contains(&cid.len())
                    && cid.chars().all(|c| c.is_ascii_alphanumeric())
                {
                    if let Ok(mut g) = lock.lock() {
                        *g = Some(cid.to_string());
                    }
                    return Some(cid.to_string());
                }
            }
        }
    }
    None
}

fn percent_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Combine fMP4 HLS init (`ftyp` + `moov`) and media segments (`styp` + `sidx` + `moof` + `mdat`)
/// into a single spec-compliant fMP4 with ONE unified `sidx` covering all segments so players
/// immediately know the exact full duration and can seek accurately to any timestamp!
fn assemble_fmp4_with_unified_sidx(init_bytes: &[u8], segments: &[Vec<u8>]) -> Vec<u8> {
    let mut ref_id: u32 = 1;
    let mut timescale: u32 = 44_100;
    let mut earliest_pts: u32 = 0;
    let mut got_header = false;

    let mut frags: Vec<(Vec<u8>, u32)> = Vec::with_capacity(segments.len());

    for seg in segments {
        let mut i = 0usize;
        let mut seg_dur: u32 = 0;
        let mut frag = Vec::with_capacity(seg.len());
        while i + 8 <= seg.len() {
            let sz = u32::from_be_bytes([seg[i], seg[i + 1], seg[i + 2], seg[i + 3]]) as usize;
            let typ = &seg[i + 4..i + 8];
            if sz < 8 || i + sz > seg.len() {
                break;
            }
            if typ == b"sidx" && sz >= 44 {
                let ver = seg[i + 8];
                if !got_header {
                    ref_id = u32::from_be_bytes([seg[i + 12], seg[i + 13], seg[i + 14], seg[i + 15]]);
                    timescale = u32::from_be_bytes([seg[i + 16], seg[i + 17], seg[i + 18], seg[i + 19]]);
                    if ver == 0 {
                        earliest_pts = u32::from_be_bytes([seg[i + 20], seg[i + 21], seg[i + 22], seg[i + 23]]);
                    } else if sz >= 48 {
                        earliest_pts = u32::from_be_bytes([seg[i + 24], seg[i + 25], seg[i + 26], seg[i + 27]]);
                    }
                    got_header = true;
                }
                let entry_off = if ver == 0 { i + 32 } else { i + 40 };
                let count_off = if ver == 0 { i + 30 } else { i + 38 };
                let count = u16::from_be_bytes([seg[count_off], seg[count_off + 1]]) as usize;
                for r in 0..count {
                    let eo = entry_off + r * 12;
                    if eo + 12 <= i + sz {
                        seg_dur = seg_dur.saturating_add(u32::from_be_bytes([
                            seg[eo + 4],
                            seg[eo + 5],
                            seg[eo + 6],
                            seg[eo + 7],
                        ]));
                    }
                }
            } else if typ != b"styp" {
                frag.extend_from_slice(&seg[i..i + sz]);
            }
            i += sz;
        }
        if !frag.is_empty() {
            frags.push((frag, seg_dur));
        }
    }

    if !got_header || frags.is_empty() || frags.len() > u16::MAX as usize {
        let mut flat = Vec::with_capacity(
            init_bytes.len() + segments.iter().map(|s| s.len()).sum::<usize>(),
        );
        flat.extend_from_slice(init_bytes);
        for s in segments {
            flat.extend_from_slice(s);
        }
        return flat;
    }

    let sidx_size = (32 + frags.len() * 12) as u32;
    let total_cap = init_bytes.len()
        + sidx_size as usize
        + frags.iter().map(|(f, _)| f.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_cap);
    out.extend_from_slice(init_bytes);

    // Unified version-0 sidx box covering all fragments
    out.extend_from_slice(&sidx_size.to_be_bytes());
    out.extend_from_slice(b"sidx");
    out.extend_from_slice(&0u32.to_be_bytes()); // version=0, flags=0
    out.extend_from_slice(&ref_id.to_be_bytes());
    out.extend_from_slice(&timescale.to_be_bytes());
    out.extend_from_slice(&earliest_pts.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // first_offset=0 (fragments start right after sidx)
    out.extend_from_slice(&0u16.to_be_bytes()); // reserved
    out.extend_from_slice(&(frags.len() as u16).to_be_bytes());

    for (frag, dur) in &frags {
        let ref_size = (frag.len() as u32) & 0x7FFF_FFFF;
        out.extend_from_slice(&ref_size.to_be_bytes());
        out.extend_from_slice(&dur.to_be_bytes());
        out.extend_from_slice(&0x9000_0000u32.to_be_bytes()); // starts_with_SAP=1, SAP_type=1
    }
    for (frag, _) in frags {
        out.extend_from_slice(&frag);
    }
    out
}

/// Resolve an official / clean full-length studio track from SoundCloud (160 kbps AAC-LC fMP4 HLS)
/// when YouTube Music hides a track behind Music Premium (e.g. PNL - Deux Frères).
fn resolve_soundcloud_fallback(track: &ApiTrack) -> Option<(ResolvedAudio, Vec<u8>)> {
    let cid = soundcloud_client_id()?;
    let artist = track.artists.first().map(String::as_str).unwrap_or("");
    let query = format!("{} {}", track.title, artist).trim().to_string();
    let encoded_q = percent_encode_component(&query);
    let search_url = format!(
        "https://api-v2.soundcloud.com/search/tracks?q={encoded_q}&client_id={cid}&limit=8"
    );
    let body = http_agent(10)
        .get(&search_url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    let json: serde_json::Value = serde_json::from_str(&body).ok()?;
    let collection = json.get("collection")?.as_array()?;

    let t_low = fold_diacritics_ascii(&track.title);
    let mut best: Option<(i64, u64, String, &serde_json::Value)> = None;

    for item in collection {
        let policy = item.get("policy").and_then(|v| v.as_str()).unwrap_or("");
        if policy.eq_ignore_ascii_case("SNIP") {
            continue;
        }
        let dur_ms = item.get("duration").and_then(|v| v.as_u64()).unwrap_or(0);
        let full_dur_ms = item
            .get("full_duration")
            .and_then(|v| v.as_u64())
            .unwrap_or(dur_ms);
        if dur_ms < 45_000 || full_dur_ms > dur_ms + 15_000 {
            continue;
        }
        let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let user = item
            .pointer("/user/username")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let all_text = format!("{title} {user}");
        let joined = fold_diacritics_ascii(&all_text);

        let mut score = 80i64 + score_title_and_artist(title, &all_text, &track.title, artist);
        if fold_diacritics_ascii(user).trim() == fold_diacritics_ascii(artist).trim() {
            score += 45;
        }
        if joined.contains("remix") && !t_low.contains("remix") {
            score -= 250;
        }
        if joined.contains("slowed")
            || joined.contains("sped up")
            || joined.contains("speed up")
            || joined.contains("reverb")
            || joined.contains("nightcore")
            || joined.contains("pitched")
            || joined.contains("8d")
            || joined.contains("mashup")
            || joined.contains("instrumental")
            || joined.contains("karaoke")
            || (joined.contains(" x ") && !t_low.contains(" x "))
            || (joined.contains("cover") && !t_low.contains("cover"))
            || (joined.contains("live") && !t_low.contains("live"))
        {
            score -= 250;
        }
        if track.duration_ms > 0 && dur_ms > 0 {
            let diff_sec = (track.duration_ms as i64 - dur_ms as i64).abs() / 1000;
            if diff_sec <= 5 {
                score += 80;
            } else if diff_sec <= 12 {
                score += 40;
            } else if diff_sec > 20 {
                score -= 180;
            } else {
                score -= diff_sec.min(100);
            }
        }
        if score >= 210 {
            let auth = item
                .get("track_authorization")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
                best = Some((score, dur_ms, auth, item));
            }
        }
    }

    let (_, dur_ms, auth, item) = best?;
    let transcodings = item.pointer("/media/transcodings")?.as_array()?;
    let encoded_auth = percent_encode_component(&auth);

    // Prefer 160kbps AAC-LC fMP4 HLS (audio/mp4; codecs="mp4a.40.2") or progressive MP3
    let mut ordered: Vec<&serde_json::Value> = transcodings
        .iter()
        .filter(|t| !t.get("snipped").and_then(|v| v.as_bool()).unwrap_or(false))
        .collect();
    ordered.sort_by_key(|t| {
        let mime = t.pointer("/format/mime_type").and_then(|v| v.as_str()).unwrap_or("");
        let preset = t.get("preset").and_then(|v| v.as_str()).unwrap_or("");
        let proto = t.pointer("/format/protocol").and_then(|v| v.as_str()).unwrap_or("");
        if proto == "progressive" {
            0
        } else if mime.contains("mp4a.40.2") && preset.contains("160") {
            1
        } else if mime.contains("mp4a.40.2") {
            2
        } else {
            3
        }
    });

    for t in ordered {
        let Some(base_url) = t.get("url").and_then(|v| v.as_str()) else {
            continue;
        };
        let proto = t
            .pointer("/format/protocol")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let sep = if base_url.contains('?') { '&' } else { '?' };
        let req_url = format!("{base_url}{sep}client_id={cid}&track_authorization={encoded_auth}");
        let Ok(mut res) = http_agent(10)
            .get(&req_url)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .call()
        else {
            continue;
        };
        if !(200..300).contains(&res.status().as_u16()) {
            continue;
        }
        let Ok(txt) = res.body_mut().read_to_string() else {
            continue;
        };
        let Ok(j) = serde_json::from_str::<serde_json::Value>(&txt) else {
            continue;
        };
        let Some(stream_url) = j.get("url").and_then(|v| v.as_str()) else {
            continue;
        };

        if proto == "progressive" {
            if let Ok(bytes) = download_direct_url(stream_url, None) {
                if bytes.len() > 100_000 {
                    return Some((
                        ResolvedAudio {
                            video_id: String::new(),
                            url: stream_url.to_string(),
                            user_agent: "Mozilla/5.0".to_string(),
                            duration_ms: dur_ms,
                            content_length: Some(bytes.len() as u64),
                            client_used: "SOUNDCLOUD",
                            is_partial_preview: false,
                        },
                        bytes,
                    ));
                }
            }
        } else if proto == "hls" {
            let Ok(mut m3u8_res) = http_agent(10)
                .get(stream_url)
                .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
                .call()
            else {
                continue;
            };
            let Ok(m3u8) = m3u8_res.body_mut().read_to_string() else {
                continue;
            };
            let mut init_url: Option<String> = None;
            let mut media_urls: Vec<String> = Vec::new();
            for line in m3u8.lines() {
                let l = line.trim();
                if let Some(rest) = l.strip_prefix("#EXT-X-MAP:URI=\"") {
                    if let Some(end) = rest.find('"') {
                        init_url = Some(rest[..end].to_string());
                    }
                } else if !l.is_empty() && !l.starts_with('#') {
                    media_urls.push(l.to_string());
                }
            }
            if media_urls.is_empty() || media_urls.len() > 200 {
                continue;
            }
            let agent = http_agent(15);
            let fetch_seg = |u: &str| -> Option<Vec<u8>> {
                let mut r = agent
                    .get(u)
                    .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
                    .call()
                    .ok()?;
                if !(200..300).contains(&r.status().as_u16()) {
                    return None;
                }
                r.body_mut().with_config().limit(16 * 1024 * 1024).read_to_vec().ok()
            };

            let init_bytes = match init_url.as_deref() {
                Some(u) => match fetch_seg(u) {
                    Some(b) => b,
                    None => continue,
                },
                None => Vec::new(),
            };

            let mut seg_chunks: Vec<Vec<u8>> = Vec::with_capacity(media_urls.len());
            let mut ok = true;
            for seg in &media_urls {
                if let Some(b) = fetch_seg(seg) {
                    seg_chunks.push(b);
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }

            let out = if !init_bytes.is_empty() {
                assemble_fmp4_with_unified_sidx(&init_bytes, &seg_chunks)
            } else {
                let mut flat = Vec::with_capacity(seg_chunks.iter().map(|c| c.len()).sum());
                for c in seg_chunks {
                    flat.extend_from_slice(&c);
                }
                flat
            };

            if out.len() > 100_000 {
                return Some((
                    ResolvedAudio {
                        video_id: String::new(),
                        url: stream_url.to_string(),
                        user_agent: "Mozilla/5.0".to_string(),
                        duration_ms: dur_ms,
                        content_length: Some(out.len() as u64),
                        client_used: "SOUNDCLOUD_AAC160",
                        is_partial_preview: false,
                    },
                    out,
                ));
            }
        }
    }
    None
}

/// Resolve and download playable audio trying the cached videoId first, then automatically
/// falling back to SoundCloud (160k AAC-LC) for YTM Music-Premium-only tracks, and alternate
/// YouTube Web candidates!
pub fn resolve_track_audio_with_fallback(
    track: &ApiTrack,
    cached_vid: Option<String>,
    quality: &str,
) -> Result<(String, ResolvedAudio, Vec<u8>, Vec<String>), String> {
    let mut tried: Vec<String> = Vec::new();
    let mut last_err = "Could not resolve playable audio stream.".to_string();
    let mut best_partial: Option<(String, ResolvedAudio, Vec<u8>)> = None;
    let mut resolved_artists: Vec<String> = Vec::new();

    let is_suspiciously_short = |resolved: &ResolvedAudio, bytes: &[u8]| -> bool {
        if resolved.is_partial_preview {
            return true;
        }
        if track.duration_ms > 45_000 {
            let measured = crate::audio::probe_duration_ms(bytes)
                .filter(|&d| d > 0)
                .unwrap_or(resolved.duration_ms);
            if measured > 0 && measured + 20_000 < track.duration_ms {
                return true;
            }
        }
        false
    };

    let consider_candidate =
        |vid: String,
         best_partial: &mut Option<(String, ResolvedAudio, Vec<u8>)>,
         last_err: &mut String|
         -> Option<(String, ResolvedAudio, Vec<u8>)> {
            match resolve_and_download_audio(&vid, quality) {
                Ok((resolved, bytes)) => {
                    if !is_suspiciously_short(&resolved, &bytes) {
                        return Some((vid, resolved, bytes));
                    }
                    let replace = best_partial
                        .as_ref()
                        .map(|(_, _, prev)| bytes.len() > prev.len())
                        .unwrap_or(true);
                    if replace {
                        *best_partial = Some((vid, resolved, bytes));
                    }
                    None
                }
                Err(e) => {
                    *last_err = e;
                    None
                }
            }
        };

    if let Some(vid) = cached_vid {
        tried.push(vid.clone());
        if let Some((v, r, b)) = consider_candidate(vid, &mut best_partial, &mut last_err) {
            return Ok((v, r, b, resolved_artists));
        }
    }

    let (ytm_vids, web_vids, ytm_artists) = find_youtube_video_candidates_tiered(track);
    if !ytm_artists.is_empty() {
        resolved_artists = ytm_artists;
    }

    // Tier 1: Official YouTube Music studio songs ONLY
    for vid in ytm_vids {
        if tried.contains(&vid) {
            continue;
        }
        tried.push(vid.clone());
        if let Some((v, r, b)) = consider_candidate(vid, &mut best_partial, &mut last_err) {
            return Ok((v, r, b, resolved_artists));
        }
    }

    // Tier 2: SoundCloud official / clean 160 kbps AAC-LC studio track
    if let Some((sc_resolved, sc_bytes)) = resolve_soundcloud_fallback(track) {
        return Ok((String::new(), sc_resolved, sc_bytes, resolved_artists));
    }

    // Tier 3: YouTube Web ONLY if neither YouTube Music nor SoundCloud succeeded
    for vid in web_vids {
        if tried.contains(&vid) {
            continue;
        }
        tried.push(vid.clone());
        if let Some((v, r, b)) = consider_candidate(vid, &mut best_partial, &mut last_err) {
            return Ok((v, r, b, resolved_artists));
        }
    }

    if let Some((v, r, b)) = best_partial {
        return Ok((v, r, b, resolved_artists));
    }

    Err(last_err)
}

fn split_artist_names(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    // Normalize common featuring separators (" & ", " feat. ", " ft. ", " x ") into commas
    let normalized = trimmed
        .replace(" & ", ", ")
        .replace(" feat. ", ", ")
        .replace(" Feat. ", ", ")
        .replace(" FEAT. ", ", ")
        .replace(" feat ", ", ")
        .replace(" ft. ", ", ")
        .replace(" Ft. ", ", ")
        .replace(" FT. ", ", ")
        .replace(" ft ", ", ")
        .replace(" x ", ", ")
        .replace(" X ", ", ");
    let mut out: Vec<String> = Vec::new();
    for part in normalized.split(',') {
        let p = part.trim();
        if !p.is_empty() && !out.iter().any(|existing| existing.eq_ignore_ascii_case(p)) {
            out.push(p.to_string());
        }
    }
    out
}

fn extract_artists_from_runs(runs: Option<&Vec<serde_json::Value>>) -> Vec<String> {
    let Some(runs) = runs else {
        return Vec::new();
    };
    let mut before_bullet = String::new();
    for run in runs {
        let Some(txt) = run.get("text").and_then(|v| v.as_str()) else {
            continue;
        };
        if txt.contains('•') || txt.contains('·') {
            let head = txt
                .split('•')
                .next()
                .unwrap_or("")
                .split('·')
                .next()
                .unwrap_or("");
            before_bullet.push_str(head);
            break;
        }
        before_bullet.push_str(txt);
    }
    let trimmed = before_bullet.trim();
    if trimmed.eq_ignore_ascii_case("song") || trimmed.eq_ignore_ascii_case("video") {
        // Sometimes YTM puts "Song • Artist1 & Artist2 • Album" -> take the second bullet segment!
        let full: String = runs
            .iter()
            .filter_map(|r| r.get("text").and_then(|v| v.as_str()))
            .collect();
        if let Some(seg) = full
            .split(['•', '·'])
            .map(|s| s.trim())
            .find(|s| {
                !s.is_empty()
                    && !s.eq_ignore_ascii_case("song")
                    && !s.eq_ignore_ascii_case("video")
                    && !s.to_lowercase().contains("plays")
                    && !s.to_lowercase().contains("views")
                    && parse_duration_text(s).is_none()
            })
        {
            return split_artist_names(seg);
        }
    }
    split_artist_names(trimmed)
}

fn collect_radio_panel_items(
    val: &serde_json::Value,
    out: &mut Vec<(String, ApiTrack)>,
    seen_vids: &mut std::collections::HashSet<String>,
) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(r) = map.get("playlistPanelVideoRenderer") {
                if let Some(vid) = r.get("videoId").and_then(|v| v.as_str()) {
                    if vid.len() == 11 && seen_vids.insert(vid.to_string()) {
                        let title = r
                            .pointer("/title/runs/0/text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let mut artists = extract_artists_from_runs(
                            r.pointer("/longBylineText/runs")
                                .or_else(|| r.pointer("/shortBylineText/runs"))
                                .and_then(|v| v.as_array()),
                        );
                        if artists.is_empty() {
                            artists.push("Unknown artist".to_string());
                        }
                        let dur_ms = r
                            .pointer("/lengthText/runs/0/text")
                            .and_then(|v| v.as_str())
                            .and_then(parse_duration_text)
                            .unwrap_or(0);
                        let cover_url = r
                            .pointer("/thumbnail/thumbnails")
                            .and_then(|v| v.as_array())
                            .and_then(|arr| arr.last())
                            .and_then(|t| t.get("url"))
                            .and_then(|v| v.as_str())
                            .map(|u| {
                                // Upgrade YTM thumbnail size to crisp 544×544 square when possible
                                if let Some(idx) = u.find("=w") {
                                    format!("{}=w544-h544-l90-rj", &u[..idx])
                                } else {
                                    u.to_string()
                                }
                            });

                        if !title.is_empty() {
                            let track = ApiTrack {
                                id: format!("yt:{vid}"),
                                title,
                                artists,
                                album: None,
                                duration_ms: dur_ms,
                                cover_url,
                            };
                            out.push((vid.to_string(), track));
                        }
                    }
                }
            }
            for v in map.values() {
                collect_radio_panel_items(v, out, seen_vids);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_radio_panel_items(v, out, seen_vids);
            }
        }
        _ => {}
    }
}

/// Real YouTube Music ML Radio (`RDAMVM<videoId>`) via WEB_REMIX `/youtubei/v1/next`.
/// Returns genuine, high-relevance song recommendations with their exact videoIds & 544×544 covers.
pub fn fetch_radio_tracks(
    seed_video_id: &str,
    limit: usize,
) -> Result<Vec<(String, ApiTrack)>, String> {
    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250317.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "videoId": seed_video_id,
        "playlistId": format!("RDAMVM{seed_video_id}"),
        "isAudioOnly": true
    });

    let mut res = http_agent(12)
        .post("https://music.youtube.com/youtubei/v1/next?prettyPrint=false")
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .header("Origin", "https://music.youtube.com")
        .send_json(&payload)
        .map_err(|e| format!("Radio request failed: {e}"))?;

    if !(200..300).contains(&res.status().as_u16()) {
        return Err(format!("Radio returned HTTP {}", res.status().as_u16()));
    }

    let text = res.body_mut().read_to_string().unwrap_or_default();
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "Invalid radio response".to_string())?;

    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();
    seen.insert(seed_video_id.to_string()); // exclude the seed itself
    collect_radio_panel_items(&json, &mut items, &mut seen);
    items.truncate(limit);
    Ok(items)
}

fn collect_genre_buttons(val: &serde_json::Value, out: &mut Vec<(String, String)>) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(r) = map.get("musicNavigationButtonRenderer") {
                if let (Some(title), Some(params)) = (
                    r.pointer("/buttonText/runs/0/text").and_then(|v| v.as_str()),
                    r.pointer("/clickCommand/browseEndpoint/params")
                        .and_then(|v| v.as_str()),
                ) {
                    out.push((title.to_string(), params.to_string()));
                }
            }
            for v in map.values() {
                collect_genre_buttons(v, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_genre_buttons(v, out);
            }
        }
        _ => {}
    }
}

fn collect_vl_playlist_ids(val: &serde_json::Value, out: &mut Vec<String>) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(id) = map.get("browseId").and_then(|v| v.as_str()) {
                if id.starts_with("VL") && !out.iter().any(|x| x == id) {
                    out.push(id.to_string());
                }
            }
            for v in map.values() {
                collect_vl_playlist_ids(v, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_vl_playlist_ids(v, out);
            }
        }
        _ => {}
    }
}

fn collect_playlist_browse_tracks(
    val: &serde_json::Value,
    out: &mut Vec<(String, ApiTrack)>,
    seen: &mut std::collections::HashSet<String>,
) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(r) = map.get("musicResponsiveListItemRenderer") {
                if let Some(vid) = extract_ytm_video_id(r) {
                    if seen.insert(vid.clone()) {
                        let cols = r.get("flexColumns").and_then(|v| v.as_array());
                        let title = cols
                            .and_then(|c| c.first())
                            .and_then(|c0| {
                                c0.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
                            })
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let mut artists = extract_artists_from_runs(
                            cols.and_then(|c| c.get(1))
                                .and_then(|c1| {
                                    c1.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
                                })
                                .and_then(|v| v.as_array()),
                        );
                        if artists.is_empty() {
                            artists.push("Unknown artist".to_string());
                        }
                        let mut texts = Vec::new();
                        collect_runs_text(r, &mut texts);
                        let dur_ms = texts
                            .iter()
                            .rev()
                            .find_map(|t| parse_duration_text(t))
                            .unwrap_or(0);
                        let cover_url = r
                            .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
                            .and_then(|v| v.as_array())
                            .and_then(|arr| arr.last())
                            .and_then(|t| t.get("url"))
                            .and_then(|v| v.as_str())
                            .map(|u| {
                                if let Some(idx) = u.find("=w") {
                                    format!("{}=w544-h544-l90-rj", &u[..idx])
                                } else {
                                    u.to_string()
                                }
                            });

                        if !title.is_empty() {
                            out.push((
                                vid.clone(),
                                ApiTrack {
                                    id: format!("yt:{vid}"),
                                    title,
                                    artists,
                                    album: None,
                                    duration_ms: dur_ms,
                                    cover_url,
                                },
                            ));
                        }
                    }
                }
            }
            for v in map.values() {
                collect_playlist_browse_tracks(v, out, seen);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_playlist_browse_tracks(v, out, seen);
            }
        }
        _ => {}
    }
}

/// Fetch genuine curated tracks for a real musical genre/mood from YouTube Music's official
/// `FEmusic_moods_and_genres` catalog (NEVER a literal text search for the genre word!).
pub fn fetch_genre_tracks(genre_name: &str, limit: usize) -> Result<Vec<(String, ApiTrack)>, String> {
    let client_ctx = serde_json::json!({
        "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": "1.20250317.01.00",
            "hl": "en",
            "gl": "US"
        }
    });

    // 1. Fetch official Moods & Genres directory
    let mut gres = http_agent(10)
        .post("https://music.youtube.com/youtubei/v1/browse?prettyPrint=false")
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .header("Origin", "https://music.youtube.com")
        .send_json(&serde_json::json!({
            "context": client_ctx,
            "browseId": "FEmusic_moods_and_genres"
        }))
        .map_err(|e| format!("Genre browse failed: {e}"))?;

    let gtext = gres.body_mut().read_to_string().unwrap_or_default();
    let gjson: serde_json::Value =
        serde_json::from_str(&gtext).map_err(|_| "Invalid genre directory".to_string())?;

    let mut cats = Vec::new();
    collect_genre_buttons(&gjson, &mut cats);

    let needle = genre_name.to_lowercase();
    let params = cats
        .iter()
        .find(|(t, _)| t.to_lowercase() == needle)
        .or_else(|| cats.iter().find(|(t, _)| t.to_lowercase().contains(&needle)))
        .map(|(_, p)| p.clone())
        .ok_or_else(|| format!("Genre \"{genre_name}\" unavailable."))?;

    // 2. Browse the selected genre category to get its official curated playlists
    let mut cres = http_agent(10)
        .post("https://music.youtube.com/youtubei/v1/browse?prettyPrint=false")
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .header("Origin", "https://music.youtube.com")
        .send_json(&serde_json::json!({
            "context": client_ctx,
            "browseId": "FEmusic_moods_and_genres_category",
            "params": params
        }))
        .map_err(|e| format!("Genre category failed: {e}"))?;

    let ctext = cres.body_mut().read_to_string().unwrap_or_default();
    let cjson: serde_json::Value =
        serde_json::from_str(&ctext).map_err(|_| "Invalid genre category".to_string())?;

    let mut pl_ids = Vec::new();
    collect_vl_playlist_ids(&cjson, &mut pl_ids);
    let playlist_browse_id = pl_ids
        .into_iter()
        .next()
        .ok_or_else(|| format!("No curated playlist found for {genre_name}."))?;

    // 3. Browse the official curated playlist and extract its real tracks
    let mut pres = http_agent(12)
        .post("https://music.youtube.com/youtubei/v1/browse?prettyPrint=false")
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .header("Origin", "https://music.youtube.com")
        .send_json(&serde_json::json!({
            "context": client_ctx,
            "browseId": playlist_browse_id
        }))
        .map_err(|e| format!("Playlist browse failed: {e}"))?;

    let ptext = pres.body_mut().read_to_string().unwrap_or_default();
    let pjson: serde_json::Value =
        serde_json::from_str(&ptext).map_err(|_| "Invalid genre playlist".to_string())?;

    let mut tracks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    collect_playlist_browse_tracks(&pjson, &mut tracks, &mut seen);
    tracks.truncate(limit);
    if tracks.is_empty() {
        return Err(format!("No tracks found for {genre_name}."));
    }
    Ok(tracks)
}

// ─── Rich Multi-Entity Discovery: Artists, Albums & External Playlists ────────

#[derive(Debug, Clone)]
pub struct YtmArtistSummary {
    pub browse_id: String,
    pub name: String,
    pub subtitle: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct YtmAlbumSummary {
    pub browse_id: String,
    pub title: String,
    pub subtitle: String,
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct YtmPlaylistSummary {
    pub browse_id: String,
    pub title: String,
    pub subtitle: String,
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct YtmSearchBundle {
    pub artists: Vec<YtmArtistSummary>,
    pub albums: Vec<YtmAlbumSummary>,
    pub playlists: Vec<YtmPlaylistSummary>,
}

#[derive(Debug, Clone)]
pub struct YtmArtistDetail {
    #[allow(dead_code)]
    pub browse_id: String,
    pub name: String,
    pub subscribers: Option<String>,
    pub monthly_listeners: Option<String>,
    pub description: Option<String>,
    pub banner_url: Option<String>,
    pub top_songs: Vec<(String, ApiTrack)>,
    pub albums: Vec<YtmAlbumSummary>,
    pub singles: Vec<YtmAlbumSummary>,
    pub playlists: Vec<YtmPlaylistSummary>,
    pub related_artists: Vec<YtmArtistSummary>,
}

#[derive(Debug, Clone)]
pub struct YtmCollectionDetail {
    #[allow(dead_code)]
    pub browse_id: String,
    pub title: String,
    pub subtitle: String,
    pub second_subtitle: Option<String>,
    pub artist_name: Option<String>,
    pub artist_browse_id: Option<String>,
    pub cover_url: Option<String>,
    pub tracks: Vec<(String, ApiTrack)>,
}

fn upgrade_ytm_thumb(url: &str, size: u32) -> String {
    if let Some(idx) = url.find("=w") {
        format!("{}=w{size}-h{size}-l90-rj", &url[..idx])
    } else {
        url.to_string()
    }
}

fn ytm_post(endpoint: &str, body: &serde_json::Value) -> Result<serde_json::Value, String> {
    let mut res = http_agent(12)
        .post(&format!(
            "https://music.youtube.com/youtubei/v1/{endpoint}?prettyPrint=false"
        ))
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .header("Origin", "https://music.youtube.com")
        .send_json(body)
        .map_err(|e| format!("YouTube Music request failed: {e}"))?;
    if !(200..300).contains(&res.status().as_u16()) {
        return Err(format!("YouTube Music HTTP {}", res.status().as_u16()));
    }
    let text = res.body_mut().read_to_string().unwrap_or_default();
    serde_json::from_str(&text).map_err(|_| "Invalid YouTube Music JSON response".to_string())
}

fn ytm_client_ctx() -> serde_json::Value {
    serde_json::json!({
        "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": "1.20250317.01.00",
            "hl": "en",
            "gl": "US"
        }
    })
}

fn join_runs(val: Option<&serde_json::Value>) -> String {
    val.and_then(|v| v.get("runs"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
                .collect::<String>()
        })
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn last_thumb_url(val: Option<&serde_json::Value>, size: u32) -> Option<String> {
    val.and_then(|v| v.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|v| v.as_str())
        .map(|u| upgrade_ytm_thumb(u, size))
}

fn collect_list_entities(
    val: &serde_json::Value,
    want_page_type: &str,
    out: &mut Vec<(String, String, String, Option<String>)>,
    seen: &mut std::collections::HashSet<String>,
) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(r) = map.get("musicResponsiveListItemRenderer") {
                let bid = r
                    .pointer("/navigationEndpoint/browseEndpoint/browseId")
                    .and_then(|v| v.as_str());
                let ptype = r
                    .pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if let Some(bid) = bid {
                    if ptype == want_page_type && seen.insert(bid.to_string()) {
                        let cols = r.get("flexColumns").and_then(|v| v.as_array());
                        let title = join_runs(
                            cols.and_then(|c| c.first())
                                .and_then(|c0| c0.pointer("/musicResponsiveListItemFlexColumnRenderer/text")),
                        );
                        let subtitle = join_runs(
                            cols.and_then(|c| c.get(1))
                                .and_then(|c1| c1.pointer("/musicResponsiveListItemFlexColumnRenderer/text")),
                        );
                        let thumb = last_thumb_url(
                            r.pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails"),
                            544,
                        );
                        if !title.is_empty() {
                            out.push((bid.to_string(), title, subtitle, thumb));
                        }
                    }
                }
            }
            for v in map.values() {
                collect_list_entities(v, want_page_type, out, seen);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_list_entities(v, want_page_type, out, seen);
            }
        }
        _ => {}
    }
}

/// Search Artists, Albums, and Community Playlists in parallel via YouTube Music WEB_REMIX.
pub fn search_rich_entities(query: &str) -> YtmSearchBundle {
    let q = query.trim().to_string();
    if q.is_empty() {
        return YtmSearchBundle::default();
    }

    let q1 = q.clone();
    let t_artists = std::thread::spawn(move || {
        let mut items = Vec::new();
        let mut seen = std::collections::HashSet::new();
        if let Ok(j) = ytm_post(
            "search",
            &serde_json::json!({
                "context": ytm_client_ctx(),
                "query": q1,
                "params": "EgWKAQIgAWoKEAkQBRAKEAMQBA%3D%3D"
            }),
        ) {
            collect_list_entities(&j, "MUSIC_PAGE_TYPE_ARTIST", &mut items, &mut seen);
        }
        items
            .into_iter()
            .take(12)
            .map(|(browse_id, name, subtitle, avatar_url)| YtmArtistSummary {
                browse_id,
                name,
                subtitle,
                avatar_url,
            })
            .collect::<Vec<_>>()
    });

    let q2 = q.clone();
    let t_albums = std::thread::spawn(move || {
        let mut items = Vec::new();
        let mut seen = std::collections::HashSet::new();
        if let Ok(j) = ytm_post(
            "search",
            &serde_json::json!({
                "context": ytm_client_ctx(),
                "query": q2,
                "params": "EgWKAQIYAWoKEAkQBRAKEAMQBA%3D%3D"
            }),
        ) {
            collect_list_entities(&j, "MUSIC_PAGE_TYPE_ALBUM", &mut items, &mut seen);
        }
        items
            .into_iter()
            .take(16)
            .map(|(browse_id, title, subtitle, cover_url)| YtmAlbumSummary {
                browse_id,
                title,
                subtitle,
                cover_url,
            })
            .collect::<Vec<_>>()
    });

    let t_playlists = std::thread::spawn(move || {
        let mut items = Vec::new();
        let mut seen = std::collections::HashSet::new();
        if let Ok(j) = ytm_post(
            "search",
            &serde_json::json!({
                "context": ytm_client_ctx(),
                "query": q,
                "params": "EgeKAQQoAEABagoQAxAEEAkQBRAK"
            }),
        ) {
            collect_list_entities(&j, "MUSIC_PAGE_TYPE_PLAYLIST", &mut items, &mut seen);
        }
        items
            .into_iter()
            .take(16)
            .map(|(browse_id, title, subtitle, cover_url)| YtmPlaylistSummary {
                browse_id,
                title,
                subtitle,
                cover_url,
            })
            .collect::<Vec<_>>()
    });

    YtmSearchBundle {
        artists: t_artists.join().unwrap_or_default(),
        albums: t_albums.join().unwrap_or_default(),
        playlists: t_playlists.join().unwrap_or_default(),
    }
}

fn find_first_object<'a>(val: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(found) = map.get(key) {
                return Some(found);
            }
            for v in map.values() {
                if let Some(found) = find_first_object(v, key) {
                    return Some(found);
                }
            }
            None
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                if let Some(found) = find_first_object(v, key) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

fn collect_artist_shelves(
    val: &serde_json::Value,
    top_songs: &mut Vec<(String, ApiTrack)>,
    albums: &mut Vec<YtmAlbumSummary>,
    singles: &mut Vec<YtmAlbumSummary>,
    playlists: &mut Vec<YtmPlaylistSummary>,
    related_artists: &mut Vec<YtmArtistSummary>,
) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(shelf) = map.get("musicShelfRenderer") {
                let mut seen = std::collections::HashSet::new();
                collect_playlist_browse_tracks(shelf, top_songs, &mut seen);
            }
            if let Some(carousel) = map.get("musicCarouselShelfRenderer") {
                let shelf_title = join_runs(
                    carousel.pointer("/header/musicCarouselShelfBasicHeaderRenderer/title"),
                )
                .to_lowercase();
                if let Some(contents) = carousel.get("contents").and_then(|v| v.as_array()) {
                    for item in contents {
                        let Some(r) = item.get("musicTwoRowItemRenderer") else {
                            continue;
                        };
                        let Some(bid) = r
                            .pointer("/navigationEndpoint/browseEndpoint/browseId")
                            .and_then(|v| v.as_str())
                        else {
                            continue;
                        };
                        let title = join_runs(r.get("title"));
                        let subtitle = join_runs(r.get("subtitle"));
                        let cover = last_thumb_url(
                            r.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails"),
                            544,
                        );
                        if title.is_empty() {
                            continue;
                        }
                        if shelf_title.contains("album") {
                            albums.push(YtmAlbumSummary {
                                browse_id: bid.to_string(),
                                title,
                                subtitle,
                                cover_url: cover,
                            });
                        } else if shelf_title.contains("single") {
                            singles.push(YtmAlbumSummary {
                                browse_id: bid.to_string(),
                                title,
                                subtitle,
                                cover_url: cover,
                            });
                        } else if shelf_title.contains("featured")
                            || shelf_title.contains("playlist")
                        {
                            if bid.starts_with("VL") {
                                playlists.push(YtmPlaylistSummary {
                                    browse_id: bid.to_string(),
                                    title,
                                    subtitle,
                                    cover_url: cover,
                                });
                            }
                        } else if shelf_title.contains("fans") || shelf_title.contains("similar") {
                            related_artists.push(YtmArtistSummary {
                                browse_id: bid.to_string(),
                                name: title,
                                subtitle,
                                avatar_url: cover,
                            });
                        }
                    }
                }
            }
            for v in map.values() {
                collect_artist_shelves(v, top_songs, albums, singles, playlists, related_artists);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_artist_shelves(v, top_songs, albums, singles, playlists, related_artists);
            }
        }
        _ => {}
    }
}

/// Fetch full Artist page: banner, subscribers/monthly listeners, bio, top songs, albums, singles,
/// featured playlists, and related artists!
pub fn fetch_artist_by_name(name: &str) -> Result<YtmArtistDetail, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Empty artist name".into());
    }
    let j = ytm_post(
        "search",
        &serde_json::json!({
            "context": ytm_client_ctx(),
            "query": trimmed,
            "params": "EgWKAQIgAWoKEAkQBRAKEAMQBA%3D%3D"
        }),
    )?;
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();
    collect_list_entities(&j, "MUSIC_PAGE_TYPE_ARTIST", &mut items, &mut seen);
    let picked = items
        .iter()
        .find(|(_, n, _, _)| n.eq_ignore_ascii_case(trimmed))
        .or_else(|| items.first())
        .ok_or_else(|| format!("Artist \"{trimmed}\" not found"))?;
    fetch_artist_detail(&picked.0)
}

pub fn fetch_artist_detail(browse_id: &str) -> Result<YtmArtistDetail, String> {
    let json = ytm_post(
        "browse",
        &serde_json::json!({
            "context": ytm_client_ctx(),
            "browseId": browse_id
        }),
    )?;

    let header = json
        .pointer("/header/musicImmersiveHeaderRenderer")
        .or_else(|| json.pointer("/header/musicVisualHeaderRenderer"))
        .ok_or_else(|| "Artist not found.".to_string())?;

    let name = join_runs(header.get("title"));
    let subscribers = {
        let s = join_runs(
            header.pointer("/subscriptionButton/subscribeButtonRenderer/subscriberCountText"),
        );
        if s.is_empty() { None } else { Some(s) }
    };
    let monthly_listeners = {
        let m = join_runs(header.get("monthlyListenerCount"));
        if m.is_empty() { None } else { Some(m) }
    };
    let description = {
        let d = join_runs(header.get("description"));
        if d.is_empty() { None } else { Some(d) }
    };
    let banner_url = header
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|v| v.as_str())
        .map(String::from);

    let mut top_songs = Vec::new();
    let mut albums = Vec::new();
    let mut singles = Vec::new();
    let mut playlists = Vec::new();
    let mut related_artists = Vec::new();
    collect_artist_shelves(
        &json,
        &mut top_songs,
        &mut albums,
        &mut singles,
        &mut playlists,
        &mut related_artists,
    );

    Ok(YtmArtistDetail {
        browse_id: browse_id.to_string(),
        name,
        subscribers,
        monthly_listeners,
        description,
        banner_url,
        top_songs,
        albums,
        singles,
        playlists,
        related_artists,
    })
}

/// Fetch full Album (`MPREb_...`) or External Playlist (`VL...`) page with metadata and full tracklist!
pub fn fetch_collection_detail(browse_id: &str) -> Result<YtmCollectionDetail, String> {
    let json = ytm_post(
        "browse",
        &serde_json::json!({
            "context": ytm_client_ctx(),
            "browseId": browse_id
        }),
    )?;

    let header = find_first_object(&json, "musicResponsiveHeaderRenderer")
        .or_else(|| find_first_object(&json, "musicDetailHeaderRenderer"))
        .ok_or_else(|| "Collection not found.".to_string())?;

    let title = join_runs(header.get("title"));
    let subtitle = join_runs(header.get("subtitle"));
    let second_subtitle = {
        let s = join_runs(header.get("secondSubtitle"));
        if s.is_empty() { None } else { Some(s) }
    };
    let artist_name = {
        let a = join_runs(header.get("straplineTextOne"));
        if a.is_empty() { None } else { Some(a) }
    };
    let artist_browse_id = header
        .pointer("/straplineTextOne/runs/0/navigationEndpoint/browseEndpoint/browseId")
        .and_then(|v| v.as_str())
        .map(String::from);
    let cover_url = last_thumb_url(
        header
            .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
            .or_else(|| header.pointer("/thumbnail/croppedSquareThumbnailRenderer/thumbnail/thumbnails")),
        544,
    );

    let mut tracks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    collect_playlist_browse_tracks(&json, &mut tracks, &mut seen);

    // Album tracks in YTM omit per-track cover & sometimes artist — inherit cleanly from album header!
    let is_album = browse_id.starts_with("MPREb_");
    for (_, t) in &mut tracks {
        if t.cover_url.is_none() {
            t.cover_url = cover_url.clone();
        }
        if is_album {
            t.album = Some(title.clone());
            if (t.artists.is_empty() || t.artists[0] == "Unknown artist")
                && artist_name.is_some()
            {
                t.artists = vec![artist_name.clone().unwrap()];
            }
        }
    }

    Ok(YtmCollectionDetail {
        browse_id: browse_id.to_string(),
        title,
        subtitle,
        second_subtitle,
        artist_name,
        artist_browse_id,
        cover_url,
        tracks,
    })
}

fn collect_stream_candidates(
    json: &serde_json::Value,
    _quality: &str,
) -> Vec<(String, u64, Option<u64>)> {
    let Some(streaming_data) = json.get("streamingData") else {
        return Vec::new();
    };

    let mut adaptive_m4a: Vec<(i64, String, u64, Option<u64>)> = Vec::new();

    if let Some(adaptive) = streaming_data.get("adaptiveFormats").and_then(|v| v.as_array()) {
        for fmt in adaptive {
            let Some(url) = fmt.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            let mime = fmt.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
            if !mime.starts_with("audio/mp4") || !mime.contains("mp4a") {
                continue;
            }
            let itag = fmt.get("itag").and_then(|v| v.as_u64()).unwrap_or(0);
            let sample_rate = fmt
                .get("audioSampleRate")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            // NEVER select 22.05kHz HE-AAC SBR (itag 139 / mp4a.40.5) which decodes muffled
            // like a cassette tape without SBR — skip it so we move on to a clean 44.1/48kHz AAC-LC stream!
            if itag == 139 || mime.contains("mp4a.40.5") || (sample_rate > 0 && sample_rate < 44_100)
            {
                continue;
            }
            let channels = fmt.get("audioChannels").and_then(|v| v.as_u64()).unwrap_or(2);
            let avg_bitrate = fmt
                .get("averageBitrate")
                .and_then(|v| v.as_u64())
                .or_else(|| fmt.get("bitrate").and_then(|v| v.as_u64()))
                .unwrap_or(0);
            let quality_str = fmt.get("audioQuality").and_then(|v| v.as_str()).unwrap_or("");

            // CRITICAL: Always prefer full-bandwidth 44.1/48kHz AAC-LC (mp4a.40.2, itag 141/140)
            // over 22.05kHz HE-AAC SBR (mp4a.40.5, itag 139) which sometimes reports bogus peak
            // bitrates on YouTube and decodes muffled like a cassette tape without SBR!
            let mut score: i64 = (avg_bitrate.min(512_000)) as i64;
            if mime.contains("mp4a.40.2") {
                score += 20_000_000;
            } else if mime.contains("mp4a.40.5") {
                score -= 20_000_000;
            }
            if sample_rate >= 44_100 {
                score += 10_000_000;
            }
            match quality_str {
                "AUDIO_QUALITY_HIGH" => score += 5_000_000,
                "AUDIO_QUALITY_MEDIUM" => score += 3_000_000,
                "AUDIO_QUALITY_LOW" => score -= 3_000_000,
                _ => {}
            }
            if itag == 141 {
                score += 4_000_000;
            } else if itag == 140 {
                score += 2_000_000;
            } else if itag == 139 {
                score -= 10_000_000;
            }
            if channels == 2 {
                score += 1_000_000;
            }

            let dur_ms = fmt
                .get("approxDurationMs")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let content_len = fmt
                .get("contentLength")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok());
            adaptive_m4a.push((score, url.to_string(), dur_ms, content_len));
        }
    }

    adaptive_m4a.sort_by(|a, b| b.0.cmp(&a.0));

    adaptive_m4a
        .into_iter()
        .map(|(_, url, dur, clen)| (url, dur, clen))
        .collect()
}

static VISITOR_ID_CACHE: OnceLock<Mutex<Option<(Instant, String)>>> = OnceLock::new();

fn fetch_visitor_id_fresh() -> Option<String> {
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
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(180 * attempt));
        }
        let Ok(mut res) = http_agent(10)
            .post("https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false")
            .header("User-Agent", VISIONOS_UA)
            .header("X-YouTube-Client-Name", "101")
            .header("X-YouTube-Client-Version", VISIONOS_VERSION)
            .send_json(&body)
        else {
            continue;
        };
        let Ok(text) = res.body_mut().read_to_string() else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        if let Some(vid) = json
            .get("responseContext")
            .and_then(|rc| rc.get("visitorData"))
            .and_then(|v| v.as_str())
        {
            if !vid.is_empty() {
                return Some(vid.to_string());
            }
        }
    }
    None
}

fn get_visitor_id(force_refresh: bool) -> Option<String> {
    let cache = VISITOR_ID_CACHE.get_or_init(|| Mutex::new(None));
    if !force_refresh {
        if let Ok(guard) = cache.lock() {
            if let Some((ts, ref vid)) = *guard {
                if ts.elapsed() < Duration::from_secs(600) {
                    return Some(vid.clone());
                }
            }
        }
    }
    let fresh = fetch_visitor_id_fresh()?;
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), fresh.clone()));
    }
    Some(fresh)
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

fn build_visionos_body(video_id: &str, visitor_id: Option<&str>) -> serde_json::Value {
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
    if let Some(vid) = visitor_id {
        visionos_client["visitorData"] = serde_json::json!(vid);
    }
    serde_json::json!({
        "videoId": video_id,
        "context": { "client": visionos_client },
        "contentCheckOk": true,
        "racyCheckOk": true
    })
}

/// Resolve and download playable audio bytes using VISIONOS (full unthrottled stream with automatic
/// fresh-visitorData retry), with ANDROID_VR and IOS fallbacks.
pub fn resolve_and_download_audio(
    video_id: &str,
    quality: &str,
) -> Result<(ResolvedAudio, Vec<u8>), String> {
    let endpoint = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
    let mut last_err = "Could not resolve playable audio stream.".to_string();
    let mut best_partial: Option<(ResolvedAudio, Vec<u8>)> = None;

    // 1. Primary: VISIONOS with cached/fresh visitorData; if attempt 1 fails or returns partial,
    //    force-refresh a brand-new visitorData and retry VISIONOS before touching capped clients!
    let mut active_visitor = get_visitor_id(false);
    for force_refresh in [false, true] {
        if force_refresh {
            active_visitor = get_visitor_id(true);
        }
        let body = build_visionos_body(video_id, active_visitor.as_deref());
        let Some(json) = request_player(
            endpoint,
            "101",
            VISIONOS_VERSION,
            VISIONOS_UA,
            &body,
            None,
            active_visitor.as_deref(),
            false,
        ) else {
            continue;
        };

        let candidates = collect_stream_candidates(&json, quality);
        for (url, dur_ms, content_length) in candidates {
            let mut resolved = ResolvedAudio {
                video_id: video_id.to_string(),
                url,
                user_agent: VISIONOS_UA.to_string(),
                duration_ms: dur_ms,
                content_length,
                client_used: "VISIONOS",
                is_partial_preview: false,
            };
            match download_audio_bytes(&resolved) {
                Ok((bytes, false)) => return Ok((resolved, bytes)),
                Ok((bytes, true)) => {
                    resolved.is_partial_preview = true;
                    let replace = best_partial
                        .as_ref()
                        .map(|(_, prev)| bytes.len() > prev.len())
                        .unwrap_or(true);
                    if replace {
                        best_partial = Some((resolved, bytes));
                    }
                }
                Err(e) => last_err = e,
            }
        }
    }

    // 2. Fallback clients: ANDROID_VR & IOS (only reached if VISIONOS couldn't serve this videoId)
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
    if let Some(vid) = &active_visitor {
        vr_client["visitorData"] = serde_json::json!(vid);
    }

    let mut ios_client = serde_json::json!({
        "clientName": "IOS",
        "clientVersion": IOS_VERSION,
        "deviceMake": "Apple",
        "deviceModel": "iPhone16,2",
        "osName": "iPhone",
        "osVersion": "18.3.2.22D82",
        "hl": "en",
        "gl": "US"
    });
    if let Some(vid) = &active_visitor {
        ios_client["visitorData"] = serde_json::json!(vid);
    }

    let fallbacks = [
        (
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
        ),
        (
            "IOS",
            "5",
            IOS_VERSION,
            IOS_UA,
            serde_json::json!({
                "videoId": video_id,
                "context": { "client": ios_client },
                "contentCheckOk": true,
                "racyCheckOk": true
            }),
        ),
    ];

    for (label, cid, cver, ua, body) in fallbacks {
        let Some(json) = request_player(
            endpoint,
            cid,
            cver,
            ua,
            &body,
            None,
            active_visitor.as_deref(),
            false,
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
                Ok((bytes, false)) => return Ok((resolved, bytes)),
                Ok((bytes, true)) => {
                    resolved.is_partial_preview = true;
                    let replace = best_partial
                        .as_ref()
                        .map(|(_, prev)| bytes.len() > prev.len())
                        .unwrap_or(true);
                    if replace {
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

fn parse_content_range_total(header_val: &str) -> Option<u64> {
    // Example: "bytes 0-1048575/3572475"
    let slash = header_val.rfind('/')?;
    let total_str = header_val[slash + 1..].trim();
    if total_str == "*" {
        return None;
    }
    total_str.parse::<u64>().ok()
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

/// Download the resolved M4A audio stream in 1 MiB finite chunks with per-chunk retry and
/// strict `Content-Range` completeness verification so a truncated file is NEVER silently
/// returned as a complete track!
pub fn download_audio_bytes(resolved: &ResolvedAudio) -> Result<(Vec<u8>, bool), String> {
    let agent = http_agent(45);
    const CHUNK_SIZE: u64 = 1024 * 1024; // 1 MiB finite ranges (~60-100ms per chunk on VISIONOS)
    const MAX_BYTES: u64 = 35 * 1024 * 1024;

    let mut known_total = resolved
        .content_length
        .filter(|&l| l > 0 && l <= MAX_BYTES);
    let mut total_len = known_total.unwrap_or(12 * 1024 * 1024);

    let mut out = Vec::with_capacity(total_len.min(6 * 1024 * 1024) as usize);
    let mut offset = 0u64;
    let mut is_partial = false;

    while offset < total_len {
        let end = (offset + CHUNK_SIZE - 1).min(total_len - 1);
        let range_hdr = format!("bytes={offset}-{end}");

        let mut chunk_ok: Option<Vec<u8>> = None;
        let mut hit_gvs_cap = false;
        let mut last_chunk_err = String::new();

        for attempt in 0..3u64 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(220 * attempt));
            }
            let mut res = match agent
                .get(&resolved.url)
                .header("User-Agent", &resolved.user_agent)
                .header("Accept", "*/*")
                .header("Range", &range_hdr)
                .call()
            {
                Ok(r) => r,
                Err(e) => {
                    last_chunk_err = format!("Audio download error: {e}");
                    continue;
                }
            };

            let status = res.status().as_u16();
            if status == 416 && offset > 0 {
                // Reached exact end of stream
                known_total = Some(offset);
                total_len = offset;
                chunk_ok = Some(Vec::new());
                break;
            }
            if status == 403 {
                if out.len() >= 256 * 1024 {
                    hit_gvs_cap = true;
                    break;
                }
                last_chunk_err = "Audio stream returned HTTP 403".to_string();
                break;
            }
            if status == 408 || status == 429 || (500..=599).contains(&status) {
                last_chunk_err = format!("Audio stream transient HTTP {status}");
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(format!("Audio stream returned HTTP {status}"));
            }

            if let Some(cr) = res
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_total)
            {
                if cr > 0 && cr <= MAX_BYTES {
                    known_total = Some(cr);
                    total_len = cr;
                }
            }

            match res
                .body_mut()
                .with_config()
                .limit(CHUNK_SIZE + 65536)
                .read_to_vec()
            {
                Ok(bytes) if !bytes.is_empty() => {
                    chunk_ok = Some(bytes);
                    break;
                }
                Ok(_) => {
                    last_chunk_err = "Empty audio chunk received".to_string();
                    continue;
                }
                Err(e) => {
                    last_chunk_err = format!("Failed reading audio chunk: {e}");
                    continue;
                }
            }
        }

        if hit_gvs_cap {
            is_partial = true;
            break;
        }

        let Some(chunk) = chunk_ok else {
            if out.len() >= 256 * 1024 {
                is_partial = true;
                break;
            }
            return Err(if last_chunk_err.is_empty() {
                "Failed downloading audio stream.".to_string()
            } else {
                last_chunk_err
            });
        };

        if chunk.is_empty() {
            break;
        }
        offset += chunk.len() as u64;
        out.extend_from_slice(&chunk);

        if known_total.is_none() && (chunk.len() as u64) < CHUNK_SIZE {
            break;
        }
    }

    // Strict completeness check: NEVER silently return a truncated file as `is_partial = false`!
    if let Some(expected) = known_total {
        if (out.len() as u64) + 16_384 < expected {
            is_partial = true;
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
            ("1987", "Calogero", 218_000u64),
            ("Midnight City", "M83", 244_000u64),
            ("Nouvelles", "PLK", 180_000u64),
        ] {
            let track = ApiTrack {
                id: "test".into(),
                title: title.into(),
                artists: vec![artist.into()],
                album: None,
                duration_ms: dur,
                cover_url: None,
            };
            let (vid, resolved, bytes, _) =
                resolve_track_audio_with_fallback(&track, None, "high")
                    .expect("should resolve & download audio with fallback");
            let mut source = crate::audio::SymphoniaSource::from_bytes(bytes.clone())
                .expect("SymphoniaSource should decode stream");
            use rodio::Source;
            let sr = source.sample_rate() as f64;
            let ch = source.channels() as f64;
            let total_samples = source.by_ref().count();
            let decoded_secs = total_samples as f64 / (sr * ch);
            println!(
                "[{title} - {artist}] vid={vid} client={} partial={} sr={sr}Hz ch={ch} bytes={} decoded={:.2}s",
                resolved.client_used,
                resolved.is_partial_preview,
                bytes.len(),
                decoded_secs
            );
            assert!(!resolved.is_partial_preview, "{title} returned partial preview!");
            assert!(sr >= 44_100.0, "{title} decoded at low sample rate {sr}Hz!");
            assert!(decoded_secs > 120.0, "{title} decoded only {decoded_secs:.2}s");
        }
    }

    #[test]
    fn test_live_rich_discovery() {
        let bundle = search_rich_entities("Tame Impala");
        println!(
            "Search bundle: {} artists, {} albums, {} playlists",
            bundle.artists.len(),
            bundle.albums.len(),
            bundle.playlists.len()
        );
        assert!(!bundle.artists.is_empty(), "expected artists");
        assert!(!bundle.albums.is_empty(), "expected albums");
        assert!(!bundle.playlists.is_empty(), "expected playlists");

        let art_id = bundle.artists[0].browse_id.clone();
        let artist = fetch_artist_detail(&art_id).expect("artist detail");
        println!(
            "Artist: {} | subs={:?} | monthly={:?} | top_songs={} | albums={} | singles={} | playlists={} | related={}",
            artist.name,
            artist.subscribers,
            artist.monthly_listeners,
            artist.top_songs.len(),
            artist.albums.len(),
            artist.singles.len(),
            artist.playlists.len(),
            artist.related_artists.len()
        );
        assert!(!artist.top_songs.is_empty(), "expected artist top songs");
        assert!(!artist.albums.is_empty(), "expected artist albums");

        let alb_id = bundle.albums[0].browse_id.clone();
        let album = fetch_collection_detail(&alb_id).expect("album detail");
        println!(
            "Album: {} | artist={:?} ({:?}) | sub={} | tracks={}",
            album.title,
            album.artist_name,
            album.artist_browse_id,
            album.subtitle,
            album.tracks.len()
        );
        assert!(!album.tracks.is_empty(), "expected album tracks");

        let pl_id = bundle.playlists[0].browse_id.clone();
        let playlist = fetch_collection_detail(&pl_id).expect("playlist detail");
        println!(
            "Playlist: {} | sub={} | tracks={}",
            playlist.title,
            playlist.subtitle,
            playlist.tracks.len()
        );
        assert!(!playlist.tracks.is_empty(), "expected playlist tracks");
    }
}
