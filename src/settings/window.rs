use super::SettingsState;
use crate::config::{GlassLevel, IslandConfig};
use egui::{Color32, ComboBox, Context, RichText, ScrollArea, Slider, Ui, Window};

/// Renders the settings panel as a floating egui window.
/// Returns true if any value changed (caller should save config).
pub fn render_settings(ctx: &Context, state: &mut SettingsState) -> bool {
    if !state.open {
        return false;
    }

    let mut changed = false;
    let mut open = state.open;

    Window::new("Isla — Settings")
        .open(&mut open)
        .resizable(true)
        .min_width(380.0)
        .show(ctx, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                changed |= render_inner(ui, &mut state.cfg);
            });
        });

    state.open = open;
    changed
}

fn render_inner(ui: &mut Ui, cfg: &mut IslandConfig) -> bool {
    let mut changed = false;

    // ── Glass level ──────────────────────────────────────────────────────────
    section(ui, "Visual quality");
    ComboBox::from_label("Glass level")
        .selected_text(glass_label(&cfg.glass_level))
        .show_ui(ui, |ui| {
            for level in [GlassLevel::Performance, GlassLevel::Basic, GlassLevel::High] {
                let label = glass_label(&level);
                if ui
                    .selectable_label(
                        std::mem::discriminant(&cfg.glass_level) == std::mem::discriminant(&level),
                        label,
                    )
                    .clicked()
                {
                    cfg.glass_level = level;
                    changed = true;
                }
            }
        });

    ui.add_space(4.0);

    ui.horizontal(|ui| {
        ui.label("Capture FPS limit");
        if ui
            .add(Slider::new(&mut cfg.capture_fps_limit, 1..=60))
            .changed()
        {
            changed = true;
        }
    });
    ui.label(
        RichText::new("Only used when Glass level = High")
            .color(Color32::GRAY)
            .small(),
    );

    ui.add_space(4.0);

    // ── Monitor ──────────────────────────────────────────────────────────────
    section(ui, "Display");
    ui.horizontal(|ui| {
        ui.label("Monitor index");
        if ui
            .add(Slider::new(&mut cfg.monitor_index, 0..=3).step_by(1.0))
            .changed()
        {
            changed = true;
        }
    });

    // ── Activation zone ───────────────────────────────────────────────────────
    section(ui, "Activation zone");
    ui.horizontal(|ui| {
        ui.label("Width (px)");
        if ui
            .add(Slider::new(&mut cfg.activation_zone.width, 100..=1200))
            .changed()
        {
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Height (px)");
        if ui
            .add(Slider::new(&mut cfg.activation_zone.height, 2..=20))
            .changed()
        {
            changed = true;
        }
    });

    // ── Timing ───────────────────────────────────────────────────────────────
    section(ui, "Timing");
    ui.horizontal(|ui| {
        ui.label("Hide delay (ms)");
        if ui
            .add(Slider::new(&mut cfg.timing.hide_delay_ms, 100..=2000))
            .changed()
        {
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Notification show (ms)");
        if ui
            .add(Slider::new(
                &mut cfg.timing.notification_show_ms,
                500..=5000,
            ))
            .changed()
        {
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Show animation (ms)");
        if ui
            .add(Slider::new(&mut cfg.timing.show_anim_ms, 50..=600))
            .changed()
        {
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Hide animation (ms)");
        if ui
            .add(Slider::new(&mut cfg.timing.hide_anim_ms, 50..=600))
            .changed()
        {
            changed = true;
        }
    });

    // ── Modules ───────────────────────────────────────────────────────────────
    section(ui, "Modules");
    let m = &mut cfg.modules;
    changed |= toggle(ui, "Media", &mut m.media);
    changed |= toggle(ui, "Volume", &mut m.volume);
    changed |= toggle(ui, "Microphone", &mut m.microphone);
    changed |= toggle(ui, "Brightness", &mut m.brightness);
    changed |= toggle(ui, "Timer", &mut m.timer);
    changed |= toggle(ui, "Clipboard", &mut m.clipboard);
    changed |= toggle(ui, "Battery", &mut m.battery);
    changed |= toggle(ui, "System", &mut m.system);
    changed |= toggle(ui, "File tray", &mut m.file_tray);
    changed |= toggle(ui, "Launcher", &mut m.launcher);
    changed |= toggle(ui, "Do not disturb", &mut m.do_not_disturb);
    changed |= toggle(ui, "Peripheral battery (HID++ 2.0)", &mut m.peripherals);

    ui.separator();
    ui.label(RichText::new("Optional (off by default)").color(Color32::GRAY));
    changed |= toggle(ui, "Calendar", &mut m.calendar);
    changed |= toggle(ui, "Color picker", &mut m.color_picker);
    changed |= toggle(ui, "Keyboard indicator", &mut m.keyboard_indicator);
    changed |= toggle_warn(ui, "Hide native OSD (experimental)", &mut m.native_osd_hide);

    // ── System ────────────────────────────────────────────────────────────────
    section(ui, "System");
    if ui
        .checkbox(&mut cfg.autostart, "Start with Windows")
        .changed()
    {
        changed = true;
    }
    if cfg.autostart {
        ui.label(
            RichText::new("Writes HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run")
                .color(Color32::GRAY)
                .small(),
        );
    }

    changed
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(title).strong());
    ui.separator();
}

fn toggle(ui: &mut Ui, label: &str, val: &mut bool) -> bool {
    ui.checkbox(val, label).changed()
}

fn toggle_warn(ui: &mut Ui, label: &str, val: &mut bool) -> bool {
    ui.horizontal(|ui| {
        let changed = ui.checkbox(val, label).changed();
        if *val {
            ui.label(RichText::new("⚠").color(Color32::from_rgb(220, 160, 0)));
        }
        changed
    })
    .inner
}

fn glass_label(level: &GlassLevel) -> &'static str {
    match level {
        GlassLevel::High => "High (blur + refraction + capture)",
        GlassLevel::Basic => "Basic (DWM acrylic + reflection)",
        GlassLevel::Performance => "Performance (tinted flat)",
    }
}
