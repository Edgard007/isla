mod island;
pub use island::*;

use egui::Color32;

/// Shared design tokens — matches the Liquid Glass visual language.
pub struct DesignTokens {
    pub text_primary: Color32,
    pub text_secondary: Color32,
}

impl DesignTokens {
    pub fn dark() -> Self {
        Self {
            text_primary: Color32::from_rgba_premultiplied(255, 255, 255, 230),
            text_secondary: Color32::from_rgba_premultiplied(200, 200, 200, 180),
        }
    }

    pub fn light() -> Self {
        Self {
            text_primary: Color32::from_rgba_premultiplied(10, 10, 10, 230),
            text_secondary: Color32::from_rgba_premultiplied(60, 60, 60, 180),
        }
    }
}
