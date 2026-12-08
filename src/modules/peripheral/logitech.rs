use hidapi::HidApi;
use tracing::{debug, warn};

use super::{
    hidpp,
    provider::BatteryProvider,
    types::{BatteryInfo, DeviceKind, PeripheralDevice},
};

pub const LOGITECH_VID: u16 = 0x046D;

/// USB product IDs for known 2.4 GHz receivers.
/// Source: Solaar project (GPL-2.0), receiver_descriptors.py.
pub const RECEIVER_PIDS: &[u16] = &[
    0xC52B, // Unifying
    0xC532, // Unifying nano
    0xC534, // Unifying nano 2
    0xC548, // Bolt
    0xC539, 0xC53A, 0xC53D, 0xC53F, // Lightspeed G903/G502/G502X/G903X
    0xC541, 0xC545, 0xC547, 0xC549, 0xC54B, // Lightspeed Pro X/G733/G935/G Pro X/G Pro
];

/// HID usage page for the Logitech HID++ control interface.
/// The receiver exposes multiple HID collections; this one carries HID++ traffic.
const HIDPP_USAGE_PAGE: u16 = 0xFF00;

const FEAT_NAME_AND_TYPE: u16 = 0x0005;
const FEAT_BATTERY_STATUS: u16 = 0x1000;
const FEAT_UNIFIED_BATTERY: u16 = 0x1004;

const MAX_DEVICE_INDEX: u8 = 6;

/// HID++ 2.0 device type codes (feature 0x0005, function 2).
const TYPE_KEYBOARD: u8 = 1;
const TYPE_MOUSE: u8 = 4;
const TYPE_TRACKBALL: u8 = 6;
const TYPE_HEADSET: u8 = 8;

pub struct LogitechProvider;

impl BatteryProvider for LogitechProvider {
    fn name(&self) -> &'static str {
        "logitech"
    }

    fn scan(&self) -> Vec<PeripheralDevice> {
        let api = match HidApi::new() {
            Ok(a) => a,
            Err(e) => {
                warn!("hidapi init failed: {e:#}");
                return Vec::new();
            }
        };

        let mut result = Vec::new();

        for info in api.device_list() {
            if info.vendor_id() != LOGITECH_VID {
                continue;
            }
            if !RECEIVER_PIDS.contains(&info.product_id()) {
                continue;
            }
            // The receiver exposes several HID collections; we need the one on
            // the HID++ usage page, not the standard keyboard/mouse collections.
            if info.usage_page() != HIDPP_USAGE_PAGE {
                continue;
            }

            match api.open_path(info.path()) {
                Ok(dev) => {
                    for idx in 1..=MAX_DEVICE_INDEX {
                        if let Some(peripheral) = probe_device(&dev, idx) {
                            result.push(peripheral);
                        }
                    }
                }
                Err(e) => {
                    // G HUB and Options+ open receivers with exclusive access,
                    // causing ERROR_SHARING_VIOLATION here.  Report as blocked
                    // rather than silently dropping the receiver.
                    debug!("Cannot open receiver {:04X}: {e:#}", info.product_id());
                    result.push(PeripheralDevice {
                        name: receiver_name(info.product_id()).into(),
                        kind: DeviceKind::Unknown,
                        battery: BatteryInfo::Blocked,
                    });
                }
            }
        }

        result
    }
}

fn probe_device(dev: &hidapi::HidDevice, device_index: u8) -> Option<PeripheralDevice> {
    // Feature 0x0005 (NameAndType) is ubiquitous across HID++ 2.0 devices.
    // Failure means the slot is unpaired or the device is off.
    let (name, kind) = read_name_and_type(dev, device_index)?;

    let battery = read_battery_1004(dev, device_index)
        .or_else(|| read_battery_1000(dev, device_index))
        .map(BatteryInfo::Level)
        .unwrap_or(BatteryInfo::Unavailable);

    Some(PeripheralDevice {
        name,
        kind,
        battery,
    })
}

fn read_name_and_type(dev: &hidapi::HidDevice, device_index: u8) -> Option<(String, DeviceKind)> {
    let feat = hidpp::get_feature_index(dev, device_index, FEAT_NAME_AND_TYPE)?;

    // GetDeviceType (function 2) — single byte result in resp[4].
    let kind = hidpp::call_short(dev, device_index, feat, 2, [0, 0, 0])
        .map(|r| device_kind_from_type(r[4]))
        .unwrap_or(DeviceKind::Unknown);

    // GetCount (function 0) — resp[4] is the UTF-8 name length in bytes.
    let name = hidpp::call_short(dev, device_index, feat, 0, [0, 0, 0])
        .and_then(|count_resp| {
            let len = count_resp[4] as usize;
            if len == 0 || len > 32 {
                return None;
            }
            // GetNameAt(charIndex=0) (function 1) — long report returns up to 15 chars.
            hidpp::call_long(dev, device_index, feat, 1).map(|resp| {
                resp[4..4 + len.min(15)]
                    .iter()
                    .take_while(|&&c| c != 0 && c.is_ascii())
                    .map(|&c| c as char)
                    .collect::<String>()
            })
        })
        .unwrap_or_else(|| format!("Logitech {}", kind.label()));

    Some((name, kind))
}

/// Feature 0x1004 (IUnifiedBattery) — GetStatus is function 1.
/// resp[4] = state_of_charge (0–100 %).
fn read_battery_1004(dev: &hidapi::HidDevice, device_index: u8) -> Option<u8> {
    let feat = hidpp::get_feature_index(dev, device_index, FEAT_UNIFIED_BATTERY)?;
    hidpp::call_short(dev, device_index, feat, 1, [0, 0, 0]).map(|r| r[4])
}

/// Feature 0x1000 (IBattery) — GetBatteryLevelStatus is function 0.
/// resp[4] = discharge_level (0–100 %).
fn read_battery_1000(dev: &hidapi::HidDevice, device_index: u8) -> Option<u8> {
    let feat = hidpp::get_feature_index(dev, device_index, FEAT_BATTERY_STATUS)?;
    hidpp::call_short(dev, device_index, feat, 0, [0, 0, 0]).map(|r| r[4])
}

fn device_kind_from_type(t: u8) -> DeviceKind {
    match t {
        TYPE_KEYBOARD => DeviceKind::Keyboard,
        TYPE_MOUSE => DeviceKind::Mouse,
        TYPE_TRACKBALL => DeviceKind::Trackball,
        TYPE_HEADSET => DeviceKind::Headset,
        _ => DeviceKind::Unknown,
    }
}

fn receiver_name(pid: u16) -> &'static str {
    match pid {
        0xC52B | 0xC532 | 0xC534 => "Unifying receiver",
        0xC548 => "Bolt receiver",
        _ => "Lightspeed receiver",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_kind_mapping() {
        assert_eq!(device_kind_from_type(1), DeviceKind::Keyboard);
        assert_eq!(device_kind_from_type(4), DeviceKind::Mouse);
        assert_eq!(device_kind_from_type(6), DeviceKind::Trackball);
        assert_eq!(device_kind_from_type(8), DeviceKind::Headset);
        assert_eq!(device_kind_from_type(99), DeviceKind::Unknown);
    }

    #[test]
    fn receiver_name_mapping() {
        assert_eq!(receiver_name(0xC52B), "Unifying receiver");
        assert_eq!(receiver_name(0xC548), "Bolt receiver");
        assert_eq!(receiver_name(0xC539), "Lightspeed receiver");
    }
}
