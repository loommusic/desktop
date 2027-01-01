use gpui::{BoxShadow, Hsla, Rgba, point, px, rgb, rgba};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

// Loom Custom Typography (Bundled via assets::load_custom_fonts)
pub const FONT_UI: &str = "Plus Jakarta Sans";
pub const FONT_DISPLAY: &str = "Bricolage Grotesque";

// Loom Semantic Color Tokens (remapped dynamically by `color()` for Light/Dark + Custom Accent!)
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
pub const TEXT_MUTED: u32 = 0x6C6C78;
/// Distinct sentinel (visually pure white) so `color(TEXT_ON_BRAND)` stays pure white in Dark Mode!
pub const TEXT_ON_BRAND: u32 = 0xFEFEFF;

/// Text and icons on a solid accent surface (dark ink or white, whichever reads best).
pub const ON_ACCENT: u32 = 0x2A0F04;
/// Accent darkened (or lightened in dark mode) until small text is readable.
pub const ACCENT_INK: u32 = 0xB0421B;
/// Accent for large display text.
pub const ACCENT_DISPLAY: u32 = 0xE2683B;
/// Window frame around the rounded content panel.
pub const BG_FRAME: u32 = 0xE9E9EC;

pub const DANGER: u32 = 0xDC2626;
pub const DANGER_BG: u32 = 0xFEF2F2;
pub const DANGER_BORDER: u32 = 0xFECACA;

#[allow(dead_code)]
pub const SUCCESS: u32 = 0x16A34A;
#[allow(dead_code)]
pub const SUCCESS_BG: u32 = 0xF0FDF4;

pub const DISCORD_BG: u32 = 0x5865F2;

pub const ACCENT_PRESETS: [(&str, u32); 8] = [
    ("Loom Peach", 0xEE7D52),
    ("Electric Indigo", 0x6366F1),
    ("Emerald Mint", 0x10B981),
    ("Rose Crimson", 0xF43F5E),
    ("Cobalt Sky", 0x3B82F6),
    ("Amber Gold", 0xF59E0B),
    ("Amethyst", 0xA855F7),
    ("Coral Sunset", 0xFB7185),
];

static DARK_MODE: AtomicBool = AtomicBool::new(false);
static ACCENT_RGB: AtomicU32 = AtomicU32::new(BRAND_PRIMARY);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AppearancePrefs {
    dark_mode: bool,
    accent_rgb: u32,
}

fn appearance_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)?;
    Some(home.join(".loom-desktop").join("appearance.json"))
}

pub fn load_appearance() {
    let Some(path) = appearance_path() else {
        return;
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    if let Ok(prefs) = serde_json::from_str::<AppearancePrefs>(&raw) {
        DARK_MODE.store(prefs.dark_mode, Ordering::Relaxed);
        if prefs.accent_rgb != 0 {
            ACCENT_RGB.store(prefs.accent_rgb & 0xFFFFFF, Ordering::Relaxed);
        }
    }
}

fn save_appearance() {
    let Some(path) = appearance_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let prefs = AppearancePrefs {
        dark_mode: is_dark_mode(),
        accent_rgb: current_accent_rgb(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&prefs) {
        let _ = fs::write(path, json);
    }
}

pub fn is_dark_mode() -> bool {
    DARK_MODE.load(Ordering::Relaxed)
}

pub fn set_dark_mode(dark: bool) {
    DARK_MODE.store(dark, Ordering::Relaxed);
    save_appearance();
}

pub fn current_accent_rgb() -> u32 {
    ACCENT_RGB.load(Ordering::Relaxed)
}

/// Small floating messages: dark ink on a light page, a raised surface in dark mode.
pub fn toast_colors() -> (Rgba, Rgba) {
    if is_dark_mode() { (raw_color(0x2C2C33), raw_color(0xF4F4F6)) } else { (raw_color(TEXT_PRIMARY), raw_color(0xFFFFFF)) }
}

/// The accent dyed almost black: second cloth colour, next to the accent itself.
pub fn accent_deep_rgb() -> u32 {
    let mix = |shift: u32| {
        let (a, b) = ((current_accent_rgb() >> shift) & 0xFF, (0x1A0E0Au32 >> shift) & 0xFF);
        ((a + b * 4) / 5) << shift
    };
    mix(16) | mix(8) | mix(0)
}

/// The same cloth washed out, for threads that run behind a title.
pub fn accent_washed_rgb() -> u32 {
    let mix = |shift: u32| {
        let c = (accent_deep_rgb() >> shift) & 0xFF;
        let page = if is_dark_mode() { 0x17 } else { 0xFF };
        ((c * 2 + page * 3) / 5) << shift
    };
    mix(16) | mix(8) | mix(0)
}

pub fn set_accent_rgb(accent: u32) {
    ACCENT_RGB.store(accent & 0xFFFFFF, Ordering::Relaxed);
    save_appearance();
}

#[inline]
fn blend_hex(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let r1 = ((a >> 16) & 0xFF) as f32;
    let g1 = ((a >> 8) & 0xFF) as f32;
    let b1 = (a & 0xFF) as f32;
    let r2 = ((b >> 16) & 0xFF) as f32;
    let g2 = ((b >> 8) & 0xFF) as f32;
    let b2 = (b & 0xFF) as f32;
    let r = (r1 + (r2 - r1) * t).round().clamp(0.0, 255.0) as u32;
    let g = (g1 + (g2 - g1) * t).round().clamp(0.0, 255.0) as u32;
    let b = (b1 + (b2 - b1) * t).round().clamp(0.0, 255.0) as u32;
    (r << 16) | (g << 8) | b
}

fn luminance(c: u32) -> f32 {
    let ch = |shift: u32| {
        let v = ((c >> shift) & 0xFF) as f32 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}

fn contrast(a: u32, b: u32) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Push `accent` towards black (light mode) or white (dark mode) until it reaches `ratio` on `bg`.
fn readable(accent: u32, bg: u32, ratio: f32, dark: bool) -> u32 {
    let target = if dark { 0xFFFFFF } else { 0x000000 };
    let mut c = accent;
    let mut t = 0.0;
    while t <= 0.7 && contrast(c, bg) < ratio {
        t += 0.02;
        c = blend_hex(accent, target, t);
    }
    c
}

/// Readable text colour on top of any solid accent.
pub fn on_accent_for(accent: u32) -> u32 {
    if contrast(accent, ON_ACCENT) >= contrast(accent, 0xFFFFFF) {
        ON_ACCENT
    } else {
        0xFFFFFF
    }
}

/// Mix `c` towards black.
pub fn darken(c: u32, t: f32) -> u32 {
    blend_hex(c, 0x000000, t)
}

pub fn raw_color(hex: u32) -> Rgba {
    rgb(hex)
}

pub fn resolve_rgb(hex: u32) -> u32 {
    let dark = is_dark_mode();
    let accent = current_accent_rgb();

    match hex {
        TEXT_ON_BRAND => 0xFFFFFF,
        BRAND_PRIMARY => accent,
        ON_ACCENT => on_accent_for(accent),
        ACCENT_INK => readable(accent, resolve_rgb(BRAND_TINT), 4.5, dark),
        ACCENT_DISPLAY => readable(accent, resolve_rgb(BG_WHITE), 3.3, dark),
        BG_FRAME if dark => 0x0E0E13,
        BRAND_HOVER => blend_hex(accent, 0x000000, 0.14),
        // Glossy domed accent highlights & bevels (derived dynamically from any custom accent!)
        0xF6956E | 0xF5936B | 0xF69B75 => blend_hex(accent, 0xFFFFFF, 0.22),
        0xF8A17D | 0xF79F7A | 0xFA9F7A => blend_hex(accent, 0xFFFFFF, 0.32),
        0xD8683C | 0xDF6C40 | 0xD96A40 | 0xE36B3F => blend_hex(accent, 0x000000, 0.16),
        0x9E3D18 | 0xD25B2F | 0xDC6235 => blend_hex(accent, 0x000000, 0.30),
        0xFDE0D2 => {
            if dark {
                blend_hex(accent, 0x17171D, 0.64)
            } else {
                blend_hex(accent, 0xFFFFFF, 0.78)
            }
        }
        BRAND_PEACH => {
            if dark {
                blend_hex(accent, 0x17171D, 0.52)
            } else {
                blend_hex(accent, 0xFFFFFF, 0.68)
            }
        }
        BRAND_TINT => {
            if dark {
                blend_hex(accent, 0x17171D, 0.80)
            } else {
                blend_hex(accent, 0xFFFFFF, 0.88)
            }
        }
        // Dark Mode semantic surface, border & neutral remapping
        BG_WHITE if dark => 0x17171D,
        0xFDFDFD | 0xFAFAFC if dark => 0x1B1B22,
        BG_ALABASTER | 0xF7F7FA | 0xF5F5F8 | 0xF4EFEA | 0xF7F4F0 if dark => 0x1F1F27,
        BG_SUBTLE | 0xF1F2F7 | 0xEFEFF5 if dark => 0x282832,
        BG_HOVER | 0xEAEAF0 | 0xEAEBF2 | 0xE8E8F0 | 0xEAEAF2 if dark => 0x32323E,
        0xE4E6F0 | 0xE2E2EA | 0xE2E4EE | 0xE0E2EC | 0xE4DDD5 if dark => 0x2D2D3D,
        BORDER_SUBTLE if dark => 0x2A2A35,
        BORDER_DEFAULT if dark => 0x373745,
        BORDER_STRONG | 0xD0D0DA | 0xD2D2DC | 0xC2C2CE if dark => 0x424256,
        TEXT_PRIMARY if dark => 0xF5F5FA,
        TEXT_SECONDARY if dark => 0xA4A4B4,
        TEXT_MUTED if dark => 0x9393A3,
        DANGER_BG if dark => 0x2D1418,
        DANGER_BORDER if dark => 0x5C2228,
        0xFEE2E2 if dark => 0x36161B,
        SUCCESS_BG if dark => 0x10281B,
        0xDCFCE7 if dark => 0x123020,
        _ => hex,
    }
}

pub fn color(hex: u32) -> Rgba {
    rgb(resolve_rgb(hex))
}

pub fn color_alpha(hex_rgba: u32) -> Rgba {
    rgba(hex_rgba)
}

pub fn lerp_rgb(from: u32, to: u32, t: f32) -> Rgba {
    let a = resolve_rgb(from);
    let b = resolve_rgb(to);
    rgb(blend_hex(a, b, t))
}

pub fn make_shadow(hex_rgb: u32, alpha: f32, y_offset: f32, blur: f32) -> BoxShadow {
    let resolved = if is_dark_mode() && (hex_rgb == 0x111114 || hex_rgb == 0x000000) {
        0x000000
    } else {
        resolve_rgb(hex_rgb)
    };
    let eff_alpha = if is_dark_mode() && (hex_rgb == 0x111114 || hex_rgb == 0x000000) {
        (alpha * 2.4).min(0.65)
    } else {
        alpha
    };
    let a_byte = (eff_alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    let hsla: Hsla = rgba((resolved << 8) | a_byte).into();
    BoxShadow {
        color: hsla,
        offset: point(px(0.0), px(y_offset)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
        inset: false,
    }
}

pub fn make_inset_shadow(hex_rgb: u32, alpha: f32, y_offset: f32, blur: f32) -> BoxShadow {
    let resolved = if hex_rgb == 0xFFFFFF || hex_rgb == 0x000000 {
        hex_rgb
    } else {
        resolve_rgb(hex_rgb)
    };
    let eff_alpha = if is_dark_mode() && hex_rgb == 0xFFFFFF && alpha > 0.5 {
        0.07
    } else {
        alpha
    };
    let a_byte = (eff_alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    let hsla: Hsla = rgba((resolved << 8) | a_byte).into();
    BoxShadow {
        color: hsla,
        offset: point(px(0.0), px(y_offset)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
        inset: true,
    }
}
