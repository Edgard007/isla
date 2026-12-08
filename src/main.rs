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
use spring::Spring;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tracing::{error, info, warn};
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
    ui::{IslandAction, IslandUiState},
    window::{reposition_overlay, set_clickthrough, ActivationRect},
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
        .with_env_filter(EnvFilter::from_default_env().add_directive("isla=info".parse().unwrap()))
        .init();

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

    // Springs: omega0=18, zeta=1.0 (critically damped, snappy)
    let mut spring_expand = Spring::new(18.0, 1.0);
    let mut spring_alpha = Spring::new(10.0, 1.0);

    let mut phase = IslandPhase::Idle;
    let start_time = Instant::now();
    let mut initial_render_done = false;
    // High glass level: track last capture time for FPS limiting.
    let mut last_capture = Instant::now();
    // Position of the island window (top-left in screen coords) for screen capture.
    let mut island_screen_pos: (i32, i32) = (0, 0);

    // ── Demo mode: pre-populate state and show immediately ────────────────
    if demo_mode {
        info!("Demo mode active");
        island_state.media = Some(modules::media::MediaState {
            title: "Blinding Lights".into(),
            artist: "The Weeknd".into(),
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
        phase = IslandPhase::Hovered;
        spring_alpha.snap(1.0);
        spring_expand.snap(1.0);
        win.set_visible(true);
        unsafe {
            set_clickthrough(hwnd, false);
        }
    }

    // ── Main event loop ───────────────────────────────────────────────────
    event_loop.run(move |event, elwt| {
        match event {
            // ── Custom user events ─────────────────────────────────────────
            Event::UserEvent(AppEvent::HoverEntered) => {
                phase = IslandPhase::Hovered;
                win.set_visible(true);
                unsafe {
                    set_clickthrough(hwnd, false);
                }
                win.request_redraw();
            }
            Event::UserEvent(AppEvent::HoverLeft) => {
                if matches!(phase, IslandPhase::Hovered) {
                    let delay = cfg.lock().timing.hide_delay_ms;
                    phase = IslandPhase::Hiding {
                        until: Instant::now() + Duration::from_millis(delay),
                    };
                    unsafe {
                        set_clickthrough(hwnd, true);
                    }
                }
            }
            Event::UserEvent(AppEvent::ModuleEvent(ref ev)) => {
                match ev {
                    ModuleEvent::Media(s) => island_state.media = Some(s.clone()),
                    ModuleEvent::Volume(s) => island_state.volume = Some(s.clone()),
                    ModuleEvent::Microphone(s) => island_state.mic = Some(s.clone()),
                    ModuleEvent::Peripheral(devs) => island_state.peripherals = devs.clone(),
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
                        phase = IslandPhase::Notify {
                            until: Instant::now() + Duration::from_millis(show_ms),
                        };
                        win.set_visible(true);
                        unsafe {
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
                phase = IslandPhase::Notify {
                    until: Instant::now() + Duration::from_millis(dur),
                };
                win.set_visible(true);
                unsafe {
                    set_clickthrough(hwnd, true);
                }
                win.request_redraw();
            }
            Event::UserEvent(AppEvent::ToggleVisible) => {
                match &phase {
                    IslandPhase::Idle => {
                        phase = IslandPhase::Hovered;
                        win.set_visible(true);
                        unsafe {
                            set_clickthrough(hwnd, false);
                        }
                    }
                    _ => {
                        phase = IslandPhase::Idle;
                        win.set_visible(false);
                    }
                }
                win.request_redraw();
            }
            Event::UserEvent(AppEvent::OpenSettings) => {
                settings_state.open = true;
                phase = IslandPhase::Hovered;
                win.set_visible(true);
                unsafe {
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
                if matches!(phase, IslandPhase::Idle) && spring_alpha.is_settled(0.0) {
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
                        let changed = settings::render_settings(ctx, &mut settings_state);
                        if changed {
                            *cfg.lock() = settings_state.cfg.clone();
                            if let Err(e) = config::save(&cfg.lock()) {
                                warn!("Save config: {e:#}");
                            }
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
                let island_w = size.width as f32;
                let island_h = size.height as f32;

                let uniforms = GlassUniforms {
                    island_rect: [0.0, 0.0, 1.0, 1.0],
                    corner_radius: 0.5,
                    blur_strength: 12.0,
                    refraction_mag: 0.015,
                    _pad0: 0.0,
                    cursor_pos: get_cursor_pos_normalised(hwnd, island_w, island_h),
                    _pad1: [0.0, 0.0],
                    tint_color: if island_state.dark_mode {
                        [0.05, 0.05, 0.08, 0.72]
                    } else {
                        [0.95, 0.95, 0.98, 0.65]
                    },
                    dark_mode: if island_state.dark_mode { 1.0 } else { 0.0 },
                    expand_t: spring_expand.x,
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
                if !demo_mode {
                    let in_zone = hover::cursor_in_zone(&zone);
                    if in_zone {
                        if !matches!(phase, IslandPhase::Hovered) {
                            info!("HoverEntered — showing island (polled)");
                            phase = IslandPhase::Hovered;
                            win.set_visible(true);
                            unsafe {
                                set_clickthrough(hwnd, false);
                            }
                            win.request_redraw();
                        }
                    } else if matches!(phase, IslandPhase::Hovered) {
                        let delay = cfg.lock().timing.hide_delay_ms;
                        phase = IslandPhase::Hiding {
                            until: now + Duration::from_millis(delay),
                        };
                        unsafe {
                            set_clickthrough(hwnd, true);
                        }
                    }
                }

                // ── State machine transitions ──────────────────────────────
                match &phase.clone() {
                    IslandPhase::Hiding { until } if now >= *until => {
                        phase = IslandPhase::Idle;
                    }
                    IslandPhase::Notify { until } if now >= *until => {
                        let delay = cfg.lock().timing.hide_delay_ms;
                        phase = IslandPhase::Hiding {
                            until: now + Duration::from_millis(delay),
                        };
                    }
                    _ => {}
                }

                // ── Spring integration (dt = 16 ms fixed) ─────────────────
                let dt = 0.016_f32;
                let target = if phase.is_visible() { 1.0_f32 } else { 0.0 };
                spring_expand.step(target, dt);
                spring_alpha.step(target, dt);
                island_state.expand_t = spring_expand.x;

                // Hide window once spring has fully faded
                if matches!(phase, IslandPhase::Idle) && spring_alpha.is_settled(0.0) {
                    win.set_visible(false);
                }

                if !initial_render_done || phase.is_visible() || !spring_alpha.is_settled(0.0) {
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
