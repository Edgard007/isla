mod window;
pub use window::*;

use crate::config::IslandConfig;

/// Sidebar sections in the settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSection {
    #[default]
    General,
    Appearance,
    Modules,
    Peripherals,
    Advanced,
    About,
}

/// In-memory settings state mirroring the config, used by the settings UI.
#[derive(Clone)]
pub struct SettingsState {
    pub cfg: IslandConfig,
    pub open: bool,
    pub section: SettingsSection,
    /// Set to true when the user clicks "Quit Isla" in General (main loop handles it).
    pub quit_requested: bool,
    /// Peripheral devices last reported by the peripheral module.
    pub peripherals: Vec<crate::modules::peripheral::PeripheralDevice>,
    /// HID scan run once at startup for the Peripherals diagnostics page.
    pub hid_diag: Vec<crate::modules::peripheral::diagnosis::HidDeviceDiag>,
}

impl SettingsState {
    pub fn new(cfg: IslandConfig) -> Self {
        Self {
            cfg,
            open: false,
            section: SettingsSection::default(),
            quit_requested: false,
            peripherals: Vec::new(),
            hid_diag: Vec::new(),
        }
    }
}
