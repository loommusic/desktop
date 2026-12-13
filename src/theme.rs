use gpui::{BoxShadow, Hsla, Rgba, point, px, rgb, rgba};

// Loom Custom Typography (Bundled via assets::load_custom_fonts)
pub const FONT_UI: &str = "Plus Jakarta Sans";
pub const FONT_DISPLAY: &str = "Bricolage Grotesque";

// Loom Light Theme (Default) — Pure Crisp White + Neutral Grays + Peach/Terracotta Accent (#EE7D52)
pub const BG_WHITE: u32 = 0xFFFFFF;
pub const BG_ALABASTER: u32 = 0xF7F7F9;
pub const BG_SUBTLE: u32 = 0xF1F1F4;
pub const BG_HOVER: u32 = 0xE8E8EE;

pub const BORDER_SUBTLE: u32 = 0xECECF0;
pub const BORDER_DEFAULT: u32 = 0xDFDFE6;
pub const BORDER_STRONG: u32 = 0xCCCCD6;

pub const BRAND_PRIMARY: u32 = 0xEE7D52;
pub const BRAND_HOVER: u32 = 0xDF6A3E;
#[allow(dead_code)]
pub const BRAND_PEACH: u32 = 0xFFE3CC;
pub const BRAND_TINT: u32 = 0xFFF3EC;

pub const TEXT_PRIMARY: u32 = 0x111114;
pub const TEXT_SECONDARY: u32 = 0x55555E;
pub const TEXT_MUTED: u32 = 0x8A8A96;
pub const TEXT_ON_BRAND: u32 = 0xFFFFFF;

pub const DANGER: u32 = 0xDC2626;
pub const DANGER_BG: u32 = 0xFEF2F2;
pub const DANGER_BORDER: u32 = 0xFECACA;

#[allow(dead_code)]
pub const SUCCESS: u32 = 0x16A34A;
#[allow(dead_code)]
pub const SUCCESS_BG: u32 = 0xF0FDF4;

pub const DISCORD_BG: u32 = 0x5865F2;

pub fn color(hex: u32) -> Rgba {
    rgb(hex)
}

pub fn color_alpha(hex_rgba: u32) -> Rgba {
    rgba(hex_rgba)
}

pub fn lerp_rgb(from: u32, to: u32, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let r1 = ((from >> 16) & 0xFF) as f32;
    let g1 = ((from >> 8) & 0xFF) as f32;
    let b1 = (from & 0xFF) as f32;
    let r2 = ((to >> 16) & 0xFF) as f32;
    let g2 = ((to >> 8) & 0xFF) as f32;
    let b2 = (to & 0xFF) as f32;

    let r = (r1 + (r2 - r1) * t).round() as u32;
    let g = (g1 + (g2 - g1) * t).round() as u32;
    let b = (b1 + (b2 - b1) * t).round() as u32;
    rgb((r << 16) | (g << 8) | b)
}

pub fn make_shadow(hex_rgb: u32, alpha: f32, y_offset: f32, blur: f32) -> BoxShadow {
    let a_byte = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    let hsla: Hsla = rgba((hex_rgb << 8) | a_byte).into();
    BoxShadow {
        color: hsla,
        offset: point(px(0.0), px(y_offset)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
        inset: false,
    }
}

pub fn make_inset_shadow(hex_rgb: u32, alpha: f32, y_offset: f32, blur: f32) -> BoxShadow {
    let a_byte = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    let hsla: Hsla = rgba((hex_rgb << 8) | a_byte).into();
    BoxShadow {
        color: hsla,
        offset: point(px(0.0), px(y_offset)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
        inset: true,
    }
}
