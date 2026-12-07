# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
