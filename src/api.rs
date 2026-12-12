use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

pub const DEFAULT_API_URL: &str = "https://api.nordicproject.tech/api/v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    #[serde(rename = "displayName")]
    pub display_name: Option<String>,
    #[serde(rename = "avatarUrl")]
    pub avatar_url: Option<String>,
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

fn session_file_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)?;
    Some(home.join(".loom-desktop").join("session.json"))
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

fn open_system_browser(url: &str) -> Result<(), String> {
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
