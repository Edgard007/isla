use anyhow::Result;
use crossbeam_channel::Sender;
use std::sync::mpsc;
use tracing::{error, info};
use windows::Win32::{
    Media::Audio::{
        Endpoints::IAudioEndpointVolume,
        IMMDeviceEnumerator, MMDeviceEnumerator, eRender, eConsole,
    },
    System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, CoInitializeEx, COINIT_MULTITHREADED},
    UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY},
    System::Com::STGM_READ,
};
use super::{IslandModule, ModuleEvent};

#[derive(Debug, Clone)]
pub struct VolumeState {
    pub level: f32,
    pub muted: bool,
    pub device_name: String,
}

pub struct VolumeModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl VolumeModule {
    pub fn new() -> Self { Self { stop_tx: None } }
}

impl IslandModule for VolumeModule {
    fn name(&self) -> &'static str { "volume" }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-volume".into())
            .spawn(move || {
                if let Err(e) = volume_thread(tx, stop_rx) {
                    error!("Volume thread: {e:#}");
                }
            })?;

        info!("Volume module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() { let _ = tx.try_send(()); }
    }
}

fn get_endpoint() -> Result<IAudioEndpointVolume> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_INPROC_SERVER, None)?;
        Ok(ep)
    }
}

fn read_state() -> Result<VolumeState> {
    let ep = get_endpoint()?;
    let level = unsafe { ep.GetMasterVolumeLevelScalar()? };
    let muted = unsafe { ep.GetMute()?.as_bool() };
    Ok(VolumeState { level, muted, device_name: get_device_name()? })
}

fn get_device_name() -> Result<String> {
    // PKEY_Device_FriendlyName  {A45C254E-DF1C-4EFD-8020-67D146A850E0}, 14
    let pkey = PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let ps: IPropertyStore = dev.OpenPropertyStore(STGM_READ)?;
        let variant = ps.GetValue(&pkey)?;
        // PROPVARIANT is a union; first u16 is vt. VT_LPWSTR = 31.
        // SAFETY: PROPVARIANT layout is defined by COM spec.
        let vt = *(&variant as *const _ as *const u16);
        if vt == 31 {
            let ptr = *(&variant as *const _ as *const usize).add(1) as *const u16;
            if !ptr.is_null() {
                use windows::core::PCWSTR;
                return Ok(PCWSTR(ptr).to_string().unwrap_or_else(|_| "Audio Device".into()));
            }
        }
    }
    Ok("Audio Device".into())
}

fn volume_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) -> Result<()> {
    // SAFETY: single COM init for this thread.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()?; }

    let mut last = VolumeState { level: -1.0, muted: false, device_name: String::new() };

    loop {
        if stop_rx.try_recv().is_ok() { break; }

        match read_state() {
            Ok(state) => {
                // Only send if changed
                if (state.level - last.level).abs() > 0.005 || state.muted != last.muted {
                    let prev_muted = last.muted;
                    let prev_level = last.level;
                    last = state.clone();
                    let _ = tx.send(ModuleEvent::Volume(state));
                    // Trigger OSD-style brief show on change
                    if last.level >= 0.0 {  // skip initial send
                        let _ = tx.send(ModuleEvent::ShowBriefly { ms: 2000 });
                    }
                }
            }
            Err(_) => {}
        }

        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    Ok(())
}

pub fn set_volume(level: f32) -> Result<()> {
    unsafe {
        let ep = get_endpoint()?;
        ep.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null())?;
    }
    Ok(())
}

pub fn set_mute(muted: bool) -> Result<()> {
    unsafe {
        let ep = get_endpoint()?;
        ep.SetMute(muted, std::ptr::null())?;
    }
    Ok(())
}
