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

## Phase 2 — UI Redesign `[PENDING]`

**Branch:** `feature/3-ui-redesign`

| Item | Status |
|---|---|
| `spring.rs` — critically-damped spring physics (ω₀, ζ, dt) | pending |
| `theme.rs` — design tokens (radii, spacing, colors, durations) | pending |
| Explicit island state machine (Idle → Hover → Expanded → Notify) | pending |
| Dynamic Island-style pill morph (compact ↔ expanded) | pending |
| Liquid Glass material refinements (tint, refraction tuning) | pending |
| Motion choreography: stagger modules in/out | pending |
| `--demo` flag for screenshot-friendly demo mode | pending |
| Update README screenshots | pending |

---

## Phase 3 — More Modules `[PENDING]`

**Branch:** `feature/4-modules-p3`

| Item | Status |
|---|---|
| Brightness module (WMI/Monitor DDC) | pending |
| Timer / Pomodoro module | pending |
| Clipboard history module | pending |
| System battery module (GetSystemPowerStatus) | pending |
| System stats module (CPU %, RAM %) | pending |

---

## Phase 4 — Advanced Modules `[PENDING]`

**Branch:** `feature/5-modules-p4`

| Item | Status |
|---|---|
| File tray (drag-to-stash) | pending |
| Launcher (run recent apps) | pending |
| Do-not-disturb toggle (Focus Assist) | pending |
| Calendar quick-view | pending |
| Color picker | pending |

---

## Phase 5 — High Glass & Settings `[PENDING]`

**Branch:** `feature/6-high-glass`

| Item | Status |
|---|---|
| High glass level (Windows.Graphics.Capture screen capture) | pending |
| Full settings window (all config options exposed) | pending |
| Per-module settings panels | pending |

---

## Phase 6 — Distribution `[PENDING]`

**Branch:** `feature/7-distribution`

| Item | Status |
|---|---|
| NSIS or WiX installer | pending |
| System tray icon (show/hide, quit, settings) | pending |
| Auto-update (GitHub Releases JSON feed) | pending |
| Signed binary (self-signed for now) | pending |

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
