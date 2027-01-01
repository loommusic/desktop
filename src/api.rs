use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

pub const DEFAULT_API_URL: &str = "https://api.nordicproject.tech/api/v1";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UserPreferences {
    #[serde(default)]
    pub language: Option<String>,
    #[serde(rename = "audioQuality", default)]
    pub audio_quality: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    #[serde(rename = "displayName")]
    pub display_name: Option<String>,
    #[serde(rename = "avatarUrl")]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(rename = "isPublic", default)]
    pub is_public: bool,
    #[serde(default)]
    pub preferences: Option<UserPreferences>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredSession {
    pub api_url: String,
    pub token: String,
}

#[derive(Debug, Deserialize)]
struct AuthResponse {
    token: String,
    user: UserProfile,
}

#[derive(Debug, Deserialize)]
struct MeResponse {
    user: UserProfile,
}

#[derive(Debug, Deserialize)]
struct ApiErrorBody {
    error: serde_json::Value,
}

/// Where Loom keeps its files on this computer.
pub fn data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)?;
    Some(home.join(".loom-desktop"))
}

fn session_file_path() -> Option<PathBuf> {
    Some(data_dir()?.join("session.json"))
}

pub fn load_session() -> Option<StoredSession> {
    let path = session_file_path()?;
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_session(session: &StoredSession) {
    if let Some(path) = session_file_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(session) {
            let _ = fs::write(path, json);
        }
    }
}

pub fn clear_session() {
    crate::mixes::forget_home();
    crate::audio_cache::clear();
    if let Some(path) = session_file_path() {
        let _ = fs::remove_file(path);
    }
}

fn extract_error(resp_text: &str, fallback: &str) -> String {
    if let Ok(parsed) = serde_json::from_str::<ApiErrorBody>(resp_text) {
        if let Some(s) = parsed.error.as_str() {
            return s.to_string();
        }
        if let Some(obj) = parsed.error.as_object() {
            if let Some(field_errors) = obj.get("fieldErrors").and_then(|v| v.as_object()) {
                for (field, msgs) in field_errors {
                    if let Some(first) = msgs.as_array().and_then(|a| a.first()).and_then(|v| v.as_str()) {
                        return format!("{field}: {first}");
                    }
                }
            }
        }
    }
    fallback.to_string()
}

fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(12)))
        .build();
    config.into()
}

pub fn login_with_password(identifier: &str, password: &str) -> Result<(String, UserProfile), String> {
    let url = format!("{DEFAULT_API_URL}/auth/login");
    let body = serde_json::json!({
        "identifier": identifier.trim(),
        "password": password,
    });

    let mut res = agent()
        .post(&url)
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;

    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();

    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Invalid email, username, or password."));
    }

    let parsed: AuthResponse =
        serde_json::from_str(&text).map_err(|_| "Unexpected server response.".to_string())?;
    save_session(&StoredSession {
        api_url: DEFAULT_API_URL.to_string(),
        token: parsed.token.clone(),
    });
    Ok((parsed.token, parsed.user))
}

pub fn register_with_password(
    email: &str,
    username: &str,
    password: &str,
) -> Result<(String, UserProfile), String> {
    let url = format!("{DEFAULT_API_URL}/auth/register");
    let body = serde_json::json!({
        "email": email.trim(),
        "username": username.trim(),
        "password": password,
    });

    let mut res = agent()
        .post(&url)
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;

    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();

    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Unable to create account."));
    }

    let parsed: AuthResponse =
        serde_json::from_str(&text).map_err(|_| "Unexpected server response.".to_string())?;
    save_session(&StoredSession {
        api_url: DEFAULT_API_URL.to_string(),
        token: parsed.token.clone(),
    });
    Ok((parsed.token, parsed.user))
}

/// Is the stored session still good? Only the server can refuse it: a dead connection proves nothing.
pub enum SessionCheck {
    Valid(UserProfile),
    Refused,
    Offline,
}

pub fn check_session(token: &str) -> SessionCheck {
    let call = agent()
        .get(&format!("{DEFAULT_API_URL}/me"))
        .header("Authorization", &format!("Bearer {token}"))
        .call();
    let Ok(mut res) = call else { return SessionCheck::Offline };
    match res.status().as_u16() {
        401 | 403 => SessionCheck::Refused,
        200..300 => {
            let text = res.body_mut().read_to_string().unwrap_or_default();
            serde_json::from_str::<MeResponse>(&text).map_or(SessionCheck::Offline, |m| SessionCheck::Valid(m.user))
        }
        _ => SessionCheck::Offline,
    }
}

pub fn fetch_me(token: &str) -> Result<UserProfile, String> {
    let url = format!("{DEFAULT_API_URL}/me");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;

    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();

    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Session expired."));
    }

    let parsed: MeResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid profile response.".to_string())?;
    Ok(parsed.user)
}

pub fn logout_remote(token: &str) {
    let url = format!("{DEFAULT_API_URL}/auth/logout");
    let _ = agent()
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_empty();
    clear_session();
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiTrack {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artists: Vec<String>,
    pub album: Option<String>,
    #[serde(rename = "durationMs", default)]
    pub duration_ms: u64,
    #[serde(rename = "coverUrl")]
    pub cover_url: Option<String>,
}

impl ApiTrack {
    pub fn artist_line(&self) -> String {
        if self.artists.is_empty() {
            "Unknown artist".to_string()
        } else {
            self.artists.join(", ")
        }
    }

    pub fn formatted_duration(&self) -> String {
        format_ms(self.duration_ms)
    }
}

pub fn format_ms(ms: u64) -> String {
    let total_sec = ms / 1000;
    let min = total_sec / 60;
    let sec = total_sec % 60;
    format!("{min:02}:{sec:02}")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiPlaylist {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    #[serde(rename = "coverUrl")]
    pub cover_url: Option<String>,
    #[serde(rename = "isPublic", default)]
    pub is_public: bool,
    #[serde(rename = "shareSlug", default)]
    pub share_slug: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiLike {
    #[serde(rename = "targetId")]
    pub target_id: String,
    #[serde(default)]
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiLyricSyllable {
    pub text: String,
    #[serde(rename = "startMs")]
    pub start_ms: u64,
    #[serde(rename = "endMs")]
    pub end_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiLyricWord {
    pub text: String,
    #[serde(rename = "startMs")]
    pub start_ms: u64,
    #[serde(rename = "endMs")]
    pub end_ms: u64,
    #[serde(default)]
    pub syllables: Vec<ApiLyricSyllable>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiLyricLine {
    pub text: String,
    #[serde(rename = "startMs")]
    pub start_ms: u64,
    #[serde(rename = "endMs")]
    pub end_ms: Option<u64>,
    #[serde(rename = "isInstrumental", default)]
    pub is_instrumental: bool,
    #[serde(default)]
    pub words: Vec<ApiLyricWord>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiLyrics {
    #[allow(dead_code)]
    #[serde(rename = "syncType", default)]
    pub sync_type: String,
    #[serde(rename = "offsetMs", default)]
    pub offset_ms: i64,
    #[serde(rename = "plainText")]
    pub plain_text: Option<String>,
    #[serde(rename = "syncedLines", default)]
    pub synced_lines: Vec<ApiLyricLine>,
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    tracks: Vec<ApiTrack>,
}

#[derive(Debug, Deserialize)]
struct PlaylistsResponse {
    #[serde(default)]
    playlists: Vec<ApiPlaylist>,
}

#[derive(Debug, Deserialize)]
struct PlaylistCreateResponse {
    playlist: ApiPlaylist,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiPlaylistItem {
    #[serde(alias = "itemId")]
    pub id: String,
    pub track: ApiTrack,
}

#[derive(Debug, Deserialize)]
struct PlaylistDetailResponse {
    playlist: ApiPlaylist,
    #[serde(default)]
    items: Vec<ApiPlaylistItem>,
}

#[derive(Debug, Deserialize)]
struct LikesResponse {
    #[serde(default)]
    likes: Vec<ApiLike>,
}

#[derive(Debug, Deserialize)]
struct HistoryItemWrapper {
    track: ApiTrack,
}

#[derive(Debug, Deserialize)]
struct HistoryResponse {
    #[serde(default)]
    history: Vec<HistoryItemWrapper>,
}

#[derive(Debug, Deserialize)]
struct LyricsResponse {
    lyrics: ApiLyrics,
}

fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn search_tracks(token: &str, query: &str) -> Result<Vec<ApiTrack>, String> {
    let q = url_encode_query(query.trim());
    let url = format!("{DEFAULT_API_URL}/search?q={q}&limit=20");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Search failed."));
    }
    let parsed: SearchResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid search response.".to_string())?;
    Ok(parsed.tracks)
}

pub fn fetch_playlists(token: &str) -> Result<Vec<ApiPlaylist>, String> {
    let url = format!("{DEFAULT_API_URL}/playlists");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to load playlists."));
    }
    let parsed: PlaylistsResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid playlists response.".to_string())?;
    Ok(parsed.playlists)
}

pub fn create_playlist(token: &str, name: &str) -> Result<ApiPlaylist, String> {
    let url = format!("{DEFAULT_API_URL}/playlists");
    let body = serde_json::json!({ "name": name.trim(), "isPublic": true });
    let mut res = agent()
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to create playlist."));
    }
    let parsed: PlaylistCreateResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid playlist response.".to_string())?;
    Ok(parsed.playlist)
}

pub fn fetch_playlist_detail(
    token: &str,
    playlist_id: &str,
) -> Result<(ApiPlaylist, Vec<ApiPlaylistItem>), String> {
    let url = format!("{DEFAULT_API_URL}/playlists/{playlist_id}");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to load playlist."));
    }
    let parsed: PlaylistDetailResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid playlist detail.".to_string())?;
    Ok((parsed.playlist, parsed.items))
}

pub fn add_track_to_playlist(
    token: &str,
    playlist_id: &str,
    track_id: &str,
) -> Result<(), String> {
    let url = format!("{DEFAULT_API_URL}/playlists/{playlist_id}/tracks");
    let body = serde_json::json!({ "trackIds": [track_id] });
    let mut res = agent()
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to add track."));
    }
    Ok(())
}

pub fn remove_track_from_playlist(
    token: &str,
    playlist_id: &str,
    item_id: &str,
) -> Result<(), String> {
    let url = format!("{DEFAULT_API_URL}/playlists/{playlist_id}/tracks/{item_id}");
    let mut res = agent()
        .delete(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to remove track."));
    }
    Ok(())
}

/// Moves one item of a playlist.
pub fn move_in_playlist(token: &str, playlist_id: &str, from: usize, to: usize) -> Result<(), String> {
    let url = format!("{DEFAULT_API_URL}/playlists/{playlist_id}/reorder");
    patch_order(token, &url, serde_json::json!({ "fromIndex": from, "toIndex": to })).map(|_| ())
}

/// Saves the whole order at once. False when the server does not know how to do it yet.
pub fn order_playlist(token: &str, playlist_id: &str, item_ids: &[String]) -> Result<bool, String> {
    let url = format!("{DEFAULT_API_URL}/playlists/{playlist_id}/order");
    patch_order(token, &url, serde_json::json!({ "itemIds": item_ids }))
}

/// False when there is nothing at this address.
fn patch_order(token: &str, url: &str, body: serde_json::Value) -> Result<bool, String> {
    let mut res = agent()
        .patch(url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    match status {
        200..300 => Ok(true),
        404 if text.contains("Route ") => Ok(false),
        _ => Err(extract_error(&text, "The new order could not be saved.")),
    }
}

pub fn delete_playlist(token: &str, playlist_id: &str) -> Result<(), String> {
    let url = format!("{DEFAULT_API_URL}/playlists/{playlist_id}");
    let mut res = agent()
        .delete(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to delete playlist."));
    }
    Ok(())
}

pub fn toggle_playlist_public(
    token: &str,
    playlist_id: &str,
    is_public: bool,
) -> Result<ApiPlaylist, String> {
    let url = format!("{DEFAULT_API_URL}/playlists/{playlist_id}");
    let body = serde_json::json!({ "isPublic": is_public });
    let mut res = agent()
        .patch(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to update playlist."));
    }
    let parsed: PlaylistCreateResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid playlist response.".to_string())?;
    Ok(parsed.playlist)
}

pub fn fetch_likes(token: &str) -> Result<Vec<ApiLike>, String> {
    let url = format!("{DEFAULT_API_URL}/me/likes?type=track");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to load likes."));
    }
    let parsed: LikesResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid likes response.".to_string())?;
    Ok(parsed.likes)
}

pub fn like_track(token: &str, track: &ApiTrack) -> Result<(), String> {
    let url = format!("{DEFAULT_API_URL}/me/likes");
    let body = serde_json::json!({
        "type": "track",
        "targetId": track.id,
        "metadata": {
            "title": track.title,
            "artists": track.artists,
            "album": track.album,
            "durationMs": track.duration_ms,
            "coverUrl": track.cover_url,
        }
    });
    let mut res = agent()
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to like track."));
    }
    Ok(())
}

pub fn unlike_track(token: &str, track_id: &str) -> Result<(), String> {
    let url = format!("{DEFAULT_API_URL}/me/likes/track/{track_id}");
    let mut res = agent()
        .delete(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to unlike track."));
    }
    Ok(())
}

pub fn fetch_history(token: &str) -> Result<Vec<ApiTrack>, String> {
    let url = format!("{DEFAULT_API_URL}/me/history?limit=100");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to load history."));
    }
    let parsed: HistoryResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid history response.".to_string())?;
    Ok(parsed.history.into_iter().map(|h| h.track).collect())
}

pub fn fetch_lyrics(token: &str, track_id: &str) -> Result<ApiLyrics, String> {
    let url = format!("{DEFAULT_API_URL}/lyrics/{track_id}");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Lyrics unavailable."));
    }
    let parsed: LyricsResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid lyrics response.".to_string())?;
    Ok(parsed.lyrics)
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ApiWrappedTopTrack {
    #[serde(rename = "trackId")]
    pub track_id: String,
    pub title: String,
    #[serde(rename = "coverUrl")]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub plays: u64,
    #[serde(default)]
    pub ms: u64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ApiWrappedTopArtist {
    pub name: String,
    #[serde(default)]
    pub plays: u64,
    #[serde(default)]
    pub ms: u64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ApiWrappedTopGenre {
    pub genre: String,
    #[serde(default)]
    pub plays: u64,
    #[serde(default)]
    pub ms: u64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ApiWrapped {
    #[serde(default)]
    pub period: String,
    #[serde(rename = "totalPlays", default)]
    pub total_plays: u64,
    #[serde(rename = "totalMinutes", default)]
    pub total_minutes: u64,
    #[serde(rename = "totalHours", default)]
    pub total_hours: f64,
    #[serde(rename = "skipRate", default)]
    pub skip_rate: f64,
    #[serde(rename = "activeDaysCount", default)]
    pub active_days_count: u64,
    #[serde(rename = "peakListeningHour")]
    pub peak_listening_hour: Option<u32>,
    #[serde(rename = "topTracks", default)]
    pub top_tracks: Vec<ApiWrappedTopTrack>,
    #[serde(rename = "topArtists", default)]
    pub top_artists: Vec<ApiWrappedTopArtist>,
    #[serde(rename = "topGenres", default)]
    pub top_genres: Vec<ApiWrappedTopGenre>,
}

#[derive(Debug, Deserialize)]
struct WrappedResponse {
    wrapped: ApiWrapped,
}

fn deserialize_failed_tracks<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    match val {
        serde_json::Value::Number(n) => Ok(n.as_u64().unwrap_or(0) as u32),
        serde_json::Value::Array(arr) => Ok(arr.len() as u32),
        _ => Ok(0),
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ApiImportJob {
    pub id: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub status: String,
    #[serde(rename = "totalTracks", default)]
    pub total_tracks: u32,
    #[serde(rename = "matchedTracks", default)]
    pub matched_tracks: u32,
    #[serde(
        rename = "failedTracks",
        default,
        deserialize_with = "deserialize_failed_tracks"
    )]
    pub failed_tracks: u32,
    pub error: Option<String>,
    #[serde(rename = "targetPlaylistId")]
    pub target_playlist_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ImportJobResponse {
    job: ApiImportJob,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiOAuthAccount {
    pub provider: String,
    pub email: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OAuthAccountsResponse {
    #[serde(default)]
    accounts: Vec<ApiOAuthAccount>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ApiConnectDevice {
    #[serde(rename = "deviceId")]
    pub device_id: String,
    #[serde(rename = "deviceName")]
    pub device_name: String,
    #[serde(rename = "deviceType")]
    pub device_type: String,
    #[serde(rename = "isActive", default)]
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
struct ConnectDevicesResponse {
    #[serde(default)]
    devices: Vec<ApiConnectDevice>,
}

pub fn fetch_recommendations(token: &str) -> Result<Vec<ApiTrack>, String> {
    let url = format!("{DEFAULT_API_URL}/me/recommendations");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to load recommendations."));
    }
    let parsed: SearchResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid recommendations response.".to_string())?;
    Ok(parsed.tracks)
}

pub fn fetch_wrapped(token: &str, period: &str) -> Result<ApiWrapped, String> {
    let url = format!("{DEFAULT_API_URL}/me/wrapped?period={period}");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to load Wrapped."));
    }
    let parsed: WrappedResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid Wrapped response.".to_string())?;
    Ok(parsed.wrapped)
}

fn encode_query_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Check if the Loom backend has a manually uploaded MP3/M4A override for this track.
/// Returns `Some(audio_bytes)` on HTTP 200, or `None` on 404 / network failure.
pub fn fetch_audio_override(token: &str, track: &ApiTrack) -> Option<Vec<u8>> {
    let tid = encode_query_component(&track.id);
    let title = encode_query_component(&track.title);
    let artist = encode_query_component(track.artists.first().map(String::as_str).unwrap_or(""));
    let url = format!("{DEFAULT_API_URL}/tracks/override?trackId={tid}&title={title}&artist={artist}");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .ok()?;
    if !(200..300).contains(&res.status().as_u16()) {
        return None;
    }
    let bytes = res
        .body_mut()
        .with_config()
        .limit(55 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    if bytes.len() < 4096 {
        return None;
    }
    Some(bytes)
}

/// Report a track as playing the wrong audio to the Loom backend (triggers Discord webhook + upload link).
pub fn report_wrong_audio(token: &str, track: &ApiTrack) -> Result<(), String> {
    let tid = encode_query_component(&track.id);
    let url = format!("{DEFAULT_API_URL}/tracks/{tid}/report");
    let payload = serde_json::json!({
        "title": track.title,
        "artists": track.artists,
        "album": track.album,
        "durationMs": track.duration_ms,
        "coverUrl": track.cover_url,
        "reason": "Wrong audio playing",
    });
    let mut res = agent()
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&payload)
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to report track."));
    }
    Ok(())
}

pub fn record_history(token: &str, track: &ApiTrack, played_ms: u64) {
    let url = format!("{DEFAULT_API_URL}/me/history");
    let body = serde_json::json!({
        "trackId": track.id,
        "playedMs": played_ms,
        "trackDurationMs": track.duration_ms,
        "skipped": false,
        "artists": track.artists,
        "deviceType": "desktop",
    });
    let _ = agent()
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body);
}

pub fn update_me(
    token: &str,
    display_name: &str,
    username: &str,
    bio: &str,
    is_public: bool,
    audio_quality: &str,
) -> Result<UserProfile, String> {
    let url = format!("{DEFAULT_API_URL}/me");
    let mut payload = serde_json::Map::new();
    if !display_name.trim().is_empty() {
        payload.insert("displayName".into(), serde_json::json!(display_name.trim()));
    }
    if !username.trim().is_empty() {
        payload.insert("username".into(), serde_json::json!(username.trim()));
    }
    payload.insert("bio".into(), serde_json::json!(bio.trim()));
    payload.insert("isPublic".into(), serde_json::json!(is_public));
    payload.insert(
        "preferences".into(),
        serde_json::json!({ "audioQuality": audio_quality }),
    );

    let mut res = agent()
        .patch(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&serde_json::Value::Object(payload))
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to update profile."));
    }
    let parsed: MeResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid profile response.".to_string())?;
    Ok(parsed.user)
}

#[derive(Debug, Deserialize)]
struct AvatarUploadResponse {
    #[serde(rename = "avatarUrl")]
    avatar_url: String,
}

/// Upload a new profile picture to `POST /api/v1/me/avatar` as multipart/form-data.
/// Automatically resizes & compresses the chosen image to a crisp 256×256 JPEG (<50KB).
pub fn upload_avatar(token: &str, raw_image_bytes: &[u8]) -> Result<String, String> {
    let decoded = image::load_from_memory(raw_image_bytes)
        .map_err(|_| "Unsupported image format (use JPG, PNG, or WebP).".to_string())?;
    let square = decoded.resize_to_fill(256, 256, image::imageops::FilterType::Lanczos3);
    let mut jpeg_bytes = Vec::new();
    square
        .write_to(
            &mut std::io::Cursor::new(&mut jpeg_bytes),
            image::ImageFormat::Jpeg,
        )
        .map_err(|_| "Failed to encode avatar image.".to_string())?;

    let boundary = "----LoomAvatarBoundary9f8e7d6c";
    let mut body: Vec<u8> = Vec::with_capacity(jpeg_bytes.len() + 256);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"avatar.jpg\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: image/jpeg\r\n\r\n");
    body.extend_from_slice(&jpeg_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let url = format!("{DEFAULT_API_URL}/me/avatar");
    let mut res = agent()
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .header(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send(&body)
        .map_err(|e| format!("Network error: {e}"))?;

    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to upload avatar."));
    }
    let parsed: AvatarUploadResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid avatar response.".to_string())?;
    Ok(parsed.avatar_url)
}

pub fn import_playlist(
    token: &str,
    source_url: &str,
    custom_name: Option<&str>,
) -> Result<ApiImportJob, String> {
    let url = format!("{DEFAULT_API_URL}/import/playlist");
    let mut body = serde_json::json!({ "url": source_url.trim() });
    if let Some(name) = custom_name.map(str::trim).filter(|s| !s.is_empty()) {
        body["name"] = serde_json::json!(name);
    }
    let mut res = agent()
        .post(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body)
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Import failed."));
    }
    let parsed: ImportJobResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid import response.".to_string())?;
    Ok(parsed.job)
}

pub fn fetch_import_job(token: &str, job_id: &str) -> Result<ApiImportJob, String> {
    let url = format!("{DEFAULT_API_URL}/import/jobs/{job_id}");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to check import job."));
    }
    let parsed: ImportJobResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid job response.".to_string())?;
    Ok(parsed.job)
}

pub fn fetch_oauth_accounts(token: &str) -> Result<Vec<ApiOAuthAccount>, String> {
    let url = format!("{DEFAULT_API_URL}/auth/accounts");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to load accounts."));
    }
    let parsed: OAuthAccountsResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid accounts response.".to_string())?;
    Ok(parsed.accounts)
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiResolvedStream {
    pub url: String,
    #[serde(default)]
    pub headers: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Deserialize)]
struct ResolveStreamResponse {
    stream: ApiResolvedStream,
}

pub fn resolve_track_stream(
    token: &str,
    track_id: &str,
    quality: &str,
) -> Result<ApiResolvedStream, String> {
    let url = format!("{DEFAULT_API_URL}/tracks/{track_id}/resolve?quality={quality}");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "No server stream available."));
    }
    let parsed: ResolveStreamResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid stream response.".to_string())?;
    Ok(parsed.stream)
}

pub fn fetch_connect_devices(token: &str) -> Result<Vec<ApiConnectDevice>, String> {
    let url = format!("{DEFAULT_API_URL}/connect/devices");
    let mut res = agent()
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(extract_error(&text, "Failed to load devices."));
    }
    let parsed: ConnectDevicesResponse =
        serde_json::from_str(&text).map_err(|_| "Invalid devices response.".to_string())?;
    Ok(parsed.devices)
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

fn detect_image_format(bytes: &[u8]) -> gpui::ImageFormat {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        gpui::ImageFormat::Png
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        gpui::ImageFormat::Webp
    } else if bytes.starts_with(b"GIF8") {
        gpui::ImageFormat::Gif
    } else {
        gpui::ImageFormat::Jpeg
    }
}

/// FNV-1a: the same file name from one launch to the next.
pub fn stable_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

fn cover_file(url: &str) -> Option<PathBuf> {
    let dir = data_dir()?.join("covers");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join(format!("{:016x}.img", stable_hash(url))))
}

/// Keeps the saved covers under 200 MB, oldest out first.
pub fn trim_covers() {
    let Some(dir) = data_dir().map(|d| d.join("covers")) else { return };
    let mut files: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok().map(|m| (m.modified().ok(), m.len(), e.path())))
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    for (_, len, path) in files {
        if total <= 200 * 1024 * 1024 {
            break;
        }
        total -= len;
        let _ = fs::remove_file(path);
    }
}

pub fn fetch_remote_image(url: &str) -> Result<(gpui::ImageFormat, Vec<u8>), String> {
    if let Some(rest) = url.strip_prefix("data:") {
        let (_, b64) = rest
            .split_once(";base64,")
            .ok_or_else(|| "Unsupported data URL".to_string())?;
        let bytes = decode_base64(b64).ok_or_else(|| "Invalid base64 image".to_string())?;
        if bytes.len() < 12 {
            return Err("Empty data URL image".to_string());
        }
        return Ok((detect_image_format(&bytes), bytes));
    }

    // Covers never change behind their address. Pictures from our own server do.
    let saved = (!url.starts_with(DEFAULT_API_URL)).then(|| cover_file(url)).flatten();
    if let Some(bytes) = saved.as_ref().and_then(|p| fs::read(p).ok()).filter(|b| b.len() >= 12) {
        return Ok((detect_image_format(&bytes), bytes));
    }

    let mut res = agent()
        .get(url)
        .call()
        .map_err(|e| format!("Image fetch error: {e}"))?;
    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}"));
    }
    let bytes = res
        .body_mut()
        .read_to_vec()
        .map_err(|e| format!("Image read error: {e}"))?;
    if bytes.len() < 12 {
        return Err("Empty image".to_string());
    }
    if let Some(path) = saved {
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, &bytes).is_ok() {
            let _ = fs::rename(tmp, path);
        }
    }
    Ok((detect_image_format(&bytes), bytes))
}

pub struct AmbientBackdropData {
    pub base_rgb: u32,
    pub accent_rgbs: Vec<u32>,
    pub orb_pngs: Vec<Vec<u8>>,
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let l = (max_c + min_c) * 0.5;
    let d = max_c - min_c;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max_c - min_c).max(1e-5)
    } else {
        d / (max_c + min_c).max(1e-5)
    };
    let h = if (max_c - r).abs() < 1e-5 {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if (max_c - g).abs() < 1e-5 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h.rem_euclid(1.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    if s < 1e-5 {
        let v = (l.clamp(0.0, 1.0) * 255.0).round() as u8;
        return (v, v, v);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| -> f32 {
        t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (
        (hue2rgb(h + 1.0 / 3.0).clamp(0.0, 1.0) * 255.0).round() as u8,
        (hue2rgb(h).clamp(0.0, 1.0) * 255.0).round() as u8,
        (hue2rgb(h - 1.0 / 3.0).clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn style_orb_color(
    r: f32,
    g: f32,
    b: f32,
    hue_shift_deg: f32,
    sat_mult: f32,
    target_l: f32,
) -> (u8, u8, u8) {
    let (h, s, l) = rgb_to_hsl(r, g, b);
    let nh = (h + hue_shift_deg / 360.0).rem_euclid(1.0);
    // Boost colorfulness while keeping monochrome covers classy
    let ns = if s < 0.06 {
        (s * 1.4).clamp(0.0, 0.25)
    } else {
        (s * sat_mult + 0.14).clamp(0.32, 0.94)
    };
    let nl = (l * 0.35 + target_l * 0.65).clamp(0.10, 0.62);
    hsl_to_rgb(nh, ns, nl)
}

fn make_radial_orb_png(r: u8, g: u8, b: u8, max_alpha: f32) -> Option<Vec<u8>> {
    const N: u32 = 128;
    const PAD: f32 = 6.0;
    let mut img = image::RgbaImage::new(N, N);
    let center = (N as f32 - 1.0) * 0.5;
    let radius = (center - PAD).max(1.0);
    for y in 0..N {
        for x in 0..N {
            let dx = (x as f32 - center) / radius;
            let dy = (y as f32 - center) / radius;
            let dist_sq = dx * dx + dy * dy;
            // C² zero-derivative Gaussian falloff with a 6-texel pure-transparent safety border
            // so GPU texture-atlas bilinear magnification can NEVER produce a box edge seam!
            let falloff = if dist_sq >= 1.0 {
                0.0
            } else {
                let edge = 1.0 - dist_sq;
                (edge * edge * edge) * (-dist_sq * 2.0).exp()
            };
            let a = (falloff * max_alpha * 255.0).clamp(0.0, 255.0).round() as u8;
            if a == 0 {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
            } else {
                img.put_pixel(x, y, image::Rgba([r, g, b, a]));
            }
        }
    }
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Extract 4 distinct vibrant quadrant colors + 1 deep atmospheric shadow cloud from album art
/// so the Live Lyrics background visibly breathes, flows, and shimmers even on monochrome covers.
pub fn build_ambient_backdrop(raw_bytes: &[u8]) -> Option<AmbientBackdropData> {
    let decoded = image::load_from_memory(raw_bytes).ok()?;
    let small = decoded.resize_exact(24, 24, image::imageops::FilterType::Triangle);
    let rgba = small.to_rgba8();

    let quads = [(0..12, 0..12), (12..24, 0..12), (0..12, 12..24), (12..24, 12..24)];
    // Subtle harmonious hue/luminance offsets so every orb contrasts against its neighbors in motion
    let orb_specs: [(f32, f32, f32, f32); 4] = [
        (10.0, 1.45, 0.48, 0.86),  // Luminous primary bloom
        (-22.0, 1.55, 0.36, 0.78), // Deep contrasting jewel tone
        (26.0, 1.40, 0.52, 0.74),  // Warm/bright highlight cloud
        (-12.0, 1.35, 0.30, 0.72), // Rich secondary midtone
    ];

    let mut orb_pngs = Vec::with_capacity(5);
    let mut accent_rgbs = Vec::with_capacity(4);
    let mut avg_r = 0.0f32;
    let mut avg_g = 0.0f32;
    let mut avg_b = 0.0f32;

    for (idx, (xr, yr)) in quads.into_iter().enumerate() {
        let mut sum_r = 0.0f32;
        let mut sum_g = 0.0f32;
        let mut sum_b = 0.0f32;
        let mut best_sat = -1.0f32;
        let mut best_rgb = (0.25f32, 0.20f32, 0.28f32);
        let mut count = 0.0f32;

        for y in yr {
            for x in xr.clone() {
                let p = rgba.get_pixel(x, y);
                let r = p[0] as f32 / 255.0;
                let g = p[1] as f32 / 255.0;
                let b = p[2] as f32 / 255.0;
                sum_r += r;
                sum_g += g;
                sum_b += b;
                count += 1.0;

                let max_c = r.max(g).max(b);
                let min_c = r.min(g).min(b);
                let chroma = max_c - min_c;
                let score = chroma * (0.4 + 0.6 * max_c) * (1.0 - (max_c - 0.86).max(0.0) * 2.0);
                if score > best_sat {
                    best_sat = score;
                    best_rgb = (r, g, b);
                }
            }
        }
        let mr = sum_r / count.max(1.0);
        let mg = sum_g / count.max(1.0);
        let mb = sum_b / count.max(1.0);
        avg_r += mr * 0.25;
        avg_g += mg * 0.25;
        avg_b += mb * 0.25;

        let cr = best_rgb.0 * 0.68 + mr * 0.32;
        let cg = best_rgb.1 * 0.68 + mg * 0.32;
        let cb = best_rgb.2 * 0.68 + mb * 0.32;
        let (h_shift, sat_m, target_l, alpha) = orb_specs[idx];
        let (or, og, ob) = style_orb_color(cr, cg, cb, h_shift, sat_m, target_l);
        // Brighter edge-glow accent color derived directly from this cover quadrant
        let (er, eg, eb) = style_orb_color(cr, cg, cb, h_shift * 0.4, sat_m * 1.15, 0.56);
        accent_rgbs.push(((er as u32) << 16) | ((eg as u32) << 8) | (eb as u32));
        if let Some(png) = make_radial_orb_png(or, og, ob, alpha) {
            orb_pngs.push(png);
        }
    }

    // 5th orb: Deep velvet shadow cloud drifting across the luminous blooms for unmistakable fluid depth
    let (dr, dg, db) = style_orb_color(avg_r, avg_g, avg_b, -18.0, 1.15, 0.07);
    if let Some(shadow_png) = make_radial_orb_png(dr, dg, db, 0.72) {
        orb_pngs.push(shadow_png);
    }

    // Deep atmospheric base derived from cover average
    let (br, bg, bb) = style_orb_color(avg_r, avg_g, avg_b, 0.0, 1.20, 0.13);
    let base_rgb = ((br as u32) << 16) | ((bg as u32) << 8) | (bb as u32);

    Some(AmbientBackdropData {
        base_rgb,
        accent_rgbs,
        orb_pngs,
    })
}

pub fn open_system_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let status = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = Command::new("xdg-open").arg(url).spawn();

    status.map(|_| ()).map_err(|e| format!("Failed to open browser: {e}"))
}

fn extract_query_param(request_target: &str, key: &str) -> Option<String> {
    let query = request_target.split_once('?')?.1;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v.to_string());
            }
        }
    }
    None
}

pub fn login_with_oauth(provider: &str) -> Result<(String, UserProfile), String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Could not start local OAuth listener: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Invalid local address: {e}"))?
        .port();

    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let encoded_redirect = redirect_uri
        .replace(':', "%3A")
        .replace('/', "%2F");
    let auth_url = format!("{DEFAULT_API_URL}/auth/oauth/{provider}?redirect_uri={encoded_redirect}");

    open_system_browser(&auth_url)?;

    listener
        .set_nonblocking(false)
        .map_err(|e| format!("Listener error: {e}"))?;

    // Wait up to 90s for browser callback
    let deadline = std::time::Instant::now() + Duration::from_secs(90);
    listener.set_nonblocking(true).ok();

    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if std::time::Instant::now() >= deadline {
                    return Err("Sign-in timed out in browser.".to_string());
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(e) => return Err(format!("OAuth callback error: {e}")),
        }
    };

    stream.set_nonblocking(false).ok();
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();

    let mut reader = BufReader::new(&stream);
    let mut request_line = String::new();
    reader
        .read_line(&mut request_line)
        .map_err(|e| format!("Failed reading callback: {e}"))?;

    let target = request_line.split_whitespace().nth(1).unwrap_or("");
    let token = extract_query_param(target, "token");

    let mut writer = &stream;
    if let Some(raw_token) = token {
        let html = "<!DOCTYPE html><html><head><meta charset='utf-8'><title>Loom</title><style>body{font-family:system-ui,sans-serif;background:#FAF8F5;color:#181512;display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0}.c{background:#fff;border:1px solid #EBE6DF;border-radius:16px;padding:32px 40px;text-align:center;box-shadow:0 12px 32px rgba(24,21,18,.06)}h2{margin:0 0 8px;color:#EE7D52}p{margin:0;color:#57534E}</style></head><body><div class='c'><h2>Signed in to Loom</h2><p>You can close this tab and return to the app.</p></div></body></html>";
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            html.len(),
            html
        );
        let _ = writer.write_all(response.as_bytes());
        let _ = writer.flush();

        let user = fetch_me(&raw_token)?;
        save_session(&StoredSession {
            api_url: DEFAULT_API_URL.to_string(),
            token: raw_token.clone(),
        });
        Ok((raw_token, user))
    } else {
        let html = "<!DOCTYPE html><html><body style='font-family:system-ui;padding:40px;text-align:center'><h2>Sign-in failed</h2><p>Missing session token.</p></body></html>";
        let response = format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            html.len(),
            html
        );
        let _ = writer.write_all(response.as_bytes());
        let _ = writer.flush();
        Err("Sign-in cancelled or missing token.".to_string())
    }
}
