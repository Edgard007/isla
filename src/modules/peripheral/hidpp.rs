/// HID++ 2.0 protocol helpers for Logitech receivers.
///
/// All communication goes through the receiver's HID device handle.
/// Individual peripherals are addressed by `device_index` (1–6).
/// The receiver itself uses index 0xFF (never queried here).
use hidapi::HidDevice;

const REPORT_SHORT: u8 = 0x10;
const REPORT_LONG: u8 = 0x11;

pub const SHORT_LEN: usize = 7;
pub const LONG_LEN: usize = 20;

/// Maximum milliseconds to wait for a single HID read.
/// 300 ms is enough for a radio round-trip; shorter means faster empty-slot
/// detection, but too short can drop responses from sleeping devices.
const READ_TIMEOUT_MS: i32 = 300;

/// Retries per request to skip unsolicited notifications that arrive between
/// our write and the expected response.
const MAX_RETRIES: usize = 4;

fn short_req(
    device_index: u8,
    feature_index: u8,
    function_id: u8,
    params: [u8; 3],
) -> [u8; SHORT_LEN] {
    [
        REPORT_SHORT,
        device_index,
        feature_index,
        (function_id & 0x0F) << 4,
        params[0],
        params[1],
        params[2],
    ]
}

fn long_req(device_index: u8, feature_index: u8, function_id: u8) -> [u8; LONG_LEN] {
    let mut b = [0u8; LONG_LEN];
    b[0] = REPORT_LONG;
    b[1] = device_index;
    b[2] = feature_index;
    b[3] = (function_id & 0x0F) << 4;
    b
}

/// Read responses until we find one addressed to `device_index` for
/// `feature_index`, or we exhaust retries.
///
/// A 20-byte buffer is used for both short and long reports.  For short
/// reports the driver returns 7 bytes; bytes 7–19 remain zero, which is a
/// safe default for all callers.
fn read_response(dev: &HidDevice, device_index: u8, feature_index: u8) -> Option<[u8; LONG_LEN]> {
    let mut buf = [0u8; LONG_LEN];
    for _ in 0..MAX_RETRIES {
        match dev.read_timeout(&mut buf, READ_TIMEOUT_MS) {
            Ok(n) if n >= 5 => {
                if buf[1] != device_index {
                    continue; // unsolicited notification for another device
                }
                // 0xFF / 0x8F in the feature-index byte indicates an error response.
                if buf[2] == 0xFF || buf[2] == 0x8F {
                    return None;
                }
                if buf[2] == feature_index {
                    return Some(buf);
                }
                // Response for a different feature (e.g. keep-alive); retry.
            }
            _ => return None,
        }
    }
    None
}

/// Query the IRoot feature (index 0) to find the runtime index assigned to
/// `feature_id`.  Returns `None` if the device is absent or the feature is
/// unsupported.
pub fn get_feature_index(dev: &HidDevice, device_index: u8, feature_id: u16) -> Option<u8> {
    let req = short_req(
        device_index,
        0x00,
        0,
        [(feature_id >> 8) as u8, (feature_id & 0xFF) as u8, 0x00],
    );
    dev.write(&req).ok()?;
    let resp = read_response(dev, device_index, 0x00)?;
    // resp[4] = feature index; 0 means feature not present.
    let idx = resp[4];
    if idx == 0 {
        None
    } else {
        Some(idx)
    }
}

/// Send a short HID++ request and return the 20-byte response buffer.
pub fn call_short(
    dev: &HidDevice,
    device_index: u8,
    feature_index: u8,
    function_id: u8,
    params: [u8; 3],
) -> Option<[u8; LONG_LEN]> {
    let req = short_req(device_index, feature_index, function_id, params);
    dev.write(&req).ok()?;
    read_response(dev, device_index, feature_index)
}

/// Send a long HID++ request and return the 20-byte response buffer.
/// Used for functions that return more than 3 payload bytes (e.g. device name).
pub fn call_long(
    dev: &HidDevice,
    device_index: u8,
    feature_index: u8,
    function_id: u8,
) -> Option<[u8; LONG_LEN]> {
    let req = long_req(device_index, feature_index, function_id);
    dev.write(&req).ok()?;
    read_response(dev, device_index, feature_index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_req_layout() {
        let r = short_req(0x02, 0x05, 1, [0xAA, 0xBB, 0x00]);
        assert_eq!(r[0], REPORT_SHORT);
        assert_eq!(r[1], 0x02); // device_index
        assert_eq!(r[2], 0x05); // feature_index
        assert_eq!(r[3], 0x10); // function 1 in upper nibble
        assert_eq!(r[4], 0xAA);
        assert_eq!(r[5], 0xBB);
    }

    #[test]
    fn long_req_layout() {
        let r = long_req(0x03, 0x07, 2);
        assert_eq!(r[0], REPORT_LONG);
        assert_eq!(r[1], 0x03);
        assert_eq!(r[2], 0x07);
        assert_eq!(r[3], 0x20); // function 2 in upper nibble
        assert_eq!(r[4], 0x00); // params zeroed
    }
}
