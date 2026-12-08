// In debug builds keep a console so tracing logs are visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod config;
mod hover;
mod modules;
mod render;
mod settings;
mod spring;
mod theme;
mod tray;
mod ui;
mod updater;
mod window;

use anyhow::Result;
use crossbeam_channel::unbounded;
use parking_lot::Mutex;
use raw_window_handle::{HasRawWindowHandle, RawWindowHandle};
use spring::{Spring, SpringConfig};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tracing::{debug, error, info, warn};
use tracing_subscriber::EnvFilter;
use windows::Win32::{Foundation::HWND, System::Threading::CreateMutexW};
use winit::{
    dpi::PhysicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder},
    platform::windows::EventLoopBuilderExtWindows,
};

use crate::{
    config::GlassLevel,
    hover::HoverEvent,
    modules::ModuleEvent,
    render::{GlassUniforms, Renderer},
    settings::SettingsState,
    theme::{
        CANVAS_H, CANVAS_W, COMPACT_HEIGHT, COMPACT_MIN_WIDTH, EXPANDED_HEIGHT, EXPANDED_WIDTH,
        TOP_MARGIN,
    },
    ui::{IslandAction, IslandUiState},
    window::{
        apply_overlay_styles, reposition_overlay, resize_for_settings, set_clickthrough,
        ActivationRect, PersistenceRect, PillGeometry,
    },
};

/// Custom winit events for cross-thread signalling.
#[derive(Debug, Clone)]
pub enum AppEvent {
    HoverEntered,
    HoverLeft,
    ModuleEvent(ModuleEvent),
    ShowBriefly { ms: u64 },
    ConfigChanged,
    ToggleVisible,
    OpenSettings,
    CheckUpdate,
    UpdateAvailable { version: String, url: String },
    PauseIsland,
    Quit,
}

/// Explicit island visibility phase.
#[derive(Debug, Clone)]
enum IslandPhase {
    /// Fully hidden, no animation running.
    Idle,
    /// Cursor is in activation zone.
    Hovered,
    /// Briefly visible for a notification, with an expiry deadline.
    Notify { until: Instant },
    /// Cursor left; waiting out hide_delay_ms before transitioning to Idle.
    Hiding { until: Instant },
}

impl IslandPhase {
    fn is_visible(&self) -> bool {
        !matches!(self, IslandPhase::Idle)
    }
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::builder()
                .with_default_directive("isla=info".parse().unwrap())
                .from_env_lossy(),
        )
        .init();

    // Log panics via tracing before the process unwinds, so the error appears
    // in the log file even when the console is not visible (release builds).
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "<unknown>".into());
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(|s| s.as_str()))
            .unwrap_or("<non-string panic>");
        error!("panic at {location}: {payload}");
    }));

    if let Err(e) = run() {
        error!("Fatal: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let demo_mode = std::env::args().any(|a| a == "--demo");

    // ── Single instance guard ─────────────────────────────────────────────
    let _mutex = unsafe { CreateMutexW(None, true, windows::core::w!("IslaAppMutex")) };
    let last_error = unsafe { windows::Win32::Foundation::GetLastError() };
    if last_error == windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
        info!("Isla already running; exiting");
        return Ok(());
    }

    // ── Config ───────────────────────────────────────────────────────────────
    let cfg = Arc::new(Mutex::new(config::load()));
    info!("Config loaded from {}", config::config_path().display());

    if cfg.lock().autostart {
        set_autostart(true).unwrap_or_else(|e| warn!("Autostart: {e:#}"));
    }

    // ── Event loop ───────────────────────────────────────────────────────────
    let event_loop: EventLoop<AppEvent> = EventLoopBuilder::<AppEvent>::with_user_event()
        .with_any_thread(true)
        .build()?;
    let el_proxy = event_loop.create_proxy();

    // ── Overlay window ───────────────────────────────────────────────────────
    let win = Arc::new(window::create_overlay(&event_loop, &cfg.lock())?);
    let hwnd = hwnd_from_window(&win);

    // ── Renderer ─────────────────────────────────────────────────────────────
    let renderer = Arc::new(Mutex::new(pollster::block_on(Renderer::new(
        win.clone(),
        cfg.lock().glass_level.clone(),
    ))?));
    info!("GPU renderer initialised");

    // ── egui ─────────────────────────────────────────────────────────────────
    let egui_ctx = egui::Context::default();
    egui_ctx.set_visuals(egui::Visuals::dark());
    setup_fonts(&egui_ctx);
    let mut egui_state =
        egui_winit::State::new(egui_ctx.clone(), egui::ViewportId::ROOT, &*win, None, None);
    let mut egui_renderer = {
        let rend = renderer.lock();
        egui_wgpu::Renderer::new(&rend.device, rend.surface_config.format, None, 1)
    };

    // ── Hover hook ────────────────────────────────────────────────────────────
    let zone = ActivationRect::compute(&cfg.lock());
    let (hover_tx, hover_rx) = unbounded::<HoverEvent>();
    let hook_stop = Arc::new(AtomicBool::new(false));
    let hook_stop_clone = hook_stop.clone();

    std::thread::Builder::new().name("isla-hook".into()).spawn(
        move || match hover::install_hook(zone, hover_tx) {
            Ok(_guard) => hover::run_hook_pump(hook_stop_clone),
            Err(e) => error!("Failed to install hook: {e:#}"),
        },
    )?;

    let el_proxy_bridge = el_proxy.clone();
    std::thread::Builder::new()
        .name("isla-hover-bridge".into())
        .spawn(move || {
            while let Ok(ev) = hover_rx.recv() {
                let app_ev = match ev {
                    HoverEvent::Entered => AppEvent::HoverEntered,
                    HoverEvent::Left => AppEvent::HoverLeft,
                };
                let _ = el_proxy_bridge.send_event(app_ev);
            }
        })?;

    // ── Modules ──────────────────────────────────────────────────────────────
    let (mod_tx, mod_rx) = unbounded::<ModuleEvent>();
    let mut modules = modules::build_modules(&cfg.lock().modules, mod_tx);

    let el_proxy_mod = el_proxy.clone();
    std::thread::Builder::new()
        .name("isla-mod-bridge".into())
        .spawn(move || {
            while let Ok(ev) = mod_rx.recv() {
                let _ = el_proxy_mod.send_event(AppEvent::ModuleEvent(ev));
            }
        })?;

    // ── Config hot-reload ─────────────────────────────────────────────────
    let cfg_path = config::config_path();
    let el_proxy_cfg = el_proxy.clone();
    if cfg_path.exists() {
        std::thread::Builder::new()
            .name("isla-cfg-watch".into())
            .spawn(move || {
                use notify::{recommended_watcher, RecursiveMode, Watcher};
                let (tx, rx) = std::sync::mpsc::channel();
                if let Ok(mut w) = recommended_watcher(tx) {
                    if let Some(dir) = cfg_path.parent() {
                        let _ = w.watch(dir, RecursiveMode::NonRecursive);
                    }
                    for _ in rx {
                        let _ = el_proxy_cfg.send_event(AppEvent::ConfigChanged);
                    }
                }
            })?;
    }

    // ── System tray ──────────────────────────────────────────────────────
    let _tray = match tray::TrayHandle::spawn(el_proxy.clone()) {
        Ok(h) => Some(h),
        Err(e) => {
            warn!("Tray icon failed to start: {e:#}");
            None
        }
    };

    // ── Auto-update check (background, non-blocking) ──────────────────────
    let el_proxy_upd = el_proxy.clone();
    if let Err(e) = std::thread::Builder::new()
        .name("isla-updater".into())
        .spawn(move || match updater::check_for_update() {
            Ok(Some(release)) => {
                if let Some(url) = release.installer_url() {
                    let _ = el_proxy_upd.send_event(AppEvent::UpdateAvailable {
                        version: release.tag_name.clone(),
                        url: url.to_owned(),
                    });
                }
            }
            Ok(None) => info!("No update available"),
            Err(e) => warn!("Update check: {e:#}"),
        })
    {
        warn!("Updater thread spawn: {e:#}");
    }

    // ── App state ─────────────────────────────────────────────────────────
    let mut island_state = IslandUiState {
        dark_mode: true,
        ..IslandUiState::default()
    };
    let mut settings_state = SettingsState::new(cfg.lock().clone());
    // Run HID diagnosis once at startup (non-blocking — fast enumeration only).
    settings_state.hid_diag = modules::peripheral::diagnosis::scan_all();

    // Three springs: width/height expand the pill shape, alpha fades it in/out.
    let mut spring_width = Spring::with_config(SpringConfig::EXPAND);
    let mut spring_height = Spring::with_config(SpringConfig::EXPAND);
    let mut spring_alpha = Spring::with_config(SpringConfig::REVEAL);
    // Respect the user's "Show animations" accessibility setting.
    let reduce_motion = !system_animations_enabled();

    let mut phase = IslandPhase::Idle;
    let start_time = Instant::now();
    let mut last_frame_time = Instant::now();
    let mut initial_render_done = false;
    let mut last_capture = Instant::now();
    let mut island_screen_pos: (i32, i32) = (0, 0);
    // Track settings open state so we can resize the HWND to fit the panel.
    let mut settings_prev_open = false;
    // Demo cycling state.
    let mut demo_step: usize = 0;
    let mut demo_step_at = Instant::now() + Duration::from_millis(800);

    // ── Demo mode: pre-populate module state ─────────────────────────────
    if demo_mode {
        info!("Demo mode active — cycling states");
        island_state.media = Some(modules::media::MediaState {
            title: "Blinding Lights".into(),
            artist: "The Weeknd".into(),
            app_name: "Spotify".into(),
            play_state: modules::media::PlayState::Playing,
            is_playing: true,
            position_s: 42.0,
            duration_s: 200.0,
            thumbnail: None,
        });
        island_state.volume = Some(modules::volume::VolumeState {
            level: 0.65,
            muted: false,
            device_name: String::new(),
        });
        island_state.mic = Some(modules::microphone::MicState { muted: false });
        island_state.battery = Some(modules::battery::BatteryState {
            present: true,
            percent: 72,
            charging: false,
        });
        island_state.reduce_motion = reduce_motion;
        // Demo starts hidden; demo_step_at fires to begin the cycle.
    }

    // ── Main event loop ───────────────────────────────────────────────────
    event_loop.run(move |event, elwt| {
        match event {
            // ── Custom user events ─────────────────────────────────────────
            Event::UserEvent(AppEvent::HoverEntered) => {
                debug!("phase: {:?} -> Hovered (hover entered)", phase);
                spring_width.retarget(SpringConfig::EXPAND);
                spring_height.retarget(SpringConfig::EXPAND);
                spring_alpha.retarget(SpringConfig::REVEAL);
                phase = IslandPhase::Hovered;
                win.set_visible(true);
                // SAFETY: hwnd is a valid overlay window handle.
                unsafe {
                    // Winit resets GWL_EXSTYLE on every set_visible call; re-assert our styles.
                    if let Err(e) = apply_overlay_styles(hwnd) {
                        warn!("overlay styles: {e:#}");
                    }
                    set_clickthrough(hwnd, false);
                }
                win.request_redraw();
            }
            Event::UserEvent(AppEvent::HoverLeft) => {
                // The low-level hook fires HoverLeft when the cursor leaves the
                // narrow activation strip. That is too aggressive when the pill is
                // expanded — the cursor is still over the pill body. The polled
                // persistence-rect check in AboutToWait is the authoritative gate;
                // we only retarget springs here, not set click-through.
                if matches!(phase, IslandPhase::Hovered) {
                    spring_width.retarget(SpringConfig::COLLAPSE);
                    spring_height.retarget(SpringConfig::COLLAPSE);
                }
            }
            Event::UserEvent(AppEvent::ModuleEvent(ref ev)) => {
                match ev {
                    ModuleEvent::Media(s) => {
                        // When media transitions to Paused (not Playing), show briefly then
                        // auto-hide after the configurable paused_show_ms window.
                        if s.play_state == modules::media::PlayState::Paused
                            && !matches!(phase, IslandPhase::Hovered)
                        {
                            let ms = cfg.lock().timing.paused_show_ms;
                            debug!("phase: {:?} -> Notify (media paused, {}ms)", phase, ms);
                            phase = IslandPhase::Notify {
                                until: Instant::now() + Duration::from_millis(ms),
                            };
                            win.set_visible(true);
                            // SAFETY: hwnd is a valid overlay window handle.
                            unsafe {
                                if let Err(e) = apply_overlay_styles(hwnd) {
                                    warn!("overlay styles: {e:#}");
                                }
                                set_clickthrough(hwnd, true);
                            }
                        }
                        island_state.media = Some(s.clone());
                    }
                    ModuleEvent::MediaCleared => island_state.media = None,
                    ModuleEvent::Volume(s) => island_state.volume = Some(s.clone()),
                    ModuleEvent::Microphone(s) => island_state.mic = Some(s.clone()),
                    ModuleEvent::Peripheral(devs) => {
                        island_state.peripherals = devs.clone();
                        settings_state.peripherals = devs.clone();
                    }
                    ModuleEvent::Battery(s) => island_state.battery = Some(s.clone()),
                    ModuleEvent::Stats(s) => island_state.stats = Some(s.clone()),
                    ModuleEvent::Timer(s) => island_state.timer = Some(s.clone()),
                    ModuleEvent::Clipboard(s) => island_state.clipboard = Some(s.clone()),
                    ModuleEvent::Brightness(s) => island_state.brightness = Some(s.clone()),
                    ModuleEvent::Calendar(s) => island_state.calendar = Some(s.clone()),
                    ModuleEvent::Color(s) => island_state.color = Some(s.clone()),
                    ModuleEvent::Dnd(s) => island_state.dnd = Some(s.clone()),
                    ModuleEvent::Launcher(s) => island_state.launcher = Some(s.clone()),
                    ModuleEvent::ShowBriefly { ms } => {
                        let show_ms = if *ms > 0 {
                            *ms
                        } else {
                            cfg.lock().timing.notification_show_ms
                        };
                        debug!("phase: {:?} -> Notify (ShowBriefly {}ms)", phase, show_ms);
                        phase = IslandPhase::Notify {
                            until: Instant::now() + Duration::from_millis(show_ms),
                        };
                        win.set_visible(true);
                        // SAFETY: hwnd is a valid overlay window handle.
                        unsafe {
                            if let Err(e) = apply_overlay_styles(hwnd) {
                                warn!("overlay styles: {e:#}");
                            }
                            set_clickthrough(hwnd, true);
                        }
                    }
                }
                win.request_redraw();
            }
            Event::UserEvent(AppEvent::ShowBriefly { ms }) => {
                let dur = if ms > 0 {
                    ms
                } else {
                    cfg.lock().timing.notification_show_ms
                };
                debug!("phase: {:?} -> Notify (ShowBriefly {}ms)", phase, dur);
                phase = IslandPhase::Notify {
                    until: Instant::now() + Duration::from_millis(dur),
                };
                win.set_visible(true);
                // SAFETY: hwnd is a valid overlay window handle.
                unsafe {
                    if let Err(e) = apply_overlay_styles(hwnd) {
                        warn!("overlay styles: {e:#}");
                    }
                    set_clickthrough(hwnd, true);
                }
                win.request_redraw();
            }
            Event::UserEvent(AppEvent::ToggleVisible) => {
                match &phase {
                    IslandPhase::Idle => {
                        debug!("phase: Idle -> Hovered (ToggleVisible)");
                        phase = IslandPhase::Hovered;
                        win.set_visible(true);
                        // SAFETY: hwnd is a valid overlay window handle.
                        unsafe {
                            if let Err(e) = apply_overlay_styles(hwnd) {
                                warn!("overlay styles: {e:#}");
                            }
                            set_clickthrough(hwnd, false);
                        }
                    }
                    _ => {
                        debug!("phase: {:?} -> Idle (ToggleVisible)", phase);
                        phase = IslandPhase::Idle;
                        win.set_visible(false);
                    }
                }
                win.request_redraw();
            }
            // Hide island without quitting; resumes when cursor re-enters activation zone.
            Event::UserEvent(AppEvent::PauseIsland) => {
                debug!("phase: {:?} -> Idle (PauseIsland)", phase);
                phase = IslandPhase::Idle;
                win.set_visible(false);
                unsafe {
                    set_clickthrough(hwnd, true);
                }
                win.request_redraw();
            }
            Event::UserEvent(AppEvent::OpenSettings) => {
                debug!("phase: {:?} -> Hovered (OpenSettings)", phase);
                settings_state.open = true;
                phase = IslandPhase::Hovered;
                win.set_visible(true);
                // SAFETY: hwnd is a valid overlay window handle.
                unsafe {
                    if let Err(e) = apply_overlay_styles(hwnd) {
                        warn!("overlay styles: {e:#}");
                    }
                    set_clickthrough(hwnd, false);
                }
                win.request_redraw();
            }
            Event::UserEvent(AppEvent::CheckUpdate) => {
                let el_proxy_upd = el_proxy.clone();
                if let Err(e) = std::thread::Builder::new()
                    .name("isla-update-manual".into())
                    .spawn(move || match updater::check_for_update() {
                        Ok(Some(release)) => {
                            if let Some(url) = release.installer_url() {
                                let _ = el_proxy_upd.send_event(AppEvent::UpdateAvailable {
                                    version: release.tag_name.clone(),
                                    url: url.to_owned(),
                                });
                            }
                        }
                        Ok(None) => info!("Already on latest version"),
                        Err(e) => warn!("Update check: {e:#}"),
                    })
                {
                    warn!("Manual update check spawn: {e:#}");
                }
            }
            Event::UserEvent(AppEvent::UpdateAvailable { version, url }) => {
                info!("Update available: {version} — downloading from {url}");
                let url = url.clone();
                std::thread::Builder::new()
                    .name("isla-update-dl".into())
                    .spawn(move || {
                        if let Err(e) = updater::download_and_launch(&url) {
                            warn!("Update download: {e:#}");
                        }
                    })
                    .ok();
            }
            Event::UserEvent(AppEvent::ConfigChanged) => {
                let new_cfg = config::load();
                let was_high = matches!(cfg.lock().glass_level, GlassLevel::High);
                *cfg.lock() = new_cfg.clone();
                settings_state.cfg = new_cfg;
                let now_high = matches!(cfg.lock().glass_level, GlassLevel::High);
                if was_high && !now_high {
                    renderer.lock().clear_capture();
                }
                unsafe {
                    reposition_overlay(hwnd, &cfg.lock());
                }
                win.request_redraw();
            }
            Event::UserEvent(AppEvent::Quit) => {
                hook_stop.store(true, Ordering::Relaxed);
                for m in &mut modules {
                    m.stop();
                }
                elwt.exit();
            }

            // ── Window events ───────────────────────────────────────────────
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                hook_stop.store(true, Ordering::Relaxed);
                for m in &mut modules {
                    m.stop();
                }
                elwt.exit();
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(PhysicalSize { width, height }),
                ..
            } => {
                renderer.lock().resize(width, height);
            }
            Event::WindowEvent {
                event: WindowEvent::RedrawRequested,
                ..
            } => {
                initial_render_done = true;
                if !settings_state.open
                    && matches!(phase, IslandPhase::Idle)
                    && spring_alpha.is_settled(0.0)
                {
                    return;
                }

                let raw_input = egui_state.take_egui_input(&win);
                let full_output = egui_ctx.run(raw_input, |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::none())
                        .show(ctx, |ui| {
                            let actions = ui::render_island(ui, &mut island_state);
                            handle_actions(actions, &mut island_state, &mut settings_state);
                        });
                    if settings_state.open {
                        let prev_autostart = cfg.lock().autostart;
                        let changed = settings::render_settings(ctx, &mut settings_state);
                        if changed {
                            let new_autostart = settings_state.cfg.autostart;
                            *cfg.lock() = settings_state.cfg.clone();
                            if let Err(e) = config::save(&cfg.lock()) {
                                warn!("Save config: {e:#}");
                            }
                            if prev_autostart != new_autostart {
                                if let Err(e) = set_autostart(new_autostart) {
                                    warn!("Autostart registry update: {e:#}");
                                }
                            }
                        }
                        if settings_state.quit_requested {
                            settings_state.quit_requested = false;
                            let _ = el_proxy.send_event(AppEvent::Quit);
                        }
                    }
                });

                egui_state.handle_platform_output(&win, full_output.platform_output.clone());

                // ── High glass capture ─────────────────────────────────────────
                if matches!(cfg.lock().glass_level, GlassLevel::High) {
                    let fps_limit = cfg.lock().capture_fps_limit.max(1);
                    let frame_budget = Duration::from_millis(1000 / fps_limit as u64);
                    if last_capture.elapsed() >= frame_budget {
                        last_capture = Instant::now();
                        let win_size = win.inner_size();
                        let (cx, cy) = island_screen_pos;
                        if let Some(rgba) =
                            capture::capture_region(cx, cy, win_size.width, win_size.height)
                        {
                            let blur = capture::box_blur(&rgba, win_size.width, win_size.height);
                            renderer.lock().upload_capture(
                                &rgba,
                                &blur,
                                win_size.width,
                                win_size.height,
                            );
                        }
                    }
                }

                let elapsed = start_time.elapsed().as_secs_f32();
                let size = win.inner_size();
                let canvas_w_phys = size.width as f32;
                let canvas_h_phys = size.height as f32;

                // Normalised island rect for the glass shader (UV space, y=0 at top).
                let scale = canvas_w_phys / CANVAS_W;
                let ix = island_state.pill_x / CANVAS_W;
                let iy = TOP_MARGIN / CANVAS_H;
                let iw = island_state.pill_w / CANVAS_W;
                let ih = island_state.pill_h / CANVAS_H;

                // Corner radius in island-height units (0.5 = semicircle = full pill).
                let compact_r = 0.5_f32;
                let expanded_r = crate::theme::EXPANDED_RADIUS / island_state.pill_h.max(1.0);
                let corner_radius =
                    compact_r + (expanded_r - compact_r) * spring_height.x.clamp(0.0, 1.0);

                let island_aspect = island_state.pill_w / island_state.pill_h.max(1.0);
                let _ = scale; // used implicitly via pill_x/pill_w

                let uniforms = GlassUniforms {
                    island_rect: [ix, iy, iw, ih],
                    corner_radius,
                    blur_strength: 12.0,
                    refraction_mag: 0.015,
                    _pad0: 0.0,
                    cursor_pos: get_cursor_pos_normalised(hwnd, canvas_w_phys, canvas_h_phys),
                    _pad1: [0.0, 0.0],
                    tint_color: [0.0, 0.0, 0.0, 0.0], // unused; black base in shader
                    dark_mode: 1.0,
                    island_aspect,
                    time: elapsed,
                    glass_level: glass_level_to_u32(&cfg.lock().glass_level),
                };

                let ppp = full_output.pixels_per_point;
                let prims = egui_ctx.tessellate(full_output.shapes, ppp);

                let mut rend = renderer.lock();
                for (id, delta) in full_output.textures_delta.set {
                    egui_renderer.update_texture(&rend.device, &rend.queue, id, &delta);
                }
                for id in full_output.textures_delta.free {
                    egui_renderer.free_texture(&id);
                }

                let screen_desc = egui_wgpu::ScreenDescriptor {
                    size_in_pixels: [size.width, size.height],
                    pixels_per_point: ppp,
                };
                {
                    let mut tmp_enc =
                        rend.device
                            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                label: Some("egui-upload"),
                            });
                    egui_renderer.update_buffers(
                        &rend.device,
                        &rend.queue,
                        &mut tmp_enc,
                        &prims,
                        &screen_desc,
                    );
                    rend.queue.submit(std::iter::once(tmp_enc.finish()));
                }

                if let Err(e) = rend.render_frame(&uniforms, |enc, view| {
                    let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("egui-pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    egui_renderer.render(&mut rp, &prims, &screen_desc);
                }) {
                    error!("Render frame: {e:#}");
                }
            }
            Event::WindowEvent { ref event, .. } => {
                let _ = egui_state.on_window_event(&win, event);
            }

            // ── Poll timers & schedule redraws ─────────────────────────────
            Event::AboutToWait => {
                let now = Instant::now();

                // Re-show the window if it was hidden externally (e.g. Win+D / "Show desktop").
                // WS_EX_TOOLWINDOW does not protect against all ShowDesktop implementations.
                // is_visible() returns Option<bool>; treat None (unsupported platform) as visible.
                if phase.is_visible() && win.is_visible() == Some(false) {
                    win.set_visible(true);
                    // SAFETY: hwnd is a valid overlay window handle.
                    unsafe {
                        if let Err(e) = apply_overlay_styles(hwnd) {
                            warn!("overlay styles: {e:#}");
                        }
                    }
                }

                // Restore if minimised via SC_MINIMIZE (Win+Down or programmatic).
                // WS_EX_NOACTIVATE prevents most paths but be defensive.
                if phase.is_visible() && win.is_minimized() == Some(true) {
                    win.set_minimized(false);
                }

                // Resize the overlay when the settings panel opens or closes.
                // The settings window (580 × 480 lp) needs a larger canvas than the
                // normal island overlay (CANVAS_W × CANVAS_H).
                if settings_state.open != settings_prev_open {
                    settings_prev_open = settings_state.open;
                    if settings_state.open {
                        // SAFETY: hwnd is a valid overlay window handle.
                        unsafe {
                            if let Err(e) = apply_overlay_styles(hwnd) {
                                warn!("overlay styles (settings open): {e:#}");
                            }
                            resize_for_settings(hwnd, zone.dpi);
                            // apply_overlay_styles sets WS_EX_TRANSPARENT; remove it so
                            // the settings panel receives mouse input.
                            set_clickthrough(hwnd, false);
                        }
                        win.set_visible(true);
                        // Hide the glass pill while settings is showing.
                        spring_alpha.snap(0.0);
                    } else {
                        // Restore the normal island overlay dimensions and position.
                        unsafe {
                            reposition_overlay(hwnd, &cfg.lock());
                        }
                    }
                }

                // Track island screen position for High glass capture.
                {
                    use windows::Win32::{
                        Foundation::RECT, UI::WindowsAndMessaging::GetWindowRect,
                    };
                    let mut wr = RECT::default();
                    if unsafe { GetWindowRect(hwnd, &mut wr) }.is_ok() {
                        island_screen_pos = (wr.left, wr.top);
                    }
                }

                // ── Cursor polling ─────────────────────────────────────────
                if !demo_mode && !settings_state.open {
                    let in_open_zone = hover::cursor_in_zone(&zone);

                    // When visible, the cursor must leave the larger pill + margin rect
                    // (not just the narrow activation strip) before hiding begins.
                    // This is the hysteresis: open zone is small, stay-open zone is big.
                    let persist_rect = PersistenceRect::from_pill(&PillGeometry {
                        win_x: island_screen_pos.0,
                        win_y: island_screen_pos.1,
                        pill_x: island_state.pill_x,
                        pill_y: crate::theme::TOP_MARGIN,
                        pill_w: island_state.pill_w,
                        pill_h: island_state.pill_h,
                        dpi: zone.dpi,
                        margin_lp: 16.0,
                    });
                    let mut cursor_pt = windows::Win32::Foundation::POINT::default();
                    // SAFETY: GetCursorPos never fails with a valid pointer.
                    unsafe {
                        let _ =
                            windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut cursor_pt);
                    }
                    let in_persist = persist_rect.contains_point(cursor_pt);

                    if in_open_zone && !matches!(phase, IslandPhase::Hovered) {
                        info!("HoverEntered — showing island");
                        debug!("phase: {:?} -> Hovered (cursor in zone)", phase);
                        phase = IslandPhase::Hovered;
                        win.set_visible(true);
                        // SAFETY: hwnd is a valid overlay window handle.
                        unsafe {
                            if let Err(e) = apply_overlay_styles(hwnd) {
                                warn!("overlay styles: {e:#}");
                            }
                            set_clickthrough(hwnd, false);
                        }
                        win.request_redraw();
                    } else if !in_persist
                        && !cursor_button_down()
                        && matches!(phase, IslandPhase::Hovered)
                    {
                        // Cursor left the pill + margin; start the hide countdown.
                        let delay = cfg.lock().timing.hide_delay_ms;
                        debug!("phase: Hovered -> Hiding (cursor left, {}ms)", delay);
                        phase = IslandPhase::Hiding {
                            until: now + Duration::from_millis(delay),
                        };
                        // Reset manual expand so the next hover starts compact.
                        island_state.manual_expand = false;
                        // Keep click-through OFF while still animating collapse so the
                        // user can re-hover before it finishes hiding.
                    }
                }

                // ── State machine transitions ──────────────────────────────
                match &phase.clone() {
                    IslandPhase::Hiding { until } if now >= *until => {
                        debug!("phase: Hiding -> Idle (timeout)");
                        phase = IslandPhase::Idle;
                    }
                    IslandPhase::Notify { until } if now >= *until => {
                        let delay = cfg.lock().timing.hide_delay_ms;
                        debug!("phase: Notify -> Hiding (expired, {}ms)", delay);
                        phase = IslandPhase::Hiding {
                            until: now + Duration::from_millis(delay),
                        };
                    }
                    _ => {}
                }

                // ── Demo step cycling ─────────────────────────────────────
                if demo_mode && now >= demo_step_at {
                    let (next, ms): (usize, u64) = match demo_step {
                        0 => {
                            // compact pill appears
                            win.set_visible(true);
                            // SAFETY: hwnd is a valid overlay window handle.
                            unsafe {
                                if let Err(e) = apply_overlay_styles(hwnd) {
                                    warn!("overlay styles: {e:#}");
                                }
                                set_clickthrough(hwnd, false);
                            }
                            spring_width.retarget(SpringConfig::EXPAND);
                            spring_alpha.retarget(SpringConfig::REVEAL);
                            (1, 2000)
                        }
                        1 => {
                            // expand to full
                            spring_height.retarget(SpringConfig::EXPAND);
                            (2, 2800)
                        }
                        2 => {
                            // collapse back to compact
                            spring_width.retarget(SpringConfig::COLLAPSE);
                            spring_height.retarget(SpringConfig::COLLAPSE);
                            (3, 2000)
                        }
                        3 => {
                            // brief notification pulse
                            (4, 2000)
                        }
                        _ => {
                            // fade out and loop
                            spring_alpha.retarget(SpringConfig::REVEAL);
                            (0, 1500)
                        }
                    };
                    demo_step = next;
                    demo_step_at = now + Duration::from_millis(ms);
                }

                // ── Spring targets from phase (or demo override) ───────────
                let (width_target, height_target, alpha_target) = if settings_state.open {
                    // Keep the glass pill hidden while settings panel is visible.
                    (0.0_f32, 0.0_f32, 0.0_f32)
                } else if demo_mode {
                    match demo_step {
                        1 => (1.0_f32, 0.0_f32, 1.0_f32), // compact visible
                        2 => (1.0, 1.0, 1.0),             // expanded
                        3 => (1.0, 0.0, 1.0),             // back to compact
                        4 => (0.3, 0.0, 1.0),             // notification
                        _ => (0.0, 0.0, 0.0),             // hidden
                    }
                } else {
                    let vis = if phase.is_visible() { 1.0_f32 } else { 0.0 };
                    let expand = matches!(phase, IslandPhase::Hovered);
                    // Height spring only targets expand once width is open AND the user
                    // has explicitly clicked to open the media player.
                    let ht = if expand && island_state.manual_expand && spring_width.x > 0.3 {
                        1.0
                    } else {
                        0.0
                    };
                    (vis, ht, vis)
                };

                // ── Spring integration (real dt, capped at 50 ms) ─────────
                let dt = last_frame_time.elapsed().as_secs_f32().min(0.05);
                last_frame_time = now;

                if reduce_motion {
                    spring_width.snap(width_target);
                    spring_height.snap(height_target);
                    spring_alpha.snap(alpha_target);
                } else {
                    spring_width.step(width_target, dt);
                    spring_height.step(height_target, dt);
                    spring_alpha.step(alpha_target, dt);
                }

                // ── Compute pill dimensions ────────────────────────────────
                let pill_w = (COMPACT_MIN_WIDTH
                    + (EXPANDED_WIDTH - COMPACT_MIN_WIDTH) * spring_width.x.clamp(0.0, 1.5))
                .max(COMPACT_MIN_WIDTH);
                let pill_h = (COMPACT_HEIGHT
                    + (EXPANDED_HEIGHT - COMPACT_HEIGHT) * spring_height.x.clamp(0.0, 1.5))
                .max(COMPACT_HEIGHT);
                let pill_x = (CANVAS_W - pill_w) * 0.5;
                let content_alpha = (spring_height.x - 0.4).clamp(0.0, 0.6) / 0.6;

                island_state.width_t = spring_width.x;
                island_state.height_t = spring_height.x;
                island_state.alpha_t = spring_alpha.x.clamp(0.0, 1.0);
                island_state.content_alpha = content_alpha;
                island_state.expand_t = spring_height.x;
                island_state.pill_w = pill_w;
                island_state.pill_h = pill_h;
                island_state.pill_x = pill_x;
                island_state.reduce_motion = reduce_motion;

                // Once fully hidden, make window click-through and invisible.
                // Skip when settings is open — settings controls its own visibility.
                if !settings_state.open
                    && matches!(phase, IslandPhase::Idle)
                    && spring_alpha.is_settled(0.0)
                    && (!demo_mode || demo_step == 0)
                {
                    win.set_visible(false);
                    unsafe {
                        set_clickthrough(hwnd, true);
                    }
                }

                let animating = !spring_width.is_settled(width_target)
                    || !spring_height.is_settled(height_target)
                    || !spring_alpha.is_settled(alpha_target);

                if !initial_render_done || phase.is_visible() || animating || demo_mode {
                    win.request_redraw();
                    elwt.set_control_flow(ControlFlow::Poll);
                } else {
                    let next = now + Duration::from_millis(8);
                    elwt.set_control_flow(ControlFlow::WaitUntil(next));
                }
            }

            _ => {}
        }
    })?;

    Ok(())
}

fn handle_actions(
    actions: Vec<IslandAction>,
    island: &mut IslandUiState,
    settings: &mut SettingsState,
) {
    for action in actions {
        match action {
            IslandAction::MediaPlayPause => {
                if let Err(e) =
                    modules::media::send_command(modules::media::MediaCommand::PlayPause)
                {
                    warn!("Media play/pause: {e:#}");
                }
            }
            IslandAction::MediaNext => {
                if let Err(e) = modules::media::send_command(modules::media::MediaCommand::Next) {
                    warn!("Media next: {e:#}");
                }
            }
            IslandAction::MediaPrev => {
                if let Err(e) = modules::media::send_command(modules::media::MediaCommand::Prev) {
                    warn!("Media prev: {e:#}");
                }
            }
            IslandAction::ToggleMute => {
                if let Some(vol) = &island.volume {
                    if let Err(e) = modules::volume::set_mute(!vol.muted) {
                        warn!("Toggle mute: {e:#}");
                    }
                }
            }
            IslandAction::SetVolume(lvl) => {
                if let Err(e) = modules::volume::set_volume(lvl) {
                    warn!("Set volume: {e:#}");
                }
            }
            IslandAction::ToggleMic => {
                if let Err(e) = modules::microphone::toggle_mic_mute() {
                    warn!("Toggle mic: {e:#}");
                }
            }
            IslandAction::SetBrightness(lvl) => {
                if let Err(e) = modules::brightness::set_brightness(lvl) {
                    warn!("Set brightness: {e:#}");
                }
            }
            IslandAction::TimerStart { secs, label } => {
                modules::timer::start_timer(secs, label);
            }
            IslandAction::TimerStop => {
                modules::timer::stop_timer();
            }
            IslandAction::ToggleDnd => {
                modules::dnd::open_focus_assist_settings();
            }
            IslandAction::LaunchApp(path) => {
                if let Err(e) = modules::launcher::launch(&path) {
                    warn!("Launch app: {e:#}");
                }
            }
            IslandAction::OpenSettings => {
                settings.open = true;
            }
            IslandAction::ToggleExpand => {
                island.manual_expand = !island.manual_expand;
            }
        }
    }
}

fn hwnd_from_window(win: &winit::window::Window) -> HWND {
    match win.raw_window_handle() {
        RawWindowHandle::Win32(h) => HWND(h.hwnd as isize),
        _ => HWND(0),
    }
}

fn get_cursor_pos_normalised(hwnd: HWND, w: f32, h: f32) -> [f32; 2] {
    use windows::Win32::{
        Foundation::{POINT, RECT},
        UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect},
    };
    let mut pt = POINT { x: 0, y: 0 };
    let mut wr = RECT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
        if GetWindowRect(hwnd, &mut wr).is_ok() {
            pt.x -= wr.left;
            pt.y -= wr.top;
        }
    }
    [
        (pt.x as f32 / w).clamp(0.0, 1.0),
        (pt.y as f32 / h).clamp(0.0, 1.0),
    ]
}

fn glass_level_to_u32(level: &GlassLevel) -> u32 {
    match level {
        GlassLevel::Performance => 0,
        GlassLevel::Basic => 1,
        GlassLevel::High => 2,
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // Try Segoe UI Variable (Win11) then Segoe UI (Win10) for body text.
    let segoe_paths = [
        r"C:\Windows\Fonts\SegUIVar.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    for path in &segoe_paths {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert("segoe".to_owned(), egui::FontData::from_owned(data));
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, "segoe".to_owned());
            }
            break;
        }
    }

    // Add Segoe MDL2 Assets as proportional fallback for icon codepoints.
    // Private-Use-Area chars (U+E7xx–U+E9xx) not in Segoe UI will fall through to MDL2.
    let mdl2_paths = [
        r"C:\Windows\Fonts\segmdl2.ttf",
        r"C:\Windows\Fonts\SegoeIcons.ttf",
    ];
    for path in &mdl2_paths {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert("mdl2".to_owned(), egui::FontData::from_owned(data));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push("mdl2".to_owned());
            break;
        }
    }

    ctx.set_fonts(fonts);
}

fn system_animations_enabled() -> bool {
    use windows::Win32::{
        Foundation::BOOL,
        UI::WindowsAndMessaging::{SystemParametersInfoW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS},
    };
    // SPI_GETCLIENTAREAANIMATION = 0x1042
    let mut enabled = BOOL(1);
    let ok = unsafe {
        SystemParametersInfoW(
            windows::Win32::UI::WindowsAndMessaging::SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut _ as *mut std::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    !ok || enabled.as_bool()
}

/// Returns true if any primary mouse button is currently held.
/// Used to prevent hiding the island while the user is dragging a slider.
fn cursor_button_down() -> bool {
    // SAFETY: GetKeyState is always safe with a valid virtual-key code.
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
        };
        let lb = GetKeyState(VK_LBUTTON.0 as i32);
        let rb = GetKeyState(VK_RBUTTON.0 as i32);
        let mb = GetKeyState(VK_MBUTTON.0 as i32);
        // High bit set = key is pressed.
        (lb | rb | mb) & (u16::MAX as i16 ^ i16::MAX) != 0
    }
}

fn set_autostart(enable: bool) -> Result<()> {
    use windows::Win32::System::Registry::*;
    let key_path = windows::core::w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run");
    let val_name = windows::core::w!("Isla");
    let mut hkey = HKEY::default();
    unsafe {
        let err = RegOpenKeyExW(HKEY_CURRENT_USER, key_path, 0, KEY_SET_VALUE, &mut hkey);
        if err.0 != 0 {
            anyhow::bail!("RegOpenKeyExW: {err:?}");
        }
        if enable {
            let exe = std::env::current_exe()?;
            let path: Vec<u16> = exe
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let err2 = RegSetValueExW(hkey, val_name, 0, REG_SZ, Some(bytemuck::cast_slice(&path)));
            if err2.0 != 0 {
                let _ = RegCloseKey(hkey);
                anyhow::bail!("RegSetValueExW: {err2:?}");
            }
        } else {
            let _ = RegDeleteValueW(hkey, val_name);
        }
        let _ = RegCloseKey(hkey);
    }
    info!("Autostart {}", if enable { "enabled" } else { "disabled" });
    Ok(())
}
