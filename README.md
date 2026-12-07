# Isla

A macOS-style Dynamic Island overlay for Windows 10 and 11, built with Rust, wgpu, and egui.

---

## Screenshots

> _Placeholder — screenshots will be added after the UI redesign._

---

## Features

- Pill-shaped overlay anchored to the top-centre of any monitor.
- Liquid Glass material: Blinn-Phong specular, edge refraction, shimmer.
- Three glass levels: Performance (flat tint), Basic (DWM acrylic), High (screen capture).
- Modules: Media (SMTC), Volume (WASAPI), Microphone (WASAPI). More planned.
- Hover to expand; hides automatically after a configurable delay.
- Config hot-reload from `%APPDATA%\Isla\config.toml`.
- Single-instance guard; optional autostart via registry.
- Respects the display refresh rate; idle CPU near zero.

---

## Requirements

| Requirement | Version |
|---|---|
| Windows | 10 version 1903+ or 11 |
| Rust (stable) | 1.75+ |
| Visual Studio Build Tools | 2022 (MSVC v143 + Windows 11 SDK) |

---

## Build

```powershell
# Install Rust
winget install Rustlang.Rustup

# Install VS Build Tools (MSVC + Windows SDK)
winget install Microsoft.VisualStudio.2022.BuildTools

# Clone and build
git clone https://github.com/Edgard007/isla.git
cd isla
cargo build --release

# Run
.\target\release\isla.exe
```

The binary writes its default config on first run:
`%APPDATA%\Isla\config.toml`

---

## Architecture

```
isla/
  src/
    main.rs         -- event loop, control flow, app state
    config/         -- IslandConfig, hot-reload watcher
    window/         -- WS_EX_LAYERED overlay, activation rect
    hover/          -- cursor polling + WH_MOUSE_LL hook
    render/         -- wgpu Renderer, GlassPipeline, WGSL shader
    ui/             -- egui island view, design tokens
    modules/        -- Media, Volume, Microphone (trait IslandModule)
    settings/       -- settings panel
  docs/
    RULES.md        -- mandatory development rules
```

**Rendering pipeline**

1. `wgpu` renders the glass material (clear-to-transparent → glass pass).
2. `egui-wgpu` composites the UI on top (load → blend).
3. `WS_EX_LAYERED` + `CompositeAlphaMode::PreMultiplied` provides per-pixel
   transparency without a chroma key.

**Hover detection**

`GetCursorPos` polled at ~125 Hz in `AboutToWait` when the island is hidden
(`ControlFlow::WaitUntil`). A `WH_MOUSE_LL` hook runs in parallel as a
secondary path, though some security software suppresses it.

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

## Roadmap

- [x] Phase 1 — Overlay window, Liquid Glass shader, Media/Volume/Mic modules
- [ ] Phase 2 — Spring animations, explicit state machine, UI redesign
- [ ] Phase 3 — Brightness, Timer/Pomodoro, Clipboard, Battery, System stats
- [ ] Phase 4 — File tray, Launcher, Do-not-disturb, Calendar, Color picker
- [ ] Phase 5 — High glass level (Windows.Graphics.Capture), Settings window
- [ ] Phase 6 — Installer, auto-update, system tray

---

## Developed with AI

Isla is built with **vibe coding**: the architecture, requirements, and every
technical decision are directed by the author; AI tooling (Claude) acts as a
productivity accelerator, much like a compiler or a linter.

The code produced through this process is held to strict engineering standards:
SOLID principles, Clean Code, idiomatic Rust, `cargo clippy -- -D warnings`,
unit and integration tests, and human review of every change. The goal is to
demonstrate that AI-assisted development, under disciplined human direction,
can produce maintainable, performant, production-quality software.

---

## License

[MIT](LICENSE) — Copyright (c) 2024 Edgardo Palacios
