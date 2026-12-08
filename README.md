# Isla

A macOS-style Dynamic Island overlay for Windows 10 and 11, built with Rust, wgpu, and egui.

---

## Screenshots

> _Screenshots will be added in a future release._

---

## Features

### Working

| Feature | Status | Notes |
|---|---|---|
| Liquid Glass overlay | Stable | Three levels: Performance (tint), Basic (DWM acrylic), High (screen capture) |
| Spring animations | Stable | Independent springs for width, height, alpha |
| Hover expand / auto-hide | Stable | Hysteresis zone prevents flicker while cursor is inside pill |
| Media (SMTC) | Stable | Subscribes to `PlaybackInfoChanged`; never shows stale play state |
| Volume (WASAPI) | Stable | System default output device |
| Microphone (WASAPI) | Stable | Mute state of default capture device |
| System battery | Stable | Laptop battery via Windows Power API |
| Brightness | Stable | DDC/CI only — requires a compatible external monitor |
| Timer / Pomodoro | Stable | 25-min Pomodoro preset; custom durations via config |
| Clipboard | Stable | Most recent clipboard text, truncated |
| System stats | Stable | CPU %, RAM %, net kB/s (GetIfTable2) |
| Do Not Disturb | Stable | Reads Windows Focus Assist state |
| Calendar | Stable | Current date and time widget |
| Color picker | Stable | Pixel color sampled under cursor |
| App launcher | Stable | Recent apps from shell recent items |
| Peripheral battery | Stable | Logitech wireless via HID++ 2.0 (Unifying / Bolt / Lightspeed receivers) |
| Settings window | Stable | Sidebar nav, card groups, iOS-style toggles |
| Config hot-reload | Stable | Watches `%APPDATA%\Isla\config.toml` |
| Autostart | Stable | HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run |
| Single-instance guard | Stable | Named mutex |

### Not yet implemented

| Feature | Config flag | Notes |
|---|---|---|
| File tray | `file_tray` | Planned |
| Screen capture shortcut | `screen_capture` | Planned |
| Native OSD suppress | `native_osd_hide` | Suppress Windows volume/brightness overlay |
| Keyboard indicator | `keyboard_indicator` | Caps Lock / Num Lock LED state |

---

## Requirements

| Requirement | Minimum | Notes |
|---|---|---|
| Windows | 10 v1903 (19H1) | Win11 22H2+ recommended for best glass |
| Windows (High glass) | 11 22H2+ | `Graphics.Capture` API required |
| Rust (stable) | 1.75 | |
| VS Build Tools | 2022 (v143) | MSVC + Windows 11 SDK |
| Monitor (Brightness) | DDC/CI | Not all monitors support DDC/CI |
| Peripheral (HID++) | Logitech receiver | Unifying, Bolt, or Lightspeed USB receiver |

---

## Known limitations

- **G HUB / Logi Options+**: these apps hold the Logitech receiver with exclusive access, blocking Isla from reading battery levels. Quit G HUB before launching Isla. Settings > Peripherals shows an amber "Blocked" badge when this is detected.
- **Redragon 2.4 GHz**: proprietary wireless protocol, not publicly documented. Battery level unavailable.
- **Brightness on laptops**: the `BrightnessModule` uses DDC/CI (`SetVCPFeature`), which typically does not work on internal laptop panels. External monitors with DDC/CI support work correctly.
- **High glass level**: requires Windows.Graphics.Capture (Win11 22H2+). Falls back to Basic on older systems.
- **WH_MOUSE_LL hook**: some security software (EDR, antivirus) suppresses low-level mouse hooks. Isla falls back to `GetCursorPos` polling at ~125 Hz.

---

## Build

```powershell
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools

git clone https://github.com/Edgard007/isla.git
cd isla
cargo build --release
.\target\release\isla.exe
```

Demo mode (no Windows APIs required):

```powershell
.\target\release\isla.exe --demo
```

The binary writes its default config on first run: `%APPDATA%\Isla\config.toml`

---

## Architecture

```
isla/
  src/
    main.rs         -- event loop, control flow, app state
    config/         -- IslandConfig, hot-reload watcher
    window/         -- WS_EX_LAYERED overlay, PersistenceRect, hysteresis
    hover/          -- cursor polling + WH_MOUSE_LL hook
    render/         -- wgpu Renderer, GlassPipeline, WGSL shader
    ui/             -- egui island view, design tokens
    modules/        -- IslandModule trait + all module implementations
    settings/       -- settings panel (sidebar, cards, toggles)
    spring/         -- spring physics for animations
  docs/
    RULES.md        -- mandatory development rules
    qa/             -- QA gate reports
```

---

## Gitflow

```
main       -- releases only; each release tagged vX.Y.Z
develop    -- integration branch

feature/<id>-<desc>   -- from develop; merged back with --no-ff
bugfix/<id>-<desc>    -- from develop; merged back with --no-ff
release/vX.Y.Z        -- from develop; merged to main + develop
hotfix/vX.Y.Z         -- from main;    merged to main + develop
```

Commits follow [Conventional Commits](https://www.conventionalcommits.org/):
`type(scope): description` in English, imperative mood, 72-char subject line.

---

## CHANGELOG

### v0.2.0

**Bugs fixed**

- **Media stale state** (bugfix/9): Subscribing to `PlaybackInfoChanged` per GSMTC session ensures the island never shows "playing" after music is paused or the last app closes. Added `MediaCleared` event to clear the widget when no session is active.
- **Island hiding while in use** (bugfix/10): Separated the narrow activation strip (300x6 logical px) from the stay-open zone (expanded pill physical bounds + 16 px margin). `hide_delay_ms` raised 400 ms -> 700 ms. Click-through (`WS_EX_TRANSPARENT`) is now deferred until the alpha spring settles to zero.
- **Peripheral battery blocked** (bugfix/12): `scan_all()` runs at startup and stores per-device HID verdicts. Settings > Peripherals shows a "HID Diagnosis" card explaining blocked receivers, non-HID++ interfaces, and unsupported vendors (e.g. Redragon).

**Features added**

- **Settings redesign** (feature/11): Sidebar navigation (General / Appearance / Modules / Peripherals / Advanced / About), card-grouped content, iOS-style animated toggles with spring physics, design tokens from `theme.rs`.
- **Module audit** (feature/13): Network stats via `GetIfTable2` (kB/s, summed across non-loopback interfaces). Dead config flags (`file_tray`, `screen_capture`) now shown as "Not yet implemented" in Settings > Modules. Clipboard snippet, color-picker hex, and launcher app chips now visible in the expanded island.

### v0.1.0

Initial release: overlay window, Liquid Glass shader, Media / Volume / Microphone modules, spring animations, settings panel foundation.

---

## Roadmap

- [x] Phase 1 — Overlay, Liquid Glass, Media/Volume/Mic
- [x] Phase 2 — Spring animations, explicit state machine
- [x] Phase 3 — Brightness, Timer, Clipboard, Battery, Stats, Settings redesign, Peripheral battery
- [x] Phase 4 — Launcher, DND, Calendar, Color picker, Net stats, Module audit
- [ ] Phase 5 — File tray, Screen capture, Native OSD suppress, Keyboard indicator
- [ ] Phase 6 — Installer, auto-update, MSI/MSIX package

---

## License

[MIT](LICENSE) — Copyright (c) 2024 Edgardo Palacios
