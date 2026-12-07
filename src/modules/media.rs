use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::sync::mpsc;
use tracing::{error, info, warn};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession,
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    },
    Storage::Streams::DataReader,
};

#[derive(Debug, Clone, Default)]
pub struct MediaState {
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
    pub position_s: f64,
    pub duration_s: f64,
    pub thumbnail: Option<Vec<u8>>,
}

pub struct MediaModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl MediaModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for MediaModule {
    fn name(&self) -> &'static str {
        "media"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-media".into())
            .spawn(move || {
                if let Err(e) = media_thread(tx, stop_rx) {
                    error!("Media thread: {e:#}");
                }
            })?;

        info!("Media module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn media_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) -> Result<()> {
    // SAFETY: CoInitializeEx is called once on this thread before any COM use.
    unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
        .ok()?;
    }

    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?;

    let read_and_send = {
        let tx = tx.clone();
        move |session: &GlobalSystemMediaTransportControlsSession| -> Result<()> {
            let props = session.TryGetMediaPropertiesAsync()?.get()?;
            let title = props.Title()?.to_string();
            let artist = props.AlbumArtist()?.to_string();

            let pb_info = session.GetPlaybackInfo()?;
            let is_playing = pb_info.PlaybackStatus()?
                == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;

            let timeline = session.GetTimelineProperties()?;
            let position_s = timeline.Position()?.Duration as f64 / 10_000_000.0;
            let duration_s = timeline.EndTime()?.Duration as f64 / 10_000_000.0;

            let thumbnail = read_thumbnail(&props).ok().flatten();

            let _ = tx.send(ModuleEvent::Media(MediaState {
                title,
                artist,
                is_playing,
                position_s,
                duration_s,
                thumbnail,
            }));
            Ok(())
        }
    };

    if let Ok(session) = manager.GetCurrentSession() {
        if let Err(e) = read_and_send(&session) {
            warn!("Media initial read: {e:#}");
        }
    }

    let _token = manager.CurrentSessionChanged(&TypedEventHandler::new(
        move |mgr: &Option<GlobalSystemMediaTransportControlsSessionManager>, _| {
            if let Some(mgr) = mgr {
                if let Ok(session) = mgr.GetCurrentSession() {
                    if let Err(e) = read_and_send(&session) {
                        warn!("Media session change: {e:#}");
                    }
                }
            }
            Ok(())
        },
    ))?;

    loop {
        if stop_rx.try_recv().is_ok() {
            break;
        }
        unsafe {
            let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::PeekMessageW(
                &mut msg,
                windows::Win32::Foundation::HWND::default(),
                0,
                0,
                windows::Win32::UI::WindowsAndMessaging::PM_REMOVE,
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(())
}

fn read_thumbnail(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Result<Option<Vec<u8>>> {
    let ref_thumb = props.Thumbnail()?;
    let stream = ref_thumb.OpenReadAsync()?.get()?;
    let size = stream.Size()? as usize;
    if size == 0 {
        return Ok(None);
    }

    let reader = DataReader::CreateDataReader(&stream)?;
    reader.LoadAsync(size as u32)?.get()?;
    let mut buf = vec![0u8; size];
    reader.ReadBytes(&mut buf)?;
    Ok(Some(buf))
}

pub fn send_command(cmd: MediaCommand) -> Result<()> {
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?;
    let session = manager.GetCurrentSession()?;
    match cmd {
        MediaCommand::PlayPause => {
            session.TryTogglePlayPauseAsync()?.get()?;
        }
        MediaCommand::Next => {
            session.TrySkipNextAsync()?.get()?;
        }
        MediaCommand::Prev => {
            session.TrySkipPreviousAsync()?.get()?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum MediaCommand {
    PlayPause,
    Next,
    Prev,
}
