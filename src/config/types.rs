use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlassLevel {
    High,
    #[default]
    Basic,
    Performance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivationZone {
    /// Width of the hot-zone (px, logical)
    pub width: u32,
    /// Height of the hot-zone (px, logical)
    pub height: u32,
}
impl Default for ActivationZone {
    fn default() -> Self {
        Self {
            width: 300,
            height: 6,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimingConfig {
    /// ms to wait after cursor leaves before hiding
    pub hide_delay_ms: u64,
    /// ms to show for notification events (no hover)
    pub notification_show_ms: u64,
    /// ms to keep showing after media is paused/stopped before auto-hiding
    #[serde(default = "TimingConfig::default_paused_show_ms")]
    pub paused_show_ms: u64,
    /// ms for show animation
    pub show_anim_ms: u64,
    /// ms for hide animation
    pub hide_anim_ms: u64,
}
impl TimingConfig {
    fn default_paused_show_ms() -> u64 {
        3000
    }
}
impl Default for TimingConfig {
    fn default() -> Self {
        Self {
            hide_delay_ms: 700,
            notification_show_ms: 2000,
            paused_show_ms: Self::default_paused_show_ms(),
            show_anim_ms: 180,
            hide_anim_ms: 220,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModulesConfig {
    pub media: bool,
    pub volume: bool,
    pub microphone: bool,
    pub brightness: bool,
    pub timer: bool,
    pub clipboard: bool,
    pub battery: bool,
    pub system: bool,
    pub file_tray: bool,
    pub screen_capture: bool,
    pub launcher: bool,
    pub do_not_disturb: bool,
    pub native_osd_hide: bool,
    #[serde(default)]
    pub peripherals: bool,
    // optional / off by default
    pub calendar: bool,
    pub color_picker: bool,
    pub keyboard_indicator: bool,
}
impl ModulesConfig {
    pub fn default_enabled() -> Self {
        Self {
            media: true,
            volume: true,
            microphone: true,
            brightness: true,
            timer: true,
            clipboard: true,
            battery: true,
            system: true,
            file_tray: false,
            screen_capture: false,
            launcher: true,
            do_not_disturb: true,
            native_osd_hide: false,
            peripherals: true,
            calendar: false,
            color_picker: false,
            keyboard_indicator: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IslandConfig {
    /// 0 = primary monitor
    pub monitor_index: usize,
    pub glass_level: GlassLevel,
    pub activation_zone: ActivationZone,
    pub timing: TimingConfig,
    pub modules: ModulesConfig,
    /// Start with Windows (HKCU Run)
    pub autostart: bool,
    /// Maximum capture fps for High glass level
    pub capture_fps_limit: u32,
}

impl Default for IslandConfig {
    fn default() -> Self {
        Self {
            monitor_index: 0,
            glass_level: GlassLevel::Basic,
            activation_zone: ActivationZone::default(),
            timing: TimingConfig::default(),
            modules: ModulesConfig::default_enabled(),
            autostart: true,
            capture_fps_limit: 30,
        }
    }
}
