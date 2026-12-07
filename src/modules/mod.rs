pub mod media;
pub mod volume;
pub mod microphone;

use anyhow::Result;
use crossbeam_channel::Sender;
use tracing::warn;

/// Events emitted by any module to the main app loop.
#[derive(Debug, Clone)]
pub enum ModuleEvent {
    Media(media::MediaState),
    Volume(volume::VolumeState),
    Microphone(microphone::MicState),
    /// Request: show island for N ms (notification event)
    ShowBriefly { ms: u64 },
}

/// Common interface every module must implement.
pub trait IslandModule: Send + 'static {
    fn name(&self) -> &'static str;
    /// Start background work. The module sends events via `tx`.
    /// Must not block; spawn threads/tasks internally.
    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()>;
    /// Called when the module is disabled or the app exits. Must be idempotent.
    fn stop(&mut self);
}

/// Creates and optionally starts all Phase-1 modules based on the config.
pub fn build_modules(
    cfg: &crate::config::ModulesConfig,
    tx: Sender<ModuleEvent>,
) -> Vec<Box<dyn IslandModule>> {
    let mut modules: Vec<Box<dyn IslandModule>> = Vec::new();

    if cfg.media {
        let mut m = Box::new(media::MediaModule::new());
        if let Err(e) = m.start(tx.clone()) {
            warn!("Media module failed to start: {e:#}");
        } else {
            modules.push(m);
        }
    }
    if cfg.volume {
        let mut m = Box::new(volume::VolumeModule::new());
        if let Err(e) = m.start(tx.clone()) {
            warn!("Volume module failed to start: {e:#}");
        } else {
            modules.push(m);
        }
    }
    if cfg.microphone {
        let mut m = Box::new(microphone::MicModule::new());
        if let Err(e) = m.start(tx.clone()) {
            warn!("Microphone module failed to start: {e:#}");
        } else {
            modules.push(m);
        }
    }

    modules
}
