use anyhow::Result;
use serde::Deserialize;
use tracing::info;

const RELEASES_URL: &str = "https://api.github.com/repos/Edgard007/isla/releases/latest";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
}

impl Release {
    /// Return the download URL of the first `.exe` asset, if any.
    pub fn installer_url(&self) -> Option<&str> {
        self.assets
            .iter()
            .find(|a| a.name.ends_with(".exe"))
            .map(|a| a.browser_download_url.as_str())
    }
}

/// Check GitHub releases for a newer version.
/// Returns `Ok(Some(release))` if a newer version is available, `Ok(None)` otherwise.
pub fn check_for_update() -> Result<Option<Release>> {
    let release: Release = ureq::get(RELEASES_URL)
        .set("User-Agent", "isla-updater/1.0")
        .call()
        .map_err(|e| anyhow::anyhow!("Update check HTTP error: {e}"))?
        .into_json()?;

    info!("Latest release: {}", release.tag_name);

    let latest = release.tag_name.trim_start_matches('v');
    if is_newer(latest, CURRENT_VERSION) {
        Ok(Some(release))
    } else {
        Ok(None)
    }
}

/// Download `url` to a temp file and launch it with ShellExecuteW.
/// Returns immediately after launching the installer.
pub fn download_and_launch(url: &str) -> Result<()> {
    use std::{fs, io::Write};

    info!("Downloading update from {url}");

    let resp = ureq::get(url)
        .set("User-Agent", "isla-updater/1.0")
        .call()
        .map_err(|e| anyhow::anyhow!("Download error: {e}"))?;

    let mut body: Vec<u8> = Vec::new();
    resp.into_reader()
        .read_to_end(&mut body)
        .map_err(|e| anyhow::anyhow!("Read error: {e}"))?;

    let tmp = std::env::temp_dir().join("isla-setup.exe");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(&body)?;
    drop(f);

    info!("Launching installer: {}", tmp.display());
    launch_path(&tmp.to_string_lossy())
}

fn launch_path(path: &str) -> Result<()> {
    use windows::{
        core::HSTRING,
        Win32::{
            Foundation::HWND,
            UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        },
    };
    // SAFETY: ShellExecuteW parameters are valid HSTRING / null handles.
    unsafe {
        ShellExecuteW(
            HWND(0),
            windows::core::w!("open"),
            &HSTRING::from(path),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
    Ok(())
}

/// Returns true if `candidate` is strictly newer than `current` (simple dot-split compare).
fn is_newer(candidate: &str, current: &str) -> bool {
    let parse = |s: &str| {
        let parts: Vec<u64> = s.split('.').map(|p| p.parse().unwrap_or(0)).collect();
        parts
    };
    let c = parse(candidate);
    let cur = parse(current);
    // Lexicographic compare on version tuples
    for (a, b) in c.iter().zip(cur.iter()) {
        if a > b {
            return true;
        }
        if a < b {
            return false;
        }
    }
    c.len() > cur.len()
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn newer_version_detected() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
    }

    #[test]
    fn patch_bump_detected() {
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.1"));
    }
}
