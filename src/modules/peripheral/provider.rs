use super::types::PeripheralDevice;

/// Implemented by each hardware vendor to enumerate and read battery state
/// from their wireless peripherals.
///
/// Implementations must be `Send + 'static` so they can be moved to the
/// background polling thread.
pub trait BatteryProvider: Send + 'static {
    fn name(&self) -> &'static str;

    /// Enumerate all peripherals visible through this provider's receivers
    /// and return their current battery state.  Called every `POLL_INTERVAL`
    /// from the module thread; must not block longer than a few seconds.
    fn scan(&self) -> Vec<PeripheralDevice>;
}

// Redragon support is intentionally absent.  The HID protocol used by
// Redragon 2.4 GHz receivers is proprietary and undocumented.  It can be
// added once the protocol is captured with USBPcap and reverse-engineered;
// see docs/RULES.md rule 8 (dependencies / justification).
