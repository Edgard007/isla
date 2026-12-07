pub mod types;
pub use types::*;

use anyhow::{Context, Result};
use std::path::PathBuf;
use tracing::{info, warn};

pub fn config_path() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(appdata).join("Isla").join("config.toml")
}

pub fn load() -> IslandConfig {
    match try_load() {
        Ok(cfg) => cfg,
        Err(e) => {
            warn!("Failed to load config: {e:#}; using defaults");
            IslandConfig::default()
        }
    }
}

fn try_load() -> Result<IslandConfig> {
    let path = config_path();
    if !path.exists() {
        let cfg = IslandConfig::default();
        save(&cfg)?;
        return Ok(cfg);
    }
    let raw = std::fs::read_to_string(&path)
        .with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&raw).with_context(|| "parsing config.toml")
}

pub fn save(cfg: &IslandConfig) -> Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let s = toml::to_string_pretty(cfg)?;
    std::fs::write(&path, s)?;
    info!("Config saved to {}", path.display());
    Ok(())
}
