use super::{SettingsSection, SettingsState};
use crate::{
    config::{GlassLevel, IslandConfig},
    modules::peripheral::{
        diagnosis::{HidDeviceDiag, HidVerdict},
        BatteryInfo, DeviceKind, PeripheralDevice,
    },
    theme::Tokens,
};
use egui::{
    Align, Color32, Context, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    Rounding, Sense, Stroke, Ui, Vec2, Window,
};

const SIDEBAR_W: f32 = 160.0;
const WIN_W: f32 = 580.0;
const WIN_H: f32 = 480.0;
const CARD_RADIUS: f32 = 12.0;

/// Renders the settings panel as a floating egui window.
/// Returns true when any value changed (caller should save config).
pub fn render_settings(ctx: &Context, state: &mut SettingsState) -> bool {
    if !state.open {
        return false;
    }

    let mut changed = false;

    // Anchor the window at a fixed position inside the resized overlay canvas so
    // that it always appears at the same location regardless of previous egui state.
    Window::new("isla-settings")
        .resizable(false)
        .title_bar(false)
        .fixed_pos(Pos2::new(30.0, 20.0))
        .min_size([WIN_W, WIN_H])
        .max_size([WIN_W, WIN_H])
        .frame(
            Frame::window(&ctx.style())
                .fill(Color32::from_rgba_premultiplied(18, 18, 22, 240))
                .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(18)))
                .rounding(Rounding::same(16.0))
                .inner_margin(Margin::ZERO),
        )
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // ── Sidebar ───────────────────────────────────────────────────
                render_sidebar(ui, &mut state.section, &mut state.open);

                // ── Content ───────────────────────────────────────────────────
                ui.vertical(|ui| {
                    ui.set_min_size(Vec2::new(WIN_W - SIDEBAR_W, WIN_H));
                    render_content(ui, state, &mut changed);
                });
            });
        });

    changed
}

fn render_sidebar(ui: &mut Ui, section: &mut SettingsSection, open: &mut bool) {
    let sections = [
        (SettingsSection::General, "\u{E713}", "General"),
        (SettingsSection::Appearance, "\u{E706}", "Appearance"),
        (SettingsSection::Modules, "\u{E7FC}", "Modules"),
        (SettingsSection::Peripherals, "\u{F4C3}", "Peripherals"),
        (SettingsSection::Advanced, "\u{E9F5}", "Advanced"),
        (SettingsSection::About, "\u{E946}", "About"),
    ];

    let (resp, painter) = ui.allocate_painter(Vec2::new(SIDEBAR_W, WIN_H), Sense::hover());
    let bg = Rect::from_min_size(resp.rect.min, resp.rect.size());
    painter.rect_filled(
        bg,
        Rounding {
            nw: 16.0,
            sw: 16.0,
            ne: 0.0,
            se: 0.0,
        },
        Color32::from_rgba_premultiplied(10, 10, 14, 255),
    );

    // App title at top
    let title_pos = resp.rect.min + Vec2::new(16.0, 20.0);
    painter.text(
        title_pos,
        egui::Align2::LEFT_TOP,
        "Isla",
        FontId::new(20.0, FontFamily::Proportional),
        Color32::from_white_alpha(240),
    );

    let mut item_y = resp.rect.min.y + 60.0;
    for (s, icon, label) in &sections {
        let active = *section == *s;
        let item_rect = Rect::from_min_size(
            Pos2::new(resp.rect.min.x + 8.0, item_y),
            Vec2::new(SIDEBAR_W - 16.0, 36.0),
        );

        let item_resp = ui.allocate_rect(item_rect, Sense::click());
        let hover = item_resp.hovered();

        let fill = if active {
            Color32::from_rgba_premultiplied(50, 145, 255, 30)
        } else if hover {
            Color32::from_white_alpha(10)
        } else {
            Color32::TRANSPARENT
        };

        painter.rect_filled(item_rect, Rounding::same(8.0), fill);

        if active {
            // Left accent bar
            painter.rect_filled(
                Rect::from_min_size(item_rect.min, Vec2::new(3.0, item_rect.height())),
                Rounding::same(1.5),
                Color32::from_rgb(50, 145, 255),
            );
        }

        let text_x = item_rect.min.x + 10.0;
        let text_y = item_rect.center().y;

        painter.text(
            Pos2::new(text_x, text_y),
            egui::Align2::LEFT_CENTER,
            icon,
            FontId::new(14.0, FontFamily::Proportional),
            if active {
                Color32::from_rgb(50, 145, 255)
            } else {
                Color32::from_white_alpha(if hover { 200 } else { 140 })
            },
        );
        painter.text(
            Pos2::new(text_x + 22.0, text_y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::new(13.0, FontFamily::Proportional),
            if active {
                Color32::from_white_alpha(240)
            } else {
                Color32::from_white_alpha(if hover { 200 } else { 140 })
            },
        );

        if item_resp.clicked() {
            *section = *s;
        }

        item_y += 40.0;
    }

    // Close button at the bottom of the sidebar.
    let close_rect = Rect::from_min_size(
        Pos2::new(resp.rect.min.x + 8.0, resp.rect.max.y - 48.0),
        Vec2::new(SIDEBAR_W - 16.0, 36.0),
    );
    let close_resp = ui.allocate_rect(close_rect, Sense::click());
    let close_col = if close_resp.hovered() {
        Color32::from_white_alpha(200)
    } else {
        Color32::from_white_alpha(100)
    };
    if close_resp.hovered() {
        painter.rect_filled(
            close_rect,
            Rounding::same(8.0),
            Color32::from_white_alpha(10),
        );
    }
    // "\u{E8BB}" = MDL2 "ChromeClose" icon
    painter.text(
        Pos2::new(close_rect.min.x + 10.0, close_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "\u{E8BB}",
        FontId::new(12.0, FontFamily::Proportional),
        close_col,
    );
    painter.text(
        Pos2::new(close_rect.min.x + 30.0, close_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "Close",
        FontId::new(13.0, FontFamily::Proportional),
        close_col,
    );
    if close_resp.clicked() {
        *open = false;
    }
}

fn render_content(ui: &mut Ui, state: &mut SettingsState, changed: &mut bool) {
    let t = Tokens::dark();

    // Thin vertical divider at the left edge of the content column.
    let top = ui.cursor().min;
    ui.painter().line_segment(
        [top, Pos2::new(top.x, top.y + WIN_H)],
        Stroke::new(1.0_f32, Color32::from_white_alpha(12)),
    );

    // Horizontal padding via Frame so the ScrollArea clip rect stays correct.
    Frame::none()
        .inner_margin(Margin::symmetric(20.0, 0.0))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_source("settings-scroll")
                .max_height(WIN_H - 2.0)
                .show(ui, |ui| {
                    ui.add_space(20.0);

                    match state.section {
                        SettingsSection::General => section_general(
                            ui,
                            &mut state.cfg,
                            &t,
                            changed,
                            &mut state.quit_requested,
                        ),
                        SettingsSection::Appearance => {
                            section_appearance(ui, &mut state.cfg, &t, changed)
                        }
                        SettingsSection::Modules => {
                            section_modules(ui, &mut state.cfg, &t, changed)
                        }
                        SettingsSection::Peripherals => {
                            section_peripherals(ui, &state.peripherals, &state.hid_diag, &t)
                        }
                        SettingsSection::Advanced => {
                            section_advanced(ui, &mut state.cfg, &t, changed)
                        }
                        SettingsSection::About => section_about(ui, &t),
                    }

                    ui.add_space(20.0);
                });
        });
}

fn section_title(ui: &mut Ui, title: &str, t: &Tokens) {
    ui.label(
        RichText::new(title)
            .font(FontId::new(t.font_title, FontFamily::Proportional))
            .color(Color32::from_white_alpha(240)),
    );
    ui.add_space(t.sp2);
}

fn card_begin(ui: &mut Ui, t: &Tokens) -> egui::InnerResponse<()> {
    let frame = Frame::none()
        .fill(Color32::from_rgba_premultiplied(255, 255, 255, 10))
        .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(16)))
        .rounding(Rounding::same(CARD_RADIUS))
        .inner_margin(Margin::symmetric(t.sp3, t.sp2));
    frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
    })
}

fn card<R>(ui: &mut Ui, t: &Tokens, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = Frame::none()
        .fill(Color32::from_rgba_premultiplied(255, 255, 255, 10))
        .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(16)))
        .rounding(Rounding::same(CARD_RADIUS))
        .inner_margin(Margin::symmetric(t.sp3, t.sp2));
    frame.show(ui, add_contents).inner
}

fn card_row(ui: &mut Ui, label: &str, t: &Tokens, right: impl FnOnce(&mut Ui)) {
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        ui.label(
            RichText::new(label)
                .font(FontId::new(t.font_body, FontFamily::Proportional))
                .color(Color32::from_white_alpha(220)),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            right(ui);
        });
    });
}

fn card_row_caption(ui: &mut Ui, caption: &str, t: &Tokens) {
    ui.label(
        RichText::new(caption)
            .font(FontId::new(t.font_caption, FontFamily::Proportional))
            .color(Color32::from_white_alpha(89)),
    );
}

/// iOS-style animated toggle.
fn toggle(ui: &mut Ui, id: impl std::hash::Hash, value: &mut bool) -> bool {
    let id = ui.id().with(id);
    // Animate the knob position: 0 = off, 1 = on.
    let t = ui.ctx().animate_bool(id, *value);

    let track_w = 44.0_f32;
    let track_h = 26.0_f32;
    let knob_r = 11.0_f32;

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(track_w, track_h), Sense::click());

    let track_col = Color32::from_rgba_premultiplied(
        (50.0 * t) as u8,
        (145.0 * t) as u8,
        (255.0 * t) as u8,
        (160.0 + 60.0 * t) as u8,
    );
    let border_col = Color32::from_rgba_premultiplied(80, 80, 100, 180);

    ui.painter()
        .rect_filled(rect, Rounding::same(track_h / 2.0), track_col);
    ui.painter().rect_stroke(
        rect,
        Rounding::same(track_h / 2.0),
        Stroke::new(1.0_f32, border_col),
    );

    let knob_x = rect.min.x + knob_r + 2.0 + (track_w - 2.0 * knob_r - 4.0) * t;
    let knob_center = Pos2::new(knob_x, rect.center().y);
    ui.painter()
        .circle_filled(knob_center, knob_r, Color32::WHITE);

    if resp.clicked() {
        *value = !*value;
        return true;
    }
    false
}

fn section_general(
    ui: &mut Ui,
    cfg: &mut IslandConfig,
    t: &Tokens,
    changed: &mut bool,
    quit_requested: &mut bool,
) {
    section_title(ui, "General", t);

    card(ui, t, |ui| {
        card_row(ui, "Start with Windows", t, |ui| {
            if toggle(ui, "autostart", &mut cfg.autostart) {
                *changed = true;
            }
        });
        card_row_caption(
            ui,
            "Writes HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run",
            t,
        );
        ui.add_space(t.sp1);
        card_row(ui, "Monitor index", t, |ui| {
            ui.add(egui::DragValue::new(&mut cfg.monitor_index).clamp_range(0..=3usize));
        });
        card_row_caption(ui, "0 = primary display", t);
    });

    ui.add_space(t.sp3);

    card(ui, t, |ui| {
        card_row(ui, "Activation zone width (px)", t, |ui| {
            ui.add(
                egui::Slider::new(&mut cfg.activation_zone.width, 100..=1200).clamp_to_range(true),
            );
        });
        card_row(ui, "Activation zone height (px)", t, |ui| {
            ui.add(egui::Slider::new(&mut cfg.activation_zone.height, 2..=20).clamp_to_range(true));
        });
        card_row_caption(
            ui,
            "Narrow strip at the top of the screen that reveals the island",
            t,
        );
    });

    ui.add_space(t.sp3);

    // Quit with confirmation dialog
    card(ui, t, |ui| {
        card_row(ui, "Exit Isla", t, |ui| {
            let btn =
                egui::Button::new(RichText::new("Quit Isla").color(Color32::from_rgb(255, 80, 80)))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(200, 60, 60)))
                    .rounding(Rounding::same(6.0));
            if ui.add(btn).clicked() {
                ui.ctx()
                    .memory_mut(|m| m.open_popup(ui.id().with("quit_confirm")));
            }
        });
        card_row_caption(
            ui,
            "Removes Isla from memory. The tray icon will disappear.",
            t,
        );
    });

    // Confirmation popup
    let popup_id = ui.id().with("quit_confirm");
    if ui.ctx().memory(|m| m.is_popup_open(popup_id)) {
        egui::Area::new(ui.id().with("quit_popup"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style())
                    .fill(Color32::from_rgba_premultiplied(24, 24, 28, 250))
                    .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(30)))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::symmetric(20.0, 16.0))
                    .show(ui, |ui| {
                        ui.set_min_width(260.0);
                        ui.label(
                            RichText::new("Are you sure you want to quit Isla?")
                                .color(Color32::from_white_alpha(220)),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                ui.ctx().memory_mut(|m| m.close_popup());
                            }
                            ui.add_space(8.0);
                            let btn = egui::Button::new(
                                RichText::new("Quit").color(Color32::from_rgb(255, 80, 80)),
                            )
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(200, 60, 60)))
                            .rounding(Rounding::same(6.0));
                            if ui.add(btn).clicked() {
                                ui.ctx().memory_mut(|m| m.close_popup());
                                *quit_requested = true;
                            }
                        });
                    });
            });
    }

    if ui.ctx().memory(|m| m.has_focus(ui.id())) {
        *changed = true;
    }
}

fn section_appearance(ui: &mut Ui, cfg: &mut IslandConfig, t: &Tokens, changed: &mut bool) {
    section_title(ui, "Appearance", t);

    card(ui, t, |ui| {
        // Glass level selector — segmented control style
        card_row(ui, "Glass quality", t, |ui| {
            for (level, label) in [
                (GlassLevel::Performance, "Perf"),
                (GlassLevel::Basic, "Basic"),
                (GlassLevel::High, "High"),
            ] {
                let active =
                    std::mem::discriminant(&cfg.glass_level) == std::mem::discriminant(&level);
                let btn_rect = ui.allocate_exact_size(Vec2::new(52.0, 24.0), Sense::click());
                let fill = if active {
                    Color32::from_rgb(50, 145, 255)
                } else {
                    Color32::from_white_alpha(20)
                };
                ui.painter()
                    .rect_filled(btn_rect.0, Rounding::same(6.0), fill);
                ui.painter().text(
                    btn_rect.0.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    FontId::new(t.font_caption, FontFamily::Proportional),
                    if active {
                        Color32::WHITE
                    } else {
                        Color32::from_white_alpha(180)
                    },
                );
                if btn_rect.1.clicked() {
                    cfg.glass_level = level;
                    *changed = true;
                }
                ui.add_space(4.0);
            }
        });
        card_row_caption(
            ui,
            "High = live screen capture behind island (GPU-intensive)",
            t,
        );
        ui.add_space(t.sp1);
        card_row(ui, "Capture FPS limit", t, |ui| {
            if ui
                .add(egui::Slider::new(&mut cfg.capture_fps_limit, 1..=60))
                .changed()
            {
                *changed = true;
            }
        });
        card_row_caption(ui, "Only used when Glass quality = High", t);
    });

    ui.add_space(t.sp3);

    card(ui, t, |ui| {
        card_row(ui, "Hide delay (ms)", t, |ui| {
            if ui
                .add(egui::Slider::new(&mut cfg.timing.hide_delay_ms, 300..=2000))
                .changed()
            {
                *changed = true;
            }
        });
        card_row_caption(
            ui,
            "How long the cursor must be outside the island before it hides",
            t,
        );
        ui.add_space(t.sp1);
        card_row(ui, "Notification show (ms)", t, |ui| {
            if ui
                .add(egui::Slider::new(
                    &mut cfg.timing.notification_show_ms,
                    500..=5000,
                ))
                .changed()
            {
                *changed = true;
            }
        });
    });
}

fn section_modules(ui: &mut Ui, cfg: &mut IslandConfig, t: &Tokens, changed: &mut bool) {
    section_title(ui, "Modules", t);

    struct ModToggle<'a> {
        label: &'static str,
        caption: Option<&'static str>,
        val: &'a mut bool,
        available: bool,
        unavail_reason: Option<&'static str>,
    }

    let m = &mut cfg.modules;

    let entries: &mut [ModToggle] = &mut [
        ModToggle {
            label: "Media (SMTC)",
            caption: Some("Now-playing info from Windows media transport"),
            val: &mut m.media,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "Volume (WASAPI)",
            caption: None,
            val: &mut m.volume,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "Microphone",
            caption: Some("Mute state of the default capture device"),
            val: &mut m.microphone,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "Brightness",
            caption: Some("DDC/CI only — not all monitors support it"),
            val: &mut m.brightness,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "Timer / Pomodoro",
            caption: None,
            val: &mut m.timer,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "Clipboard",
            caption: Some("Watches the clipboard for recent copies"),
            val: &mut m.clipboard,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "System battery",
            caption: Some("Laptop battery percentage from Windows Power API"),
            val: &mut m.battery,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "System stats (CPU / RAM / Net)",
            caption: None,
            val: &mut m.system,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "Peripheral battery (HID++ 2.0)",
            caption: Some("Logitech wireless devices via USB receiver"),
            val: &mut m.peripherals,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "Do Not Disturb",
            caption: Some("Reads Windows Focus Assist state"),
            val: &mut m.do_not_disturb,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "App launcher",
            caption: Some("Recent apps from shell recent items"),
            val: &mut m.launcher,
            available: true,
            unavail_reason: None,
        },
    ];

    card(ui, t, |ui| {
        for (i, entry) in entries.iter_mut().enumerate() {
            if i > 0 {
                ui.separator();
            }
            if entry.available {
                card_row(ui, entry.label, t, |ui| {
                    if toggle(ui, entry.label, entry.val) {
                        *changed = true;
                    }
                });
            } else {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(
                        RichText::new(entry.label)
                            .font(FontId::new(t.font_body, FontFamily::Proportional))
                            .color(Color32::from_white_alpha(80)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(entry.unavail_reason.unwrap_or("Not available"))
                                .font(FontId::new(t.font_caption, FontFamily::Proportional))
                                .color(Color32::from_white_alpha(60)),
                        );
                    });
                });
            }
            if let Some(cap) = entry.caption {
                card_row_caption(ui, cap, t);
            }
        }
    });

    ui.add_space(t.sp3);
    section_title(ui, "Optional", t);

    let opt_entries: &mut [ModToggle] = &mut [
        ModToggle {
            label: "Calendar",
            caption: Some("Current date and time widget"),
            val: &mut m.calendar,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "Color picker",
            caption: Some("Samples pixel color under the cursor"),
            val: &mut m.color_picker,
            available: true,
            unavail_reason: None,
        },
        ModToggle {
            label: "File tray",
            caption: Some("Quick access to recently used files"),
            val: &mut m.file_tray,
            available: false,
            unavail_reason: Some("Not yet implemented"),
        },
        ModToggle {
            label: "Screen capture",
            caption: Some("Screenshot and region-capture shortcut"),
            val: &mut m.screen_capture,
            available: false,
            unavail_reason: Some("Not yet implemented"),
        },
        ModToggle {
            label: "Native OSD hide (experimental)",
            caption: Some("Suppress Windows volume/brightness overlay"),
            val: &mut m.native_osd_hide,
            available: false,
            unavail_reason: Some("Not yet implemented"),
        },
        ModToggle {
            label: "Keyboard indicator",
            caption: Some("Caps Lock / Num Lock LED state"),
            val: &mut m.keyboard_indicator,
            available: false,
            unavail_reason: Some("Not yet implemented"),
        },
    ];

    card(ui, t, |ui| {
        for (i, entry) in opt_entries.iter_mut().enumerate() {
            if i > 0 {
                ui.separator();
            }
            if entry.available {
                card_row(ui, entry.label, t, |ui| {
                    if toggle(ui, entry.label, entry.val) {
                        *changed = true;
                    }
                });
            } else {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(
                        RichText::new(entry.label)
                            .font(FontId::new(t.font_body, FontFamily::Proportional))
                            .color(Color32::from_white_alpha(80)),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(entry.unavail_reason.unwrap_or("Not available"))
                                .font(FontId::new(t.font_caption, FontFamily::Proportional))
                                .color(Color32::from_white_alpha(60)),
                        );
                    });
                });
            }
            if let Some(cap) = entry.caption {
                card_row_caption(ui, cap, t);
            }
        }
    });
}

fn section_peripherals(
    ui: &mut Ui,
    devices: &[PeripheralDevice],
    diag: &[HidDeviceDiag],
    t: &Tokens,
) {
    section_title(ui, "Peripherals", t);

    if devices.is_empty() {
        card(ui, t, |ui| {
            ui.label(
                RichText::new("No peripheral devices found.")
                    .font(FontId::new(t.font_body, FontFamily::Proportional))
                    .color(Color32::from_white_alpha(140)),
            );
            ui.add_space(t.sp1);
            ui.label(
                RichText::new(
                    "Isla supports Logitech wireless devices (HID++ 2.0) via USB Unifying, \
                     Bolt, or Lightspeed receivers. Make sure the receiver is plugged in and \
                     the Peripheral battery module is enabled in Modules.",
                )
                .font(FontId::new(t.font_caption, FontFamily::Proportional))
                .color(Color32::from_white_alpha(89)),
            );
        });
    } else {
        card(ui, t, |ui| {
            for (i, device) in devices.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let ico = device_icon(device.kind);
                    ui.label(
                        RichText::new(ico)
                            .font(FontId::new(t.font_icon, FontFamily::Proportional))
                            .color(Color32::from_white_alpha(180)),
                    );
                    ui.add_space(t.sp2);

                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&device.name)
                                .font(FontId::new(t.font_body, FontFamily::Proportional))
                                .color(Color32::from_white_alpha(220)),
                        );
                        ui.label(
                            RichText::new(device.kind.label())
                                .font(FontId::new(t.font_caption, FontFamily::Proportional))
                                .color(Color32::from_white_alpha(89)),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (batt_text, batt_color) = battery_label(&device.battery);
                        ui.label(
                            RichText::new(batt_text)
                                .font(FontId::new(t.font_body, FontFamily::Monospace))
                                .color(batt_color),
                        );
                    });
                });
            }
        });

        ui.add_space(t.sp2);
        ui.label(
            RichText::new(
                "Scan interval: 5 min. Battery % via HID++ 2.0 feature 0x1004 \
                 (IUnifiedBattery) or 0x1000 (IBattery).",
            )
            .font(FontId::new(t.font_caption, FontFamily::Proportional))
            .color(Color32::from_white_alpha(60)),
        );
    }

    // HID scan results (populated at startup)
    if !diag.is_empty() {
        ui.add_space(t.sp3);
        section_title(ui, "HID Diagnosis", t);

        card(ui, t, |ui| {
            for (i, entry) in diag.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.vertical(|ui| {
                        let label = if entry.product.is_empty() {
                            &entry.manufacturer
                        } else {
                            &entry.product
                        };
                        ui.label(
                            RichText::new(format!(
                                "{} {:04X}:{:04X} iface {}",
                                label, entry.vid, entry.pid, entry.interface,
                            ))
                            .font(FontId::new(t.font_caption, FontFamily::Monospace))
                            .color(Color32::from_white_alpha(180)),
                        );
                        let verdict_color = match entry.verdict {
                            HidVerdict::LogitechOk { .. } => Color32::from_rgb(48, 209, 88),
                            HidVerdict::LogitechBlocked => Color32::from_rgb(255, 159, 10),
                            _ => Color32::from_white_alpha(89),
                        };
                        ui.label(
                            RichText::new(entry.verdict.label())
                                .font(FontId::new(t.font_caption, FontFamily::Proportional))
                                .color(verdict_color),
                        );
                    });
                });
            }
        });

        ui.add_space(t.sp2);
        ui.label(
            RichText::new(
                "Redragon 2.4 GHz: proprietary protocol, not publicly documented. \
                 Battery level not available via HID standard reports.",
            )
            .font(FontId::new(t.font_caption, FontFamily::Proportional))
            .color(Color32::from_white_alpha(60)),
        );
    }
}

fn section_advanced(ui: &mut Ui, cfg: &mut IslandConfig, t: &Tokens, changed: &mut bool) {
    section_title(ui, "Advanced", t);

    card(ui, t, |ui| {
        card_row(ui, "Show animation (ms)", t, |ui| {
            if ui
                .add(egui::Slider::new(&mut cfg.timing.show_anim_ms, 50..=600))
                .changed()
            {
                *changed = true;
            }
        });
        card_row(ui, "Hide animation (ms)", t, |ui| {
            if ui
                .add(egui::Slider::new(&mut cfg.timing.hide_anim_ms, 50..=600))
                .changed()
            {
                *changed = true;
            }
        });
    });
}

fn section_about(ui: &mut Ui, t: &Tokens) {
    section_title(ui, "About", t);

    card(ui, t, |ui| {
        card_row(ui, "Isla", t, |ui| {
            ui.label(
                RichText::new(env!("CARGO_PKG_VERSION"))
                    .font(FontId::new(t.font_body, FontFamily::Monospace))
                    .color(Color32::from_white_alpha(180)),
            );
        });
        card_row_caption(ui, "Dynamic Island for Windows 10/11", t);
        ui.separator();
        card_row(ui, "License", t, |ui| {
            ui.label(
                RichText::new("MIT")
                    .font(FontId::new(t.font_body, FontFamily::Proportional))
                    .color(Color32::from_white_alpha(180)),
            );
        });
        ui.separator();
        card_row(ui, "Glass shader", t, |ui| {
            ui.label(
                RichText::new("wgpu + WGSL")
                    .font(FontId::new(t.font_body, FontFamily::Proportional))
                    .color(Color32::from_white_alpha(180)),
            );
        });
        card_row_caption(ui, "Liquid-glass effect inspired by Apple iOS 26", t);
        ui.separator();
        card_row(ui, "Peripheral scan", t, |ui| {
            ui.label(
                RichText::new("HID++ 2.0")
                    .font(FontId::new(t.font_body, FontFamily::Proportional))
                    .color(Color32::from_white_alpha(180)),
            );
        });
        card_row_caption(ui, "Logitech receivers: Unifying, Bolt, Lightspeed", t);
    });
}

fn device_icon(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Keyboard => "\u{E765}",
        DeviceKind::Mouse => "\u{F4C3}",
        DeviceKind::Headset => "\u{E7EE}",
        DeviceKind::Trackball | DeviceKind::Unknown => "\u{E8C0}",
    }
}

fn battery_label(info: &BatteryInfo) -> (String, Color32) {
    match info {
        BatteryInfo::Level(pct) => {
            let col = if *pct <= 15 {
                Color32::from_rgb(255, 69, 58)
            } else if *pct <= 30 {
                Color32::from_rgb(255, 159, 10)
            } else {
                Color32::from_white_alpha(220)
            };
            (format!("{pct}%"), col)
        }
        BatteryInfo::Unavailable => ("N/A".into(), Color32::from_white_alpha(89)),
        BatteryInfo::Blocked => ("Blocked".into(), Color32::from_rgb(255, 159, 10)),
    }
}

// Keep the unused import quiet — card_begin is part of the public API surface
// but not called in every code path.
#[allow(dead_code)]
fn _use_card_begin(ui: &mut Ui, t: &Tokens) -> egui::InnerResponse<()> {
    card_begin(ui, t)
}
