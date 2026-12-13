use serde::Deserialize;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO: &str = "loommusic/desktop";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    #[allow(dead_code)]
    pub tag_name: String,
    pub release_notes: String,
    pub asset_name: String,
    pub download_url: String,
    #[allow(dead_code)]
    pub html_url: String,
    #[allow(dead_code)]
    pub asset_size: u64,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

pub fn parse_semver(raw: &str) -> (u64, u64, u64) {
    let cleaned = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("");
    let mut parts = cleaned.split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

pub fn check_for_update() -> Result<Option<UpdateInfo>, String> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(12)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut res = agent
        .get(&url)
        .header("User-Agent", &format!("LoomDesktop/{CURRENT_VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Network error: {e}"))?;

    let status = res.status().as_u16();
    if status == 404 {
        // No published release yet
        return Ok(None);
    }
    let body = res
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Failed to read response: {e}"))?;
    if !(200..300).contains(&status) {
        return Err(format!("GitHub API error (HTTP {status})"));
    }

    let release: GhRelease =
        serde_json::from_str(&body).map_err(|e| format!("Invalid release JSON: {e}"))?;
    if release.draft || !is_newer_version(&release.tag_name, CURRENT_VERSION) {
        return Ok(None);
    }

    // Pick the best release asset for the current OS (Windows Setup .exe, macOS .dmg, Linux .tar.gz / .AppImage)
    #[cfg(target_os = "windows")]
    let asset = release
        .assets
        .iter()
        .find(|a| {
            let low = a.name.to_lowercase();
            low.ends_with(".exe") && low.contains("setup")
        })
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.to_lowercase().ends_with(".exe"))
        });

    #[cfg(target_os = "macos")]
    let asset = release
        .assets
        .iter()
        .find(|a| a.name.to_lowercase().ends_with(".dmg"))
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.to_lowercase().contains("macos"))
        });

    #[cfg(all(unix, not(target_os = "macos")))]
    let asset = release
        .assets
        .iter()
        .find(|a| a.name.to_lowercase().ends_with(".appimage"))
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| {
                    let low = a.name.to_lowercase();
                    low.contains("linux") && low.ends_with(".tar.gz")
                })
        });

    let Some(asset) = asset else {
        return Ok(None);
    };

    let version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    let notes = release
        .body
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .take(3)
        .collect::<Vec<_>>()
        .join(" • ");

    Ok(Some(UpdateInfo {
        version,
        tag_name: release.tag_name,
        release_notes: notes,
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        html_url: release.html_url,
        asset_size: asset.size,
    }))
}

pub fn download_and_launch_installer(info: &UpdateInfo) -> Result<PathBuf, String> {
    let update_dir = std::env::temp_dir().join("LoomUpdate");
    fs::create_dir_all(&update_dir).map_err(|e| format!("Failed to create temp folder: {e}"))?;
    let safe_name = info
        .asset_name
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    let target_path = update_dir.join(safe_name);

    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(180)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut res = agent
        .get(&info.download_url)
        .header("User-Agent", &format!("LoomDesktop/{CURRENT_VERSION}"))
        .header("Accept", "application/octet-stream")
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("Download failed (HTTP {status})"));
    }

    let bytes = res
        .body_mut()
        .with_config()
        .limit(250 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("Failed to read installer bytes: {e}"))?;

    let mut file =
        fs::File::create(&target_path).map_err(|e| format!("Could not save installer: {e}"))?;
    file.write_all(&bytes)
        .map_err(|e| format!("Could not write installer: {e}"))?;
    drop(file);

    // Launch platform installer / package
    #[cfg(target_os = "windows")]
    {
        let is_setup = info.asset_name.to_lowercase().contains("setup");
        let mut cmd = Command::new(&target_path);
        if is_setup {
            cmd.args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"]);
        }
        cmd.spawn()
            .map_err(|e| format!("Failed to launch installer: {e}"))?;
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&target_path)
            .spawn()
            .map_err(|e| format!("Failed to open macOS update: {e}"))?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let low = info.asset_name.to_lowercase();
        if low.ends_with(".appimage") {
            let _ = Command::new("chmod").args(["+x"]).arg(&target_path).status();
            Command::new(&target_path)
                .spawn()
                .map_err(|e| format!("Failed to launch AppImage: {e}"))?;
        } else {
            let _ = Command::new("xdg-open").arg(&update_dir).spawn();
        }
    }

    Ok(target_path)
}
