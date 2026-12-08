/// Runtime diagnosis of connected HID devices.
///
/// Called once at startup and whenever the user opens the Peripherals
/// section so we can explain why a device is missing or blocked.
use hidapi::HidApi;
use tracing::warn;

use super::logitech::{LOGITECH_VID, RECEIVER_PIDS};

#[derive(Debug, Clone)]
pub struct HidDeviceDiag {
    pub vid: u16,
    pub pid: u16,
    pub manufacturer: String,
    pub product: String,
    pub interface: i32,
    /// What Isla concluded about this device.
    pub verdict: HidVerdict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HidVerdict {
    /// Logitech receiver opened successfully; `n` paired devices found.
    LogitechOk { devices: u8 },
    /// Logitech receiver found but could not be opened (exclusive access by another app).
    LogitechBlocked,
    /// A Logitech HID device but not on the HID++ usage page (boot interface etc).
    LogitechNonHidpp,
    /// Not a supported vendor/model; no battery provider available.
    Unsupported,
}

impl HidVerdict {
    pub fn label(&self) -> String {
        match self {
            Self::LogitechOk { devices } => format!("{devices} device(s) found"),
            Self::LogitechBlocked => "Blocked — G HUB or Logi Options+ has exclusive access".into(),
            Self::LogitechNonHidpp => "Logitech (non-HID++ interface)".into(),
            Self::Unsupported => "Not supported by any provider".into(),
        }
    }

    pub fn is_actionable(&self) -> bool {
        matches!(self, Self::LogitechOk { .. } | Self::LogitechBlocked)
    }
}

/// Scan all HID devices and produce a diagnosis report.
/// Returns an empty list when hidapi cannot be initialised (should not happen).
pub fn scan_all() -> Vec<HidDeviceDiag> {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            warn!("HID diagnosis: hidapi init failed: {e:#}");
            return Vec::new();
        }
    };

    let mut result = Vec::new();

    for info in api.device_list() {
        let vid = info.vendor_id();
        let pid = info.product_id();
        let iface = info.interface_number();

        let manufacturer = info.manufacturer_string().unwrap_or("").to_owned();
        let product = info.product_string().unwrap_or("").to_owned();

        let verdict = if vid == LOGITECH_VID {
            if !RECEIVER_PIDS.contains(&pid) {
                // A Logitech device but not a 2.4 GHz receiver (e.g. wired keyboard).
                HidVerdict::Unsupported
            } else if info.usage_page() != 0xFF00 {
                // Receiver found but on the wrong interface (boot keyboard/mouse).
                HidVerdict::LogitechNonHidpp
            } else {
                // HID++ interface — try to open it.
                match api.open_path(info.path()) {
                    Ok(dev) => {
                        // Count paired devices by pinging each index.
                        let mut count = 0u8;
                        for idx in 1u8..=6 {
                            if super::hidpp::get_feature_index(&dev, idx, 0x0005).is_some() {
                                count += 1;
                            }
                        }
                        HidVerdict::LogitechOk { devices: count }
                    }
                    Err(_) => HidVerdict::LogitechBlocked,
                }
            }
        } else {
            HidVerdict::Unsupported
        };

        // Only include actionable or Logitech entries to keep the list useful.
        if verdict.is_actionable()
            || matches!(
                verdict,
                HidVerdict::LogitechNonHidpp | HidVerdict::LogitechBlocked
            )
        {
            result.push(HidDeviceDiag {
                vid,
                pid,
                manufacturer,
                product,
                interface: iface,
                verdict,
            });
        }
    }

    result
}
