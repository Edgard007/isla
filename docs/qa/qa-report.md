# QA Report — Isla v0.2.0

## Gate results

| Check | Command | Result |
|---|---|---|
| Format | `cargo fmt --all -- --check` | PASS |
| Lint | `cargo clippy --all-targets --all-features -- -D warnings` | PASS |
| Tests | `cargo test --all-features` | PASS — 46 passed, 0 failed |
| Release build | `cargo build --release` | PASS |
| Docs | `cargo doc --no-deps` | PASS (3 HTML-tag warnings, non-blocking) |

## Branch summary

| Branch | Type | Root cause | Solution | Tests |
|---|---|---|---|---|
| bugfix/9-media-state | bug | No `PlaybackInfoChanged` subscription; stale GSMTC state | Subscribe per session; `classify_status()` pure fn; `MediaCleared` event | 7 |
| bugfix/10-hover-hysteresis | bug | Activation zone (300x6) != stay-open zone; click-through race | `PersistenceRect` with 16px margin; defer click-through until alpha=0 | 3 |
| feature/11-settings-redesign | feat | Flat settings window without structure | Sidebar nav, card groups, iOS-style toggles with spring animation | 0 (UI) |
| bugfix/12-peripheral-diagnosis | bug | HID device failure reason unknown to user | `scan_all()` at startup; HID Diagnosis card in Settings > Peripherals | 0 (integration) |
| feature/13-module-audit | feat | Net stats missing; dead config flags; modules not shown in expanded UI | GetIfTable2 net kB/s; file_tray/screen_capture -> not-implemented; clipboard/color/launcher in expanded view | 2 |

## Module matrix

| Module | Config flag | Running | Expanded island | Settings toggle | Notes |
|---|---|---|---|---|---|
| Media (SMTC) | `media` | yes | yes (full section) | yes | PlaybackInfoChanged subscribed |
| Volume (WASAPI) | `volume` | yes | yes | yes | |
| Microphone | `microphone` | yes | yes | yes | |
| System battery | `battery` | yes | yes | yes | |
| Brightness (DDC/CI) | `brightness` | yes | yes | yes | Requires DDC/CI-capable monitor |
| Timer / Pomodoro | `timer` | yes | yes | yes | |
| Clipboard | `clipboard` | yes | yes | yes | Snippet in expanded view |
| System stats | `system` | yes | yes | yes | CPU + RAM + net kB/s |
| Peripheral battery | `peripherals` | yes | yes | yes | HID++ 2.0, Logitech receivers |
| Do Not Disturb | `do_not_disturb` | yes | yes (toggle btn) | yes | |
| Calendar | `calendar` | yes | yes | yes (optional) | |
| Color picker | `color_picker` | yes | yes (hex value) | yes (optional) | |
| App launcher | `launcher` | yes | yes (chip list) | yes | |
| File tray | `file_tray` | no | no | no (not-implemented) | Planned |
| Screen capture | `screen_capture` | no | no | no (not-implemented) | Planned |
| Native OSD hide | `native_osd_hide` | no | no | no (not-implemented) | Planned |
| Keyboard indicator | `keyboard_indicator` | no | no | no (not-implemented) | Planned |

## Peripheral device answers

**Logitech (Unifying / Bolt / Lightspeed receivers)**
- Supported via HID++ 2.0, features 0x1004 (IUnifiedBattery) or 0x1000 (IBattery).
- If G HUB or Logi Options+ is running: receiver is exclusively held; Isla shows "Blocked — G HUB or Logi Options+ has exclusive access" in Settings > Peripherals > HID Diagnosis.
- Fix: quit G HUB / Logi Options+ before launching Isla, or use a secondary receiver.

**Redragon 2.4 GHz**
- Not supported. Redragon uses a proprietary wireless protocol that is not publicly documented.
- Battery level is not available via HID standard reports (no HID++ usage page).
- Settings > Peripherals > HID Diagnosis shows an explanatory note.

## Manual verification items (not automated)

- [ ] Island appears on cursor entering top activation zone (300x6 logical px)
- [ ] Island stays open when cursor is inside expanded pill + 16px margin
- [ ] Island collapses only after leaving the stay-open zone AND hide_delay_ms (700ms) elapses
- [ ] Click-through (`WS_EX_TRANSPARENT`) is NOT set while island is expanded
- [ ] Media module shows correct play/pause state; waveform animates only while playing
- [ ] Settings sidebar navigation works for all 6 sections
- [ ] HID Diagnosis card populates correctly in Settings > Peripherals
- [ ] Net stats (kB/s) update every 2 seconds in expanded island
