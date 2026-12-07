use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::sync::mpsc;
use tracing::{error, info};
use windows::Win32::{
    Media::Audio::{
        eCapture, eConsole, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator,
        MMDeviceEnumerator,
    },
    System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
};

#[derive(Debug, Clone)]
pub struct MicState {
    pub muted: bool,
}

pub struct MicModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl MicModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for MicModule {
    fn name(&self) -> &'static str {
        "microphone"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-mic".into())
            .spawn(move || {
                if let Err(e) = mic_thread(tx, stop_rx) {
                    error!("Mic thread: {e:#}");
                }
            })?;

        info!("Microphone module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn get_mic_endpoint() -> Result<IAudioEndpointVolume> {
    unsafe {
        let en: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let dev = en.GetDefaultAudioEndpoint(eCapture, eConsole)?;
        let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_INPROC_SERVER, None)?;
        Ok(ep)
    }
}

fn mic_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) -> Result<()> {
    // SAFETY: single COM init for this thread.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    }

    let mut last_muted = false;
    let mut first = true;

    loop {
        if stop_rx.try_recv().is_ok() {
            break;
        }

        if let Ok(ep) = get_mic_endpoint() {
            if let Ok(muted) = unsafe { ep.GetMute().map(|b| b.as_bool()) } {
                if first || muted != last_muted {
                    first = false;
                    last_muted = muted;
                    let _ = tx.send(ModuleEvent::Microphone(MicState { muted }));
                }
            }
        }

        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Ok(())
}

pub fn toggle_mic_mute() -> Result<()> {
    unsafe {
        let ep = get_mic_endpoint()?;
        let current = ep.GetMute()?.as_bool();
        ep.SetMute(!current, std::ptr::null())?;
    }
    Ok(())
}
