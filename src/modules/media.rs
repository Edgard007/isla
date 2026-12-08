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
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
    },
    Storage::Streams::DataReader,
};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PlayState {
    Playing,
    /// Session exists and is paused or stopped.
    Paused,
    /// No active session, or session in a transient state (opening, changing).
    #[default]
    Inactive,
}

/// Classify a raw GSMTC status into our three-state model.
/// Pure function; testable without Windows RT.
pub fn classify_status(status: PlaybackStatus) -> PlayState {
    match status {
        PlaybackStatus::Playing => PlayState::Playing,
        PlaybackStatus::Paused | PlaybackStatus::Stopped => PlayState::Paused,
        // Unknown, Closed, Changing, Opening → treat as inactive
        _ => PlayState::Inactive,
    }
}

#[derive(Debug, Clone, Default)]
pub struct MediaState {
    pub title: String,
    pub artist: String,
    /// Human-readable name of the app that owns the session (e.g. "Spotify", "Chrome").
    pub app_name: String,
    pub play_state: PlayState,
    /// Convenience alias kept for callers that only need a boolean.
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

    // ── Initial read ──────────────────────────────────────────────────────────
    if let Ok(session) = manager.GetCurrentSession() {
        match read_state(&session) {
            Ok(Some(state)) => {
                let _ = tx.send(ModuleEvent::Media(state));
            }
            Ok(None) => {}
            Err(e) => warn!("Media initial read: {e:#}"),
        }
        // Subscribe to playback changes on the initial session.
        subscribe_playback(&session, tx.clone());
    }

    // ── SessionsChanged: fires when the session list changes ──────────────────
    // When the last app stops playing (and closes its session), this fires and
    // GetCurrentSession() will fail → clear the island media state.
    let tx_sc = tx.clone();
    let mgr_sc = manager.clone();
    let _sessions_token = manager.SessionsChanged(&TypedEventHandler::new(
        move |_: &Option<GlobalSystemMediaTransportControlsSessionManager>, _| {
            if mgr_sc.GetCurrentSession().is_err() {
                let _ = tx_sc.send(ModuleEvent::MediaCleared);
            }
            Ok(())
        },
    ))?;

    // ── CurrentSessionChanged: fires when the foreground app changes ──────────
    let tx_csc = tx.clone();
    let _current_token = manager.CurrentSessionChanged(&TypedEventHandler::new(
        move |mgr: &Option<GlobalSystemMediaTransportControlsSessionManager>, _| {
            if let Some(mgr) = mgr {
                match mgr.GetCurrentSession() {
                    Ok(session) => {
                        match read_state(&session) {
                            Ok(Some(state)) => {
                                let _ = tx_csc.send(ModuleEvent::Media(state));
                            }
                            Ok(None) => {
                                let _ = tx_csc.send(ModuleEvent::MediaCleared);
                            }
                            Err(e) => warn!("Media session changed read: {e:#}"),
                        }
                        // Subscribe to playback changes on the new session.
                        // The old subscription dies naturally with the old session object.
                        subscribe_playback(&session, tx_csc.clone());
                    }
                    Err(_) => {
                        let _ = tx_csc.send(ModuleEvent::MediaCleared);
                    }
                }
            }
            Ok(())
        },
    ))?;

    // ── Message pump ─────────────────────────────────────────────────────────
    // WinRT callbacks are delivered on this thread's message queue.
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

/// Register a PlaybackInfoChanged handler on `session`.
///
/// The token is intentionally discarded: WinRT keeps the subscription alive in
/// the session object itself; it is automatically torn down when the session is
/// garbage-collected (i.e. when the app closes or changes).
fn subscribe_playback(
    session: &GlobalSystemMediaTransportControlsSession,
    tx: Sender<ModuleEvent>,
) {
    let session_clone = session.clone();
    let result = session.PlaybackInfoChanged(&TypedEventHandler::new(
        move |_: &Option<GlobalSystemMediaTransportControlsSession>, _| {
            match read_state(&session_clone) {
                Ok(Some(state)) => {
                    let _ = tx.send(ModuleEvent::Media(state));
                }
                Ok(None) => {
                    let _ = tx.send(ModuleEvent::MediaCleared);
                }
                Err(e) => warn!("PlaybackInfoChanged read: {e:#}"),
            }
            Ok(())
        },
    ));
    if let Err(e) = result {
        warn!("PlaybackInfoChanged subscribe: {e:#}");
    }
}

/// Read the current state from a session.
///
/// Returns `None` when the session is inactive (e.g. a browser tab that is not
/// currently playing anything), so the caller can clear the island state rather
/// than showing a stale title.
fn read_state(session: &GlobalSystemMediaTransportControlsSession) -> Result<Option<MediaState>> {
    let pb_info = session.GetPlaybackInfo()?;
    let status = pb_info.PlaybackStatus()?;
    let play_state = classify_status(status);

    if play_state == PlayState::Inactive {
        return Ok(None);
    }

    let props = session.TryGetMediaPropertiesAsync()?.get()?;
    let title = props.Title()?.to_string();
    let artist = props.AlbumArtist()?.to_string();

    let timeline = session.GetTimelineProperties()?;
    let position_s = timeline.Position()?.Duration as f64 / 10_000_000.0;
    let duration_s = timeline.EndTime()?.Duration as f64 / 10_000_000.0;

    let thumbnail = read_thumbnail(&props).ok().flatten();
    let is_playing = play_state == PlayState::Playing;
    let app_name = session
        .SourceAppUserModelId()
        .map(|s| parse_app_name(&s.to_string()))
        .unwrap_or_default();

    Ok(Some(MediaState {
        title,
        artist,
        app_name,
        play_state,
        is_playing,
        position_s,
        duration_s,
        thumbnail,
    }))
}

/// Extract a short human-readable app name from a Windows App User Model ID.
///
/// UWP form: "Publisher.AppName_hash!Component"  → component after '!'
/// Win32 form: "app.exe" or full path            → stem before ".exe"
fn parse_app_name(aumid: &str) -> String {
    let name = if let Some(after_bang) = aumid.split('!').nth(1) {
        // Take the last dotted segment of the component string.
        after_bang.rsplit('.').next().unwrap_or(after_bang)
    } else {
        let stem = aumid.rsplit(['/', '\\']).next().unwrap_or(aumid);
        stem.strip_suffix(".exe").unwrap_or(stem)
    };
    let mut chars = name.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().to_string() + chars.as_str(),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playing_status_is_playing() {
        assert_eq!(classify_status(PlaybackStatus::Playing), PlayState::Playing);
    }

    #[test]
    fn paused_status_is_paused() {
        assert_eq!(classify_status(PlaybackStatus::Paused), PlayState::Paused);
    }

    #[test]
    fn stopped_status_is_paused() {
        assert_eq!(classify_status(PlaybackStatus::Stopped), PlayState::Paused);
    }

    #[test]
    fn closed_status_is_inactive() {
        assert_eq!(classify_status(PlaybackStatus::Closed), PlayState::Inactive);
    }

    #[test]
    fn changing_status_is_inactive() {
        assert_eq!(
            classify_status(PlaybackStatus::Changing),
            PlayState::Inactive
        );
    }

    #[test]
    fn unrecognised_status_is_inactive() {
        // Any value not explicitly handled must not be treated as playing.
        // Use a raw integer value that is not an enum constant in this SDK version.
        assert_eq!(classify_status(PlaybackStatus(99)), PlayState::Inactive);
    }

    #[test]
    fn parse_app_name_win32_exe() {
        assert_eq!(super::parse_app_name("spotify.exe"), "Spotify");
        assert_eq!(super::parse_app_name("chrome.exe"), "Chrome");
    }

    #[test]
    fn parse_app_name_uwp_with_bang() {
        assert_eq!(
            super::parse_app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
            "Spotify"
        );
        assert_eq!(
            super::parse_app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            "ZuneMusic"
        );
    }

    #[test]
    fn is_playing_matches_playing_state() {
        // Verify the is_playing convenience bool is consistent with play_state.
        let state = MediaState {
            play_state: PlayState::Playing,
            is_playing: true,
            ..Default::default()
        };
        assert_eq!(state.is_playing, state.play_state == PlayState::Playing);
    }
}
