mod window;
pub use window::*;

use crate::config::{GlassLevel, IslandConfig, ModulesConfig};

/// In-memory settings state mirroring the config, used by the settings UI.
#[derive(Clone)]
pub struct SettingsState {
    pub cfg: IslandConfig,
    /// True when the settings window is open.
    pub open: bool,
}

impl SettingsState {
    pub fn new(cfg: IslandConfig) -> Self {
        Self { cfg, open: false }
    }
}
