use egui::Color32;

pub const TOP_MARGIN: f32 = 8.0;
pub const COMPACT_HEIGHT: f32 = 36.0;
pub const COMPACT_MIN_WIDTH: f32 = 140.0;
pub const EXPANDED_HEIGHT: f32 = 180.0;
pub const EXPANDED_WIDTH: f32 = 380.0;
pub const CANVAS_W: f32 = 400.0;
pub const CANVAS_H: f32 = 200.0;
pub const COMPACT_RADIUS: f32 = COMPACT_HEIGHT / 2.0;
pub const EXPANDED_RADIUS: f32 = 36.0;

/// Design tokens — single source of truth for Isla's visual language.
pub struct Tokens {
    // Typography colours — white at decreasing opacities
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,

    // Semantic colours
    pub color_accent: Color32,
    pub color_success: Color32,
    pub color_warning: Color32,
    pub color_low_battery: Color32,

    // Spacing grid (multiples of 4 px)
    pub sp1: f32, // 4
    pub sp2: f32, // 8
    pub sp3: f32, // 12
    pub sp4: f32, // 16
    #[allow(dead_code)]
    pub sp5: f32, // 20

    // Typography sizes (pt)
    pub font_title: f32,   // 15 semibold
    pub font_body: f32,    // 13
    pub font_caption: f32, // 11
    pub font_icon: f32,    // 16
    pub font_icon_lg: f32, // 20

    // Border glow — subtle white rim
    pub border_alpha: u8, // ~20 ≈ 8%

    // Rounding (kept for callers that need runtime values)
    #[allow(dead_code)]
    pub pill_rounding: f32,
    #[allow(dead_code)]
    pub child_rounding: f32,
    #[allow(dead_code)]
    pub module_spacing: f32,
    #[allow(dead_code)]
    pub icon_size_pt: f32,
}

impl Tokens {
    pub fn dark() -> Self {
        Self {
            text_primary: Color32::from_white_alpha(240),
            text_secondary: Color32::from_white_alpha(153),
            text_tertiary: Color32::from_white_alpha(89),

            color_accent: Color32::from_rgb(50, 145, 255),
            color_success: Color32::from_rgb(48, 209, 88),
            color_warning: Color32::from_rgb(255, 159, 10),
            color_low_battery: Color32::from_rgb(255, 69, 58),

            sp1: 4.0,
            sp2: 8.0,
            sp3: 12.0,
            sp4: 16.0,
            sp5: 20.0,

            font_title: 15.0,
            font_body: 13.0,
            font_caption: 11.0,
            font_icon: 16.0,
            font_icon_lg: 20.0,

            border_alpha: 20,

            pill_rounding: COMPACT_RADIUS,
            child_rounding: 10.0,
            module_spacing: 8.0,
            icon_size_pt: 16.0,
        }
    }

    pub fn light() -> Self {
        Self {
            text_primary: Color32::from_rgba_premultiplied(10, 10, 10, 240),
            text_secondary: Color32::from_rgba_premultiplied(10, 10, 10, 153),
            text_tertiary: Color32::from_rgba_premultiplied(10, 10, 10, 89),
            color_accent: Color32::from_rgb(0, 122, 255),
            color_success: Color32::from_rgb(52, 199, 89),
            color_warning: Color32::from_rgb(255, 149, 0),
            color_low_battery: Color32::from_rgb(255, 59, 48),

            sp1: 4.0,
            sp2: 8.0,
            sp3: 12.0,
            sp4: 16.0,
            sp5: 20.0,

            font_title: 15.0,
            font_body: 13.0,
            font_caption: 11.0,
            font_icon: 16.0,
            font_icon_lg: 20.0,

            border_alpha: 15,

            pill_rounding: COMPACT_RADIUS,
            child_rounding: 8.0,
            module_spacing: 8.0,
            icon_size_pt: 16.0,
        }
    }
}
