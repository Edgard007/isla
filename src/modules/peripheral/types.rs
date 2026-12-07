/// A wireless peripheral discovered via a 2.4 GHz USB receiver.
#[derive(Debug, Clone, PartialEq)]
pub struct PeripheralDevice {
    pub name: String,
    pub kind: DeviceKind,
    pub battery: BatteryInfo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Keyboard,
    Mouse,
    Trackball,
    Headset,
    Unknown,
}

impl DeviceKind {
    /// Short ASCII label for compact UI display.
    pub fn label(self) -> &'static str {
        match self {
            Self::Keyboard => "Kbd",
            Self::Mouse => "Mse",
            Self::Trackball => "TBl",
            Self::Headset => "HS",
            Self::Unknown => "Dev",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BatteryInfo {
    /// Battery percentage in range 0–100.
    Level(u8),
    /// Device is present but does not expose a battery feature.
    Unavailable,
    /// Receiver access was denied (another app holds exclusive access).
    Blocked,
}

pub const LOW_BATTERY_THRESHOLD: u8 = 15;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_battery_threshold_is_15() {
        assert_eq!(LOW_BATTERY_THRESHOLD, 15);
    }

    #[test]
    fn battery_level_comparison() {
        assert!(
            matches!(BatteryInfo::Level(10), BatteryInfo::Level(lvl) if lvl <= LOW_BATTERY_THRESHOLD)
        );
        assert!(
            !matches!(BatteryInfo::Level(16), BatteryInfo::Level(lvl) if lvl <= LOW_BATTERY_THRESHOLD)
        );
    }

    #[test]
    fn device_kind_labels_are_ascii() {
        for kind in [
            DeviceKind::Keyboard,
            DeviceKind::Mouse,
            DeviceKind::Trackball,
            DeviceKind::Headset,
            DeviceKind::Unknown,
        ] {
            assert!(kind.label().is_ascii());
        }
    }
}
