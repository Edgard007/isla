# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- `MediaState::app_name`: source application name read from `SourceAppUserModelId` and
  parsed into a short display label (e.g. "Spotify", "Chrome"); shown as "App · Artist"
  in the expanded media section subtitle row.
- Volume percentage label next to the volume icon in the compact pill view.
- Click-to-expand media player: clicking the waveform bars or track title in the compact
  pill opens the expanded media player; clicking again collapses it. The island no longer
  auto-expands on hover, so mute and settings buttons are always reachable from compact.

### Changed
- `EXPANDED_HEIGHT` increased from 180 to 200 px and `CANVAS_H` from 200 to 220 px so
  all three expanded sections (media, volume/mic, extras) fit without overlap.
- Icon button height reduced from 28 px to 22 px so compact-pill icons stay within the
  24 px content area and do not overflow the pill boundary.
- Expanded media section reorganised: title and "App · Artist" in the text column next to
  album art (both vertically centred); full-width progress bar placed below the art row;
  position timestamp removed in favour of the visual progress bar.

### Fixed
- Expanded island always showed the full media section (album art placeholder + disabled
  controls) even when no audio was playing, making it hard to reach mute and settings.
  The media section is now rendered only when `media.is_some()`; volume/mic and extras
  use adjusted stagger slots (0/1 instead of 4/5) so they animate in without delay.

### Fixed
- Island invisible on hover: winit resets `GWL_EXSTYLE` on every `set_visible` call, wiping
  `WS_EX_LAYERED`, `WS_EX_TOOLWINDOW`, and `WS_EX_NOACTIVATE`. `apply_overlay_styles` is now
  called after every `set_visible(true)` to re-assert the correct extended styles.
- `WS_EX_TOPMOST` could not be applied via `SetWindowLongW` (Windows restriction); fixed by
  adding a `SetWindowPos(HWND_TOPMOST)` call inside `apply_overlay_styles`.
- `RUST_LOG=isla=debug` was silently overridden by a hardcoded `add_directive("isla=info")`;
  replaced with `EnvFilter::builder().with_default_directive(...).from_env_lossy()` so the
  environment variable takes precedence.
- Old `config.toml` missing the `peripherals` field caused the entire config to be discarded;
  added `#[serde(default)]` to that field for backward-compatible deserialization.

## [Phase 8 — Dynamic Island UI Redesign] (unreleased)

### Added
- `theme.rs`: comprehensive design token set — Segoe UI Variable + MDL2 icon fonts,
  4 px spacing grid, semantic color palette, tabular number sizes, concentric radii
- `spring.rs`: `SpringConfig` named presets (EXPAND/COLLAPSE/REVEAL/BUTTON);
  `Spring::with_config()`, `Spring::retarget()` for velocity-inherited interruptions
- Three independent springs (width, height, alpha) replace the single expand_t float;
  pill dimensions computed each frame and fed into both egui layout and WGSL uniforms
- Glass shader: aspect-ratio-corrected SDF (`uv_ar = vec2(uv.x * asp, uv.y)`) so pill
  corners remain circular at all aspect ratios; near-black base (`0.012, 0.012, 0.016`)
  with subtle rim light, shimmer sweep, and specular highlight on top
- `island_aspect` uniform replaces unused `expand_t` in GlassUniforms (same byte offset)
- Dynamic `island_rect` uniform updated every frame to match current pill position/size
- Expanded-state layout: media section (album art, title/artist, playback controls,
  progress bar), volume/mic section (animated waveform, mute, level %), extras section
  (timer, battery, brightness, DND, stats, peripherals, settings)
- Content stagger: each expanded section fades in at a different `height_t` threshold
  (slots 0-3, 30 ms equivalent delay per slot)
- Animated waveform bars using `ctx.input(|i| i.time)`; idle-0 frame budget respected
  via `ctx.request_repaint()` only while playing
- Reduce-motion support: reads `SPI_GETCLIENTAREAANIMATION`; springs snap instead of
  animate when system animations are disabled
- `--demo` flag: cycles through 6 island states (compact media, compact timer, compact
  mic, expanded media, expanded volume/mic, hidden) on a 2-3 s timer loop
- Overlay canvas enlarged to 400×200 logical px; pill floats inside the transparent
  canvas; areas outside the pill are click-through via premultiplied alpha

### Changed
- Overlay window size: 300×36 → 400×200 logical px
- `spring_expand` (single spring) → three springs: `spring_width`, `spring_height`,
  `spring_alpha` with tuned configs per transition direction

### Added
- Initial project structure: overlay window, wgpu renderer, Liquid Glass shader
- Activation zone: cursor polling via GetCursorPos, 125 Hz idle loop
- Modules: Media (SMTC), Volume (WASAPI), Microphone (WASAPI)
- Config system with hot-reload (config.toml at %APPDATA%\Isla)
- Glass levels: Performance (flat tint), Basic (DWM acrylic), High (screen capture)
- Single-instance guard via Win32 named mutex
- Autostart support via HKCU Run registry key
- Peripheral battery module (HID++ 2.0): Logitech Unifying/Bolt/Lightspeed receivers,
  per-device battery percentage, low-battery alert at <=15%, graceful handling when
  G HUB holds exclusive access to the receiver

### Fixed
- 100% CPU usage when island was hidden: replaced unconditional ControlFlow::Poll with
  ControlFlow::WaitUntil(now + 8ms) when fully hidden

## [Phase 6 — Distribution] (unreleased)

### Added
- `tray/mod.rs`: Win32 system tray icon (Shell_NotifyIconW) with right-click context menu
  (Show/Hide Island, Settings, Check for Updates, Quit); uses a message-only HWND thread
- `updater/mod.rs`: GitHub Releases auto-update checker (ureq); version comparison via
  dot-split numeric tuples; download-and-launch installer to %TEMP%\isla-setup.exe
- `install/isla.nsi`: NSIS 3.x installer script — installs to %ProgramFiles64%\Isla,
  Start Menu + Desktop shortcuts, Add/Remove Programs entry, launches after install,
  full uninstall section including autostart cleanup
- `AppEvent::ToggleVisible`, `OpenSettings`, `CheckUpdate`, `UpdateAvailable`:
  wired from tray menu through the winit event loop

## [Phase 5 — High Glass + Full Settings] (unreleased)

### Added
- `capture/mod.rs`: GDI-based screen capture (`capture_region` via BitBlt/GetDIBits,
  BGRA → RGBA conversion) + CPU-side 3x3 box blur (`box_blur`)
- High glass level now captures the screen behind the island at the configured FPS limit
  and uploads bg + blur textures to the wgpu pipeline each frame
- `GlassPipeline::set_textures()` / `clear_textures()`: rebuild bind group with real
  captured textures or fallback; `draw()` simplified (no longer takes optional views)
- `Renderer::upload_capture()` / `clear_capture()`: upload RGBA8 frame pair and tear down
- Settings window: Capture FPS limit slider (1-60), Show/Hide animation timing sliders

## [Phase 4 — Advanced Modules] (unreleased)

### Added
- `calendar.rs`: local date/time widget (GetLocalTime, 30-second poll)
- `colorpicker.rs`: cursor pixel sampler (GetPixel via screen DC, 100 ms poll)
- `dnd.rs`: Focus Assist / DND detector (SHQueryUserNotificationState, 5-second poll);
  clicking the DND indicator opens ms-settings:quiethours
- `launcher.rs`: recent apps list from %APPDATA%\Microsoft\Windows\Recent (.lnk files,
  sorted by mtime, top 5); clicking an entry launches via ShellExecuteW
- Island UI: calendar date/time line, color picker hex swatch, DND indicator with
  settings deep-link, launcher recent-apps clickable list (expanded)
- `IslandAction::ToggleDnd` and `IslandAction::LaunchApp(String)` wired through handle_actions

## [Phase 3 — More Modules] (unreleased)

### Added
- `battery.rs`: system battery module (GetSystemPowerStatus), low-battery alert at <=20%
- `timer.rs`: Pomodoro/countdown timer with start (25 min work / 5 min break) and stop
- `clipboard.rs`: clipboard text watcher via GetClipboardSequenceNumber polling
- `stats.rs`: CPU % (GetSystemTimes delta) + RAM % (GlobalMemoryStatusEx), 2-second poll
- `brightness.rs`: monitor brightness via DDC/CI (GetMonitorBrightness), graceful fallback
- Island UI: timer countdown, battery indicator, stats (expanded), brightness slider (expanded),
  clipboard preview (expanded), Pomodoro/break start buttons

## [Phase 2 — UI Redesign] (unreleased)

### Added
- `spring.rs`: critically-damped spring integrator (semi-implicit Euler, omega0/zeta params)
- `theme.rs`: centralised design tokens (Tokens struct with typography, spacing, accent, rounding)
- Explicit `IslandPhase` state machine (Idle/Hovered/Notify/Hiding) replacing ad-hoc bool flags
- Spring physics for expand and alpha animations instead of linear easing
- `--demo` flag: launches with fake media/volume data, island immediately visible

[Unreleased]: https://github.com/Edgard007/isla/compare/HEAD...HEAD
