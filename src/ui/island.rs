use super::DesignTokens;
use crate::modules::{
    battery::BatteryState,
    brightness::BrightnessState,
    calendar::CalendarState,
    clipboard::ClipboardState,
    colorpicker::ColorState,
    dnd::DndState,
    launcher::LauncherState,
    media::MediaState,
    microphone::MicState,
    peripheral::{BatteryInfo, PeripheralDevice, LOW_BATTERY_THRESHOLD},
    stats::StatsState,
    timer::TimerState,
    volume::VolumeState,
};
use egui::{
    Align, Color32, FontFamily, FontId, Layout, Pos2, Rect, Response, RichText, Rounding, Sense,
    Stroke, Ui, Vec2,
};

// Segoe MDL2 Assets codepoints. The font is added as a proportional fallback
// in main.rs, so these render as icons when MDL2 is available.
const ICO_PLAY: &str = "\u{E768}";
const ICO_PAUSE: &str = "\u{E769}";
const ICO_NEXT: &str = "\u{E893}";
const ICO_PREV: &str = "\u{E892}";
const ICO_VOL_MUTE: &str = "\u{E74F}";
const ICO_VOL_LOW: &str = "\u{E993}";
const ICO_VOL_MED: &str = "\u{E994}";
const ICO_VOL_HIGH: &str = "\u{E995}";
const ICO_MIC: &str = "\u{E720}";
const ICO_MIC_OFF: &str = "\u{E7ED}";
const ICO_SETTINGS: &str = "\u{E713}";
const ICO_BATT_FULL: &str = "\u{E83F}";
const ICO_CHARGING: &str = "\u{E83E}";
const ICO_TIMER: &str = "\u{E916}";
const ICO_DND: &str = "\u{E708}";
const ICO_BRIGHTNESS: &str = "\u{E706}";
const ICO_MUSIC: &str = "\u{E8D6}";

/// Full island UI state; updated from module events by main.rs.
#[derive(Default, Clone)]
pub struct IslandUiState {
    pub media: Option<MediaState>,
    pub volume: Option<VolumeState>,
    pub mic: Option<MicState>,
    pub peripherals: Vec<PeripheralDevice>,
    pub battery: Option<BatteryState>,
    pub stats: Option<StatsState>,
    pub timer: Option<TimerState>,
    pub clipboard: Option<ClipboardState>,
    pub brightness: Option<BrightnessState>,
    pub calendar: Option<CalendarState>,
    pub color: Option<ColorState>,
    pub dnd: Option<DndState>,
    pub launcher: Option<LauncherState>,

    // Spring animation values — set each frame by main.rs.
    pub width_t: f32,       // 0 = compact width, 1 = expanded width
    pub height_t: f32,      // 0 = compact height, 1 = expanded height
    pub alpha_t: f32,       // 0 = hidden, 1 = visible
    pub content_alpha: f32, // 0-1, delayed behind height_t for stagger

    // Pill dimensions in egui logical coords — computed in main.rs.
    pub pill_w: f32,
    pub pill_h: f32,
    pub pill_x: f32,

    // Kept for minimal backward compat (equals height_t).
    pub expand_t: f32,

    pub dark_mode: bool,
    pub reduce_motion: bool,

    // Thumbnail texture managed inside render_island to avoid cross-thread issues.
    pub thumbnail_handle: Option<egui::TextureHandle>,
    pub thumbnail_title: String,

    /// True while the user has manually opened the expanded media player via click.
    /// Height spring only targets 1.0 when this is set; resets on cursor leave.
    pub manual_expand: bool,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum IslandAction {
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    ToggleMute,
    ToggleMic,
    SetVolume(f32),
    SetBrightness(f32),
    TimerStart { secs: u64, label: String },
    TimerStop,
    ToggleDnd,
    LaunchApp(String),
    OpenSettings,
    ToggleExpand,
}

/// Entry point called each frame from the egui CentralPanel.
pub fn render_island(ui: &mut Ui, state: &mut IslandUiState) -> Vec<IslandAction> {
    let tokens = if state.dark_mode {
        DesignTokens::dark()
    } else {
        DesignTokens::light()
    };
    let mut actions = Vec::new();

    ui.visuals_mut().window_fill = Color32::TRANSPARENT;
    ui.visuals_mut().panel_fill = Color32::TRANSPARENT;

    let alpha = (state.alpha_t.clamp(0.0, 1.0) * 255.0) as u8;
    if alpha == 0 || state.pill_w < 4.0 || state.pill_h < 4.0 {
        return actions;
    }

    // Refresh album art texture when the track changes.
    update_thumbnail(ui, state);

    let pill_rect = Rect::from_min_size(
        Pos2::new(state.pill_x, crate::theme::TOP_MARGIN),
        Vec2::new(state.pill_w, state.pill_h),
    );

    // The glass shader already drew the pill background.
    // We only draw the UI content; transparent areas remain see-through.

    // Thin border glow painted by egui so it appears above egui content.
    ui.painter().rect_stroke(
        pill_rect,
        Rounding::same(pill_radius(state.height_t)),
        Stroke::new(1.0_f32, Color32::from_white_alpha(tokens.border_alpha)),
    );

    // Content area with horizontal + vertical padding.
    let pad_h = tokens.sp3;
    let pad_v = if state.height_t > 0.5 {
        tokens.sp4
    } else {
        6.0
    };
    let content_rect = pill_rect.shrink2(Vec2::new(pad_h, pad_v));

    if state.height_t < 0.45 {
        ui.allocate_ui_at_rect(content_rect, |ui| {
            render_compact(ui, state, &tokens, &mut actions, alpha);
        });
    } else {
        // Expanded fade-in; compact content fades out.
        let compact_a = fade_out(state.height_t, 0.45, 0.6, alpha);
        let expand_a = fade_in(state.height_t, 0.55, 0.85, alpha);

        if compact_a > 0 {
            ui.allocate_ui_at_rect(content_rect, |ui| {
                render_compact(ui, state, &tokens, &mut actions, compact_a);
            });
        }
        if expand_a > 0 {
            ui.allocate_ui_at_rect(content_rect, |ui| {
                render_expanded(ui, state, &tokens, &mut actions, expand_a);
            });
        }
    }

    actions
}

fn render_compact(
    ui: &mut Ui,
    state: &IslandUiState,
    t: &DesignTokens,
    actions: &mut Vec<IslandAction>,
    alpha: u8,
) {
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(crate::theme::COMPACT_HEIGHT - 12.0);
        render_compact_left(ui, state, t, actions, alpha);
        // flexible center void (the "notch")
        ui.allocate_space(Vec2::new(
            ui.available_width() - compact_right_width(state, t),
            0.0,
        ));
        render_compact_right(ui, state, t, actions, alpha);
    });
}

fn render_compact_left(
    ui: &mut Ui,
    state: &IslandUiState,
    t: &DesignTokens,
    actions: &mut Vec<IslandAction>,
    alpha: u8,
) {
    if let Some(media) = &state.media {
        // Animated while playing; static bars shown while paused.
        let bar_color = if media.is_playing {
            t.color_accent
        } else {
            t.text_tertiary
        };
        // Clicking the waveform bars or track title opens the media player.
        if waveform_bars(ui, media.is_playing, bar_color, alpha, 4) {
            actions.push(IslandAction::ToggleExpand);
        }
        ui.add_space(t.sp1);

        // Track title — single line, truncated; also clickable to expand.
        let title = truncate(&media.title, 18);
        let title_resp = ui.add(
            egui::Label::new(
                RichText::new(&title)
                    .font(FontId::new(t.font_body, FontFamily::Proportional))
                    .color(apply_alpha(t.text_primary, alpha)),
            )
            .sense(Sense::click()),
        );
        if title_resp.clicked() {
            actions.push(IslandAction::ToggleExpand);
        }
    } else if let Some(timer) = &state.timer {
        if timer.running {
            let mins = timer.remaining_secs / 60;
            let secs = timer.remaining_secs % 60;
            ui.label(
                RichText::new(format!("{mins}:{secs:02}"))
                    .font(FontId::new(t.font_body, FontFamily::Monospace))
                    .color(apply_alpha(t.color_warning, alpha)),
            );
        }
    } else if let Some(mic) = &state.mic {
        let (ico, col) = if mic.muted {
            (ICO_MIC_OFF, t.color_low_battery)
        } else {
            (ICO_MIC, t.text_secondary)
        };
        ui.label(
            RichText::new(ico)
                .font(FontId::new(t.font_icon, FontFamily::Proportional))
                .color(apply_alpha(col, alpha)),
        );
    } else {
        // No active left content — show app name in tertiary
        ui.label(
            RichText::new("Isla")
                .font(FontId::new(t.font_body, FontFamily::Proportional))
                .color(apply_alpha(t.text_tertiary, alpha)),
        );
    }
}

fn render_compact_right(
    ui: &mut Ui,
    state: &IslandUiState,
    t: &DesignTokens,
    actions: &mut Vec<IslandAction>,
    alpha: u8,
) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        // Settings gear (always present, far right)
        if icon_btn(
            ui,
            "settings",
            ICO_SETTINGS,
            t.font_icon,
            apply_alpha(t.text_tertiary, alpha),
        )
        .clicked()
        {
            actions.push(IslandAction::OpenSettings);
        }

        // DND indicator
        if let Some(dnd) = &state.dnd {
            if dnd.active
                && icon_btn(
                    ui,
                    "dnd",
                    ICO_DND,
                    t.font_icon,
                    apply_alpha(t.color_warning, alpha),
                )
                .clicked()
            {
                actions.push(IslandAction::ToggleDnd);
            }
        }

        // Battery (only when critical)
        if let Some(batt) = &state.battery {
            if batt.present && batt.percent <= 15 && !batt.charging {
                ui.label(
                    RichText::new(format!("{ICO_BATT_FULL}{}%", batt.percent))
                        .font(FontId::new(t.font_caption, FontFamily::Proportional))
                        .color(apply_alpha(t.color_low_battery, alpha)),
                );
            }
        }

        // Volume icon + percentage
        if let Some(vol) = &state.volume {
            let ico = if vol.muted {
                ICO_VOL_MUTE
            } else {
                volume_icon(vol.level)
            };
            // RTL: % is added before icon in code → renders to its right visually.
            let pct_col = if vol.muted {
                t.text_tertiary
            } else {
                t.text_secondary
            };
            ui.label(
                RichText::new(format!("{:.0}%", vol.level * 100.0))
                    .font(FontId::new(t.font_caption, FontFamily::Monospace))
                    .color(apply_alpha(pct_col, alpha)),
            );
            if icon_btn(
                ui,
                "vol",
                ico,
                t.font_icon,
                apply_alpha(t.text_secondary, alpha),
            )
            .clicked()
            {
                actions.push(IslandAction::ToggleMute);
            }
        }
    });
}

fn compact_right_width(state: &IslandUiState, _t: &DesignTokens) -> f32 {
    // Rough estimate of right-side content width to reserve space for the void.
    let mut w = 28.0_f32; // settings icon
    if state.volume.is_some() {
        w += 28.0 + 30.0; // icon + % label
    }
    if state.dnd.as_ref().is_some_and(|d| d.active) {
        w += 28.0;
    }
    w.min(state.pill_w * 0.45)
}

fn render_expanded(
    ui: &mut Ui,
    state: &IslandUiState,
    t: &DesignTokens,
    actions: &mut Vec<IslandAction>,
    alpha: u8,
) {
    ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
        ui.set_min_width(state.pill_w - t.sp4 * 2.0);

        // Media section only appears when something is active; otherwise the
        // expanded view goes straight to volume/mic and extras so the user can
        // reach mute and settings without scrolling past a media placeholder.
        let has_media = state.media.is_some();
        let vol_slot = if has_media { 4 } else { 0 };
        let ext_slot = if has_media { 5 } else { 1 };

        if has_media {
            section_media(ui, state, t, actions, alpha);
        }

        if state.volume.is_some() || state.mic.is_some() {
            if has_media {
                ui.add_space(t.sp2);
            }
            section_volume_mic(ui, state, t, actions, alpha, vol_slot);
        }

        let has_extras = state.timer.is_some()
            || state.battery.is_some()
            || state.stats.is_some()
            || state.brightness.is_some()
            || state.clipboard.is_some()
            || state.calendar.is_some()
            || state.dnd.is_some()
            || state.color.is_some()
            || state
                .launcher
                .as_ref()
                .is_some_and(|l| !l.entries.is_empty())
            || !state.peripherals.is_empty();

        if has_extras {
            ui.add_space(t.sp2);
            section_extras(ui, state, t, actions, alpha, ext_slot);
        }
    });
}

fn section_media(
    ui: &mut Ui,
    state: &IslandUiState,
    t: &DesignTokens,
    actions: &mut Vec<IslandAction>,
    alpha: u8,
) {
    let enter_a = fade_in(state.height_t, 0.55, 0.85, alpha);

    // ── Art + text row (vertically centred relative to each other) ────────
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        let art_size = Vec2::splat(48.0);
        let (art_rect, _) = ui.allocate_exact_size(art_size, Sense::hover());

        if ui.is_rect_visible(art_rect) {
            if let Some(tex) = &state.thumbnail_handle {
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                ui.painter()
                    .image(tex.id(), art_rect, uv, Color32::from_white_alpha(enter_a));
            } else {
                let col =
                    Color32::from_rgba_unmultiplied(30, 30, 40, (enter_a as u16 * 200 / 255) as u8);
                ui.painter().rect_filled(art_rect, Rounding::same(8.0), col);
                let ico_col = apply_alpha(t.text_tertiary, enter_a);
                let font = FontId::new(t.font_icon_lg, FontFamily::Proportional);
                let galley = ui
                    .ctx()
                    .fonts(|f| f.layout_no_wrap(ICO_MUSIC.to_owned(), font, ico_col));
                let g_size = galley.size();
                ui.painter()
                    .galley(art_rect.center() - g_size * 0.5, galley, ico_col);
            }
        }

        ui.add_space(t.sp3);

        // Title and "App · Artist" subtitle only — keeps the column ≤ 48 px tall.
        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
            if let Some(media) = &state.media {
                let title = truncate(&media.title, 28);
                // Merge app name and artist so the column stays compact.
                let subtitle = match (media.app_name.is_empty(), media.artist.is_empty()) {
                    (false, false) => format!(
                        "{} \u{00B7} {}",
                        truncate(&media.app_name, 10),
                        truncate(&media.artist, 18)
                    ),
                    (false, true) => truncate(&media.app_name, 22),
                    _ => truncate(&media.artist, 24),
                };
                ui.label(
                    RichText::new(&title)
                        .font(FontId::new(t.font_title, FontFamily::Proportional))
                        .color(apply_alpha(
                            t.text_primary,
                            stagger(state.height_t, 0, enter_a),
                        )),
                );
                ui.label(
                    RichText::new(&subtitle)
                        .font(FontId::new(t.font_body, FontFamily::Proportional))
                        .color(apply_alpha(
                            t.text_secondary,
                            stagger(state.height_t, 1, enter_a),
                        )),
                );
            } else {
                ui.label(
                    RichText::new("No media playing")
                        .font(FontId::new(t.font_body, FontFamily::Proportional))
                        .color(apply_alpha(t.text_tertiary, enter_a)),
                );
            }
        });
    });

    // ── Progress bar (full-width, below the art+text row) ─────────────────
    if let Some(media) = &state.media {
        if media.duration_s > 0.0 {
            ui.add_space(t.sp2);
            let t_frac = (media.position_s / media.duration_s).clamp(0.0, 1.0) as f32;
            progress_bar(
                ui,
                t_frac,
                t.color_accent,
                stagger(state.height_t, 2, enter_a),
            );
        }
    }

    // ── Playback controls row (centered) ──────────────────────────────────
    ui.add_space(t.sp2);
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        let ctrl_a = stagger(state.height_t, 3, enter_a);
        let avail = ui.available_width();
        let btn_w = 36.0;
        let total_btns = btn_w * 3.0 + t.sp3 * 2.0;
        ui.add_space((avail - total_btns).max(0.0) * 0.5);

        if icon_btn_sized(
            ui,
            "prev",
            ICO_PREV,
            t.font_icon_lg,
            apply_alpha(t.text_primary, ctrl_a),
            btn_w,
        )
        .clicked()
        {
            actions.push(IslandAction::MediaPrev);
        }
        ui.add_space(t.sp3);

        let (play_ico, play_color) = if state.media.as_ref().is_some_and(|m| m.is_playing) {
            (ICO_PAUSE, apply_alpha(t.color_accent, ctrl_a))
        } else {
            (ICO_PLAY, apply_alpha(t.text_primary, ctrl_a))
        };
        if icon_btn_sized(ui, "play", play_ico, t.font_icon_lg, play_color, btn_w).clicked() {
            actions.push(IslandAction::MediaPlayPause);
        }
        ui.add_space(t.sp3);

        if icon_btn_sized(
            ui,
            "next",
            ICO_NEXT,
            t.font_icon_lg,
            apply_alpha(t.text_primary, ctrl_a),
            btn_w,
        )
        .clicked()
        {
            actions.push(IslandAction::MediaNext);
        }
    });
}

fn section_volume_mic(
    ui: &mut Ui,
    state: &IslandUiState,
    t: &DesignTokens,
    actions: &mut Vec<IslandAction>,
    alpha: u8,
    slot: usize,
) {
    let a = stagger(state.height_t, slot, alpha);

    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        if let Some(vol) = &state.volume {
            let ico = if vol.muted {
                ICO_VOL_MUTE
            } else {
                volume_icon(vol.level)
            };
            if icon_btn(
                ui,
                "vol-exp",
                ico,
                t.font_icon,
                apply_alpha(t.text_secondary, a),
            )
            .clicked()
            {
                actions.push(IslandAction::ToggleMute);
            }
            ui.add_space(t.sp2);

            // Animated waveform bars showing volume level
            let bars_a = if vol.muted { a / 2 } else { a };
            let _ = waveform_bars(ui, !vol.muted, t.color_accent, bars_a, 5);
            ui.add_space(t.sp2);

            ui.label(
                RichText::new(format!("{:.0}%", vol.level * 100.0))
                    .font(FontId::new(t.font_caption, FontFamily::Monospace))
                    .color(apply_alpha(t.text_secondary, a)),
            );
        }

        if state.volume.is_some() && state.mic.is_some() {
            ui.add_space(t.sp3);
        }

        if let Some(mic) = &state.mic {
            let (ico, col) = if mic.muted {
                (ICO_MIC_OFF, t.color_low_battery)
            } else {
                (ICO_MIC, t.text_secondary)
            };
            if icon_btn(ui, "mic-exp", ico, t.font_icon, apply_alpha(col, a)).clicked() {
                actions.push(IslandAction::ToggleMic);
            }
            if !mic.muted {
                ui.label(
                    RichText::new("LIVE")
                        .font(FontId::new(t.font_caption, FontFamily::Proportional))
                        .color(apply_alpha(t.color_success, a)),
                );
            }
        }
    });
}

fn section_extras(
    ui: &mut Ui,
    state: &IslandUiState,
    t: &DesignTokens,
    actions: &mut Vec<IslandAction>,
    alpha: u8,
    slot: usize,
) {
    let a = stagger(state.height_t, slot, alpha);

    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        // Timer
        if let Some(timer) = &state.timer {
            if timer.running {
                let mins = timer.remaining_secs / 60;
                let secs = timer.remaining_secs % 60;
                ui.label(
                    RichText::new(format!("{ICO_TIMER} {mins}:{secs:02}"))
                        .font(FontId::new(t.font_body, FontFamily::Proportional))
                        .color(apply_alpha(t.color_warning, a)),
                );
                if icon_btn(
                    ui,
                    "timer-stop",
                    "\u{E711}",
                    t.font_icon,
                    apply_alpha(t.text_secondary, a),
                )
                .clicked()
                {
                    actions.push(IslandAction::TimerStop);
                }
                ui.add_space(t.sp2);
            } else {
                if icon_btn(
                    ui,
                    "pomo",
                    ICO_TIMER,
                    t.font_icon,
                    apply_alpha(t.text_secondary, a),
                )
                .clicked()
                {
                    actions.push(IslandAction::TimerStart {
                        secs: crate::modules::timer::POMODORO_WORK_SECS,
                        label: "Pomodoro".into(),
                    });
                }
                ui.add_space(t.sp1);
            }
        }

        // System battery
        if let Some(batt) = &state.battery {
            if batt.present && batt.percent != 255 {
                let (ico, col) = if batt.charging {
                    (ICO_CHARGING, t.color_success)
                } else if batt.percent <= 20 {
                    (ICO_BATT_FULL, t.color_low_battery)
                } else {
                    (ICO_BATT_FULL, t.text_secondary)
                };
                ui.label(
                    RichText::new(format!("{ico}{}%", batt.percent))
                        .font(FontId::new(t.font_caption, FontFamily::Proportional))
                        .color(apply_alpha(col, a)),
                );
                ui.add_space(t.sp2);
            }
        }

        // Stats
        if let Some(stats) = &state.stats {
            ui.label(
                RichText::new(format!(
                    "CPU {:.0}%  RAM {:.0}%  v{:.0} ^{:.0}K",
                    stats.cpu_pct, stats.mem_pct, stats.net_rx_kbps, stats.net_tx_kbps,
                ))
                .font(FontId::new(t.font_caption, FontFamily::Proportional))
                .color(apply_alpha(t.text_tertiary, a)),
            );
            ui.add_space(t.sp2);
        }

        // Clipboard
        if let Some(clip) = &state.clipboard {
            if !clip.text.is_empty() {
                let snippet = truncate(&clip.text, 20);
                ui.label(
                    RichText::new(format!("\u{E8C8} {snippet}"))
                        .font(FontId::new(t.font_caption, FontFamily::Proportional))
                        .color(apply_alpha(t.text_tertiary, a)),
                );
                ui.add_space(t.sp2);
            }
        }

        // Color picker
        if let Some(color) = &state.color {
            ui.label(
                RichText::new(color.hex())
                    .font(FontId::new(t.font_caption, FontFamily::Monospace))
                    .color(apply_alpha(Color32::from_rgb(color.r, color.g, color.b), a)),
            );
            ui.add_space(t.sp2);
        }

        // Calendar
        if let Some(cal) = &state.calendar {
            ui.label(
                RichText::new(format!(
                    "{} {} {:02}:{:02}",
                    cal.day_name(),
                    cal.day,
                    cal.hour,
                    cal.minute
                ))
                .font(FontId::new(t.font_caption, FontFamily::Proportional))
                .color(apply_alpha(t.text_tertiary, a)),
            );
            ui.add_space(t.sp2);
        }

        // Brightness
        if let Some(brt) = &state.brightness {
            if brt.available {
                ui.label(
                    RichText::new(ICO_BRIGHTNESS)
                        .font(FontId::new(t.font_icon, FontFamily::Proportional))
                        .color(apply_alpha(t.text_secondary, a)),
                );
                ui.add_space(t.sp1);
                ui.label(
                    RichText::new(format!("{:.0}%", brt.level * 100.0))
                        .font(FontId::new(t.font_caption, FontFamily::Monospace))
                        .color(apply_alpha(t.text_tertiary, a)),
                );
                ui.add_space(t.sp2);
            }
        }

        // Launcher: recent app chips (up to 3)
        if let Some(launcher) = &state.launcher {
            for entry in launcher.entries.iter().take(3) {
                let label = truncate(&entry.name, 12);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(label)
                                .font(FontId::new(t.font_caption, FontFamily::Proportional))
                                .color(apply_alpha(t.text_secondary, a)),
                        )
                        .small()
                        .frame(false),
                    )
                    .clicked()
                {
                    actions.push(IslandAction::LaunchApp(entry.path.clone()));
                }
                ui.add_space(t.sp1);
            }
        }

        // DND
        if let Some(dnd) = &state.dnd {
            let dnd_col = if dnd.active {
                t.color_warning
            } else {
                t.text_tertiary
            };
            if icon_btn(ui, "dnd-exp", ICO_DND, t.font_icon, apply_alpha(dnd_col, a)).clicked() {
                actions.push(IslandAction::ToggleDnd);
            }
            ui.add_space(t.sp1);
        }

        // Peripheral battery
        for p in &state.peripherals {
            render_peripheral(ui, p, t, a);
            ui.add_space(t.sp1);
        }

        // Settings (far right)
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_btn(
                ui,
                "settings-exp",
                ICO_SETTINGS,
                t.font_icon,
                apply_alpha(t.text_tertiary, a),
            )
            .clicked()
            {
                actions.push(IslandAction::OpenSettings);
            }
        });
    });
}

fn render_peripheral(ui: &mut Ui, device: &PeripheralDevice, t: &DesignTokens, alpha: u8) {
    let (text, col) = match device.battery {
        BatteryInfo::Level(lvl) if lvl <= LOW_BATTERY_THRESHOLD => {
            (format!("{}%", lvl), t.color_low_battery)
        }
        BatteryInfo::Level(lvl) => (format!("{}%", lvl), t.text_tertiary),
        BatteryInfo::Unavailable | BatteryInfo::Blocked => ("--".into(), t.text_tertiary),
    };
    ui.label(
        RichText::new(format!("{} {}", device.kind.label(), text))
            .font(FontId::new(t.font_caption, FontFamily::Proportional))
            .color(apply_alpha(col, alpha)),
    );
}

fn icon_btn(ui: &mut Ui, id: &str, icon: &str, size: f32, color: Color32) -> Response {
    icon_btn_sized(ui, id, icon, size, color, size + 10.0)
}

fn icon_btn_sized(
    ui: &mut Ui,
    id: &str,
    icon: &str,
    size: f32,
    color: Color32,
    btn_w: f32,
) -> Response {
    let btn_size = Vec2::new(btn_w, (size + 6.0).max(20.0));
    let (rect, resp) = ui.allocate_exact_size(btn_size, Sense::click());

    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool(ui.id().with((id, "h")), resp.hovered());
        let press_t = ui
            .ctx()
            .animate_bool(ui.id().with((id, "p")), resp.is_pointer_button_down_on());

        // Hover background halo
        if hover_t > 0.0 {
            let bg_alpha = (hover_t * 28.0) as u8;
            ui.painter().rect_filled(
                rect.shrink(2.0),
                Rounding::same(6.0),
                Color32::from_white_alpha(bg_alpha),
            );
        }

        // Press: shift icon down-right slightly
        let offset = Vec2::splat(press_t * 0.8);
        let font = FontId::new(size, FontFamily::Proportional);
        let galley = ui
            .ctx()
            .fonts(|f| f.layout_no_wrap(icon.to_owned(), font, color));
        let g_size = galley.size();
        let pos = rect.center() - g_size * 0.5 + offset;
        ui.painter().galley(pos, galley, color);
    }

    resp
}

fn waveform_bars(ui: &mut Ui, playing: bool, color: Color32, alpha: u8, n: usize) -> bool {
    const BAR_W: f32 = 2.5;
    const BAR_GAP: f32 = 1.5;
    const MAX_H: f32 = 14.0;

    let col = apply_alpha(color, alpha);
    let total_w = n as f32 * BAR_W + (n as f32 - 1.0) * BAR_GAP;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, MAX_H), Sense::click());

    if !ui.is_rect_visible(rect) {
        return resp.clicked();
    }

    let time = ui.ctx().input(|i| i.time);
    for i in 0..n {
        let id = ui.id().with(("wav", i));
        // Target oscillates per bar; phase offset creates the stagger effect.
        let phase = i as f64 * 0.9;
        let target = if playing {
            let t = (time * 2.8 + phase).sin() * 0.35 + 0.6;
            t as f32
        } else {
            0.15
        };
        let bar_h = ui.ctx().animate_value_with_time(id, target, 0.25) * MAX_H;
        let bx = rect.min.x + i as f32 * (BAR_W + BAR_GAP);
        let bar_rect = Rect::from_min_max(
            Pos2::new(bx, rect.max.y - bar_h),
            Pos2::new(bx + BAR_W, rect.max.y),
        );
        ui.painter().rect_filled(bar_rect, Rounding::same(1.0), col);
    }

    // Keep repainting while music is playing.
    if playing {
        ui.ctx().request_repaint();
    }

    resp.clicked()
}

fn progress_bar(ui: &mut Ui, t: f32, color: Color32, alpha: u8) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 3.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let track_col = Color32::from_white_alpha((alpha as u16 * 25 / 255) as u8);
    ui.painter()
        .rect_filled(rect, Rounding::same(2.0), track_col);
    if t > 0.0 {
        let fill = Rect::from_min_size(rect.min, Vec2::new(rect.width() * t, rect.height()));
        ui.painter()
            .rect_filled(fill, Rounding::same(2.0), apply_alpha(color, alpha));
    }
}

/// Update the album-art texture when the track changes.
fn update_thumbnail(ui: &mut Ui, state: &mut IslandUiState) {
    let new_title = state
        .media
        .as_ref()
        .map(|m| m.title.clone())
        .unwrap_or_default();

    if new_title == state.thumbnail_title && state.thumbnail_handle.is_some() {
        return;
    }

    state.thumbnail_title = new_title;
    state.thumbnail_handle = None;

    if let Some(bytes) = state.media.as_ref().and_then(|m| m.thumbnail.as_ref()) {
        if bytes.len() < 2_000_000 {
            if let Ok(img) = image::load_from_memory(bytes) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let egui_img = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
                state.thumbnail_handle = Some(ui.ctx().load_texture(
                    "album-art",
                    egui_img,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
    }
}

fn pill_radius(height_t: f32) -> f32 {
    let compact_r = crate::theme::COMPACT_RADIUS;
    let expanded_r = crate::theme::EXPANDED_RADIUS;
    compact_r + (expanded_r - compact_r) * height_t.clamp(0.0, 1.0)
}

/// Alpha for an element that fades in between [start_t, end_t] of height_t.
fn fade_in(height_t: f32, start_t: f32, end_t: f32, global_alpha: u8) -> u8 {
    let a = ((height_t - start_t) / (end_t - start_t)).clamp(0.0, 1.0);
    (a * global_alpha as f32) as u8
}

/// Alpha for an element that fades out between [start_t, end_t] of height_t.
fn fade_out(height_t: f32, start_t: f32, end_t: f32, global_alpha: u8) -> u8 {
    let a = 1.0 - ((height_t - start_t) / (end_t - start_t)).clamp(0.0, 1.0);
    (a * global_alpha as f32) as u8
}

/// Stagger per element slot: element 0 appears first, later slots appear later.
fn stagger(height_t: f32, slot: usize, global_alpha: u8) -> u8 {
    let start = 0.55 + slot as f32 * 0.06;
    let end = start + 0.25;
    fade_in(height_t, start, end.min(1.0), global_alpha)
}

fn apply_alpha(c: Color32, alpha: u8) -> Color32 {
    let a = (c.a() as u16 * alpha as u16 / 255) as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn volume_icon(level: f32) -> &'static str {
    if level < 0.01 {
        ICO_VOL_MUTE
    } else if level < 0.4 {
        ICO_VOL_LOW
    } else if level < 0.75 {
        ICO_VOL_MED
    } else {
        ICO_VOL_HIGH
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let result: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{result}\u{2026}") // horizontal ellipsis
    } else {
        result
    }
}
