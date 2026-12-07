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
    Align, Color32, FontId, Label, Layout, Rect, Response, RichText, Rounding, Sense, Stroke, Ui,
    Vec2,
};

/// The complete island UI state, updated each frame from module events.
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
    /// 0.0 = compact pill, 1.0 = fully expanded
    pub expand_t: f32,
    pub dark_mode: bool,
}

/// Renders the island content inside the egui window.
/// Returns events triggered by user interaction.
pub fn render_island(ui: &mut Ui, state: &mut IslandUiState) -> Vec<IslandAction> {
    let tokens = if state.dark_mode {
        DesignTokens::dark()
    } else {
        DesignTokens::light()
    };
    let mut actions = Vec::new();

    ui.visuals_mut().window_fill = Color32::TRANSPARENT;
    ui.visuals_mut().panel_fill = Color32::TRANSPARENT;

    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(36.0);
        ui.add_space(12.0);

        // ── Media module ──────────────────────────────────────────────────────
        if let Some(media) = &state.media {
            let title_short = truncate(&media.title, 22);
            let artist_short = truncate(&media.artist, 18);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(&title_short)
                        .color(tokens.text_primary)
                        .font(FontId::proportional(12.0)),
                );
                ui.label(
                    RichText::new(&artist_short)
                        .color(tokens.text_secondary)
                        .font(FontId::proportional(10.0)),
                );
            });
            ui.add_space(tokens.module_spacing);

            let playing = media.is_playing;
            if icon_button(ui, "⏮", &tokens).clicked() {
                actions.push(IslandAction::MediaPrev);
            }
            if icon_button(ui, if playing { "⏸" } else { "▶" }, &tokens).clicked() {
                actions.push(IslandAction::MediaPlayPause);
            }
            if icon_button(ui, "⏭", &tokens).clicked() {
                actions.push(IslandAction::MediaNext);
            }

            if media.duration_s > 0.0 {
                ui.add_space(4.0);
                let t = (media.position_s / media.duration_s).clamp(0.0, 1.0) as f32;
                let bar_w = 60.0 + state.expand_t * 80.0;
                let r = Rounding::same(tokens.pill_rounding * 0.06);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 3.0), Sense::hover());
                ui.painter().rect_filled(
                    rect,
                    r,
                    Color32::from_rgba_premultiplied(255, 255, 255, 40),
                );
                let fill =
                    Rect::from_min_size(rect.min, Vec2::new(rect.width() * t, rect.height()));
                ui.painter().rect_filled(fill, r, tokens.color_accent);
            }
            ui.add_space(tokens.module_spacing);
        }

        // ── Separator ─────────────────────────────────────────────────────────
        if state.media.is_some() && (state.volume.is_some() || state.mic.is_some()) {
            ui.separator();
            ui.add_space(4.0);
        }

        // ── Volume ────────────────────────────────────────────────────────────
        if let Some(vol) = &mut state.volume.clone() {
            let icon = if vol.muted {
                "🔇"
            } else {
                volume_icon(vol.level)
            };
            if icon_button(ui, icon, &tokens).clicked() {
                actions.push(IslandAction::ToggleMute);
            }
            if state.expand_t > 0.3 {
                let mut lvl = vol.level;
                if ui
                    .add(
                        egui::Slider::new(&mut lvl, 0.0..=1.0)
                            .show_value(false)
                            .min_decimals(0)
                            .max_decimals(2),
                    )
                    .changed()
                {
                    actions.push(IslandAction::SetVolume(lvl));
                }
            }
            ui.add_space(tokens.module_spacing);
        }

        // ── Microphone ────────────────────────────────────────────────────────
        if let Some(mic) = &state.mic {
            let icon = if mic.muted { "🎤🔇" } else { "🎤" };
            let resp = icon_button(ui, icon, &tokens);
            if mic.muted {
                ui.painter().rect_stroke(
                    resp.rect,
                    Rounding::same(tokens.child_rounding * 0.4),
                    Stroke::new(1.0_f32, tokens.color_low_battery),
                );
            }
            if resp.clicked() {
                actions.push(IslandAction::ToggleMic);
            }
            ui.add_space(4.0);
        }

        // ── Peripheral battery ────────────────────────────────────────────────
        if !state.peripherals.is_empty() {
            if state.media.is_some() || state.volume.is_some() || state.mic.is_some() {
                ui.separator();
                ui.add_space(4.0);
            }
            for p in &state.peripherals {
                render_peripheral(ui, p, &tokens);
                ui.add_space(4.0);
            }
        }

        // ── Timer ─────────────────────────────────────────────────────────────
        let timer_running = state.timer.as_ref().is_some_and(|t| t.running);
        if timer_running {
            if let Some(timer) = &state.timer {
                let mins = timer.remaining_secs / 60;
                let secs = timer.remaining_secs % 60;
                ui.label(
                    RichText::new(format!("{mins}:{secs:02}"))
                        .color(tokens.color_accent)
                        .font(FontId::proportional(12.0)),
                );
                if icon_button(ui, "X", &tokens).clicked() {
                    actions.push(IslandAction::TimerStop);
                }
                ui.add_space(4.0);
            }
        } else if state.expand_t > 0.3 {
            if icon_button(ui, "P", &tokens).clicked() {
                actions.push(IslandAction::TimerStart {
                    secs: crate::modules::timer::POMODORO_WORK_SECS,
                    label: "Pomodoro".into(),
                });
            }
            if icon_button(ui, "b", &tokens).clicked() {
                actions.push(IslandAction::TimerStart {
                    secs: crate::modules::timer::POMODORO_BREAK_SECS,
                    label: "Break".into(),
                });
            }
            ui.add_space(4.0);
        }

        // ── System battery ────────────────────────────────────────────────────
        if let Some(batt) = &state.battery {
            if batt.present && batt.percent != 255 {
                let icon = if batt.charging { "+" } else { "B" };
                let color = if !batt.charging && batt.percent <= 20 {
                    tokens.color_low_battery
                } else {
                    tokens.text_secondary
                };
                ui.label(
                    RichText::new(format!("{icon}{}%", batt.percent))
                        .color(color)
                        .font(FontId::proportional(11.0)),
                );
                ui.add_space(4.0);
            }
        }

        // ── System stats (expanded only) ──────────────────────────────────────
        if state.expand_t > 0.3 {
            if let Some(stats) = &state.stats {
                ui.label(
                    RichText::new(format!(
                        "CPU {:.0}% RAM {:.0}%",
                        stats.cpu_pct, stats.mem_pct
                    ))
                    .color(tokens.text_secondary)
                    .font(FontId::proportional(10.0)),
                );
                ui.add_space(4.0);
            }

            // ── Brightness slider ─────────────────────────────────────────────
            if let Some(brt) = &mut state.brightness.clone() {
                if brt.available {
                    let mut lvl = brt.level;
                    if ui
                        .add(
                            egui::Slider::new(&mut lvl, 0.0..=1.0)
                                .show_value(false)
                                .min_decimals(0)
                                .max_decimals(2),
                        )
                        .changed()
                    {
                        actions.push(IslandAction::SetBrightness(lvl));
                    }
                    ui.add_space(4.0);
                }
            }

            // ── Clipboard preview ─────────────────────────────────────────────
            if let Some(cb) = &state.clipboard {
                if !cb.text.is_empty() {
                    ui.label(
                        RichText::new(truncate(&cb.text, 18))
                            .color(tokens.text_secondary)
                            .font(FontId::proportional(10.0)),
                    );
                    ui.add_space(4.0);
                }
            }

            // ── Launcher (recent apps) ────────────────────────────────────────
            if let Some(launcher) = &state.launcher {
                for entry in &launcher.entries {
                    let label = truncate(&entry.name, 14);
                    let resp = icon_button(ui, &label, &tokens);
                    if resp.clicked() {
                        actions.push(IslandAction::LaunchApp(entry.path.clone()));
                    }
                }
                if !launcher.entries.is_empty() {
                    ui.add_space(4.0);
                }
            }

            // ── Color picker swatch ───────────────────────────────────────────
            if let Some(color) = &state.color {
                ui.label(
                    RichText::new(color.hex())
                        .color(Color32::from_rgb(color.r, color.g, color.b))
                        .font(FontId::proportional(10.0)),
                );
                ui.add_space(4.0);
            }
        }

        // ── Calendar (always visible when present) ────────────────────────────
        if let Some(cal) = &state.calendar {
            ui.label(
                RichText::new(format!(
                    "{} {} {} {:02}:{:02}",
                    cal.day_name(),
                    cal.day,
                    cal.month_name(),
                    cal.hour,
                    cal.minute
                ))
                .color(tokens.text_secondary)
                .font(FontId::proportional(11.0)),
            );
            ui.add_space(4.0);
        }

        // ── DND indicator ─────────────────────────────────────────────────────
        if let Some(dnd) = &state.dnd {
            let dnd_color = if dnd.active {
                tokens.color_low_battery
            } else {
                tokens.text_secondary
            };
            let resp = ui.add(
                Label::new(
                    RichText::new("DND")
                        .color(dnd_color)
                        .font(FontId::proportional(10.0)),
                )
                .sense(Sense::click()),
            );
            if resp.clicked() {
                actions.push(IslandAction::ToggleDnd);
            }
            ui.add_space(4.0);
        }

        // ── Settings button ───────────────────────────────────────────────────
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(4.0);
            if icon_button(ui, "⚙", &tokens).clicked() {
                actions.push(IslandAction::OpenSettings);
            }
        });
    });

    actions
}

#[derive(Debug, Clone)]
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
}

fn render_peripheral(ui: &mut Ui, device: &PeripheralDevice, tokens: &DesignTokens) {
    let (batt_text, color) = match device.battery {
        BatteryInfo::Level(lvl) if lvl <= LOW_BATTERY_THRESHOLD => {
            (format!("{}%", lvl), tokens.color_low_battery)
        }
        BatteryInfo::Level(lvl) => (format!("{}%", lvl), tokens.text_secondary),
        BatteryInfo::Unavailable | BatteryInfo::Blocked => ("--".into(), tokens.text_secondary),
    };
    ui.label(
        RichText::new(format!("{} {}", device.kind.label(), batt_text))
            .color(color)
            .font(FontId::proportional(11.0)),
    );
}

fn icon_button(ui: &mut Ui, icon: &str, tokens: &DesignTokens) -> Response {
    ui.add(
        Label::new(
            RichText::new(icon)
                .color(tokens.text_primary)
                .font(FontId::proportional(tokens.icon_size_pt)),
        )
        .sense(Sense::click()),
    )
}

fn volume_icon(level: f32) -> &'static str {
    if level < 0.01 {
        "🔈"
    } else if level < 0.5 {
        "🔉"
    } else {
        "🔊"
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let result: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{result}…")
    } else {
        result
    }
}
