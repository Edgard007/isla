mod island;
pub use island::*;

use egui::{Color32, FontId, Rounding, Stroke, Vec2};

/// Shared design tokens — matches the Liquid Glass visual language.
pub struct DesignTokens {
    pub pill_rounding: Rounding,
    pub child_rounding: Rounding,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub icon_size: Vec2,
    pub module_spacing: f32,
}

impl DesignTokens {
    pub fn dark() -> Self {
        Self {
            pill_rounding:  Rounding::same(18.0),
            child_rounding: Rounding::same(12.0),
            text_primary:   Color32::from_rgba_premultiplied(255, 255, 255, 230),
            text_secondary: Color32::from_rgba_premultiplied(200, 200, 200, 180),
            icon_size:      Vec2::splat(16.0),
            module_spacing: 8.0,
        }
    }

    pub fn light() -> Self {
        Self {
            pill_rounding:  Rounding::same(18.0),
            child_rounding: Rounding::same(12.0),
            text_primary:   Color32::from_rgba_premultiplied(10, 10, 10, 230),
            text_secondary: Color32::from_rgba_premultiplied(60, 60, 60, 180),
            icon_size:      Vec2::splat(16.0),
            module_spacing: 8.0,
        }
    }
}
