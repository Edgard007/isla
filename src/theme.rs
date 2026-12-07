use egui::Color32;

/// Design tokens — single source of truth for Isla's visual language.
/// Instantiate via `Tokens::dark()` or `Tokens::light()`.
pub struct Tokens {
    // Typography
    pub text_primary: Color32,
    pub text_secondary: Color32,
    // Structural
    pub pill_rounding: f32,
    pub child_rounding: f32,
    pub module_spacing: f32,
    pub icon_size_pt: f32,
    // Colour accents
    pub color_accent: Color32,
    pub color_low_battery: Color32,
}

impl Tokens {
    pub fn dark() -> Self {
        Self {
            text_primary: Color32::from_rgba_premultiplied(255, 255, 255, 230),
            text_secondary: Color32::from_rgba_premultiplied(200, 200, 200, 180),
            pill_rounding: 24.0,
            child_rounding: 10.0,
            module_spacing: 8.0,
            icon_size_pt: 14.0,
            color_accent: Color32::from_rgb(50, 160, 255),
            color_low_battery: Color32::from_rgb(220, 60, 60),
        }
    }

    pub fn light() -> Self {
        Self {
            text_primary: Color32::from_rgba_premultiplied(10, 10, 10, 230),
            text_secondary: Color32::from_rgba_premultiplied(60, 60, 60, 180),
            pill_rounding: 24.0,
            child_rounding: 10.0,
            module_spacing: 8.0,
            icon_size_pt: 14.0,
            color_accent: Color32::from_rgb(0, 122, 255),
            color_low_battery: Color32::from_rgb(220, 60, 60),
        }
    }
}
