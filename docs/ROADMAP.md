# Isla — Project Roadmap

Each phase is a self-contained delivery that must pass the full QA gate
(fmt, clippy -D warnings, tests, release build, cargo doc) before merging
to `develop`.

---

## Phase 1 — Foundation `[DONE]`

**Branch:** `feature/1-peripheral-battery` → merged to `develop`

| Item | Status |
|---|---|
| Overlay window (WS_EX_LAYERED, transparent, always-on-top) | done |
| wgpu Liquid Glass renderer (glass.wgsl, GlassPipeline) | done |
| egui compositor pass | done |
| Hover detection (GetCursorPos + WH_MOUSE_LL) | done |
| Media module (SMTC) | done |
| Volume module (WASAPI) | done |
| Microphone module (WASAPI) | done |
| Config system with hot-reload | done |
| Single-instance guard | done |
| Autostart via registry | done |
| CPU fix: ControlFlow::WaitUntil when hidden | done |
| Peripheral battery module (HID++ 2.0, Logitech) | done |

---

## Phase 2 — UI Redesign `[DONE]`

**Branch:** `feature/3-ui-redesign` → merged to `develop`

| Item | Status |
|---|---|
| `spring.rs` — critically-damped spring physics (omega0, zeta, dt) | done |
| `theme.rs` — design tokens (radii, spacing, colors) | done |
| Explicit island state machine (Idle / Hovered / Notify / Hiding) | done |
| Dynamic Island-style pill morph (compact vs expanded via spring_expand) | done |
| Liquid Glass material (tint, refraction, specular, shimmer) | done |
| `--demo` flag for screenshot-friendly demo mode | done |

---

## Phase 3 — More Modules `[DONE]`

**Branch:** `feature/4-modules-p3` → merged to `develop`

| Item | Status |
|---|---|
| Brightness module (DDC/CI via GetMonitorBrightness) | done |
| Timer / Pomodoro module (OnceLock command channel) | done |
| Clipboard history module (GetClipboardSequenceNumber) | done |
| System battery module (GetSystemPowerStatus) | done |
| System stats module (GetSystemTimes delta, GlobalMemoryStatusEx) | done |

---

## Phase 4 — Advanced Modules `[DONE]`

**Branch:** `feature/5-modules-p4` → merged to `develop`

| Item | Status |
|---|---|
| Calendar module (GetLocalTime, 30 s poll) | done |
| Color picker (GetPixel cursor sampling, 100 ms) | done |
| Do-not-disturb toggle (SHQueryUserNotificationState + ms-settings deep-link) | done |
| Launcher (Recent folder .lnk scan, ShellExecuteW) | done |

---

## Phase 5 — High Glass & Settings `[DONE]`

**Branch:** `feature/6-high-glass` → merged to `develop`

| Item | Status |
|---|---|
| High glass level: GDI BitBlt screen capture behind island | done |
| CPU box-blur pass for blur texture | done |
| GlassPipeline::set_textures() / clear_textures() | done |
| Renderer::upload_capture() / clear_capture() | done |
| Full settings window (capture FPS, animation timings, all modules) | done |

---

## Phase 6 — Distribution `[DONE]`

**Branch:** `feature/7-distribution` → merged to `develop`

| Item | Status |
|---|---|
| `install/isla.nsi`: NSIS 3.x installer (Program Files, Start Menu, uninstall) | done |
| System tray icon (Shell_NotifyIconW, message-only HWND thread) | done |
| Tray context menu: Show/Hide, Settings, Check for Updates, Quit | done |
| Auto-update: GitHub Releases API check + download-and-launch | done |

---

## QA Gate (all phases)

Before merging any feature branch to `develop`:

1. `cargo fmt --all --check` — zero diffs
2. `cargo clippy --all-targets --all-features -- -D warnings` — zero errors
3. `cargo test --all-features` — all tests pass
4. `cargo build --release` — clean build
5. `cargo doc --no-deps` — no errors
6. RULES.md review — no violations
7. Manual smoke test on target machine (when applicable)
