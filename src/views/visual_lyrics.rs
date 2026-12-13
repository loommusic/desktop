use std::sync::Arc;

use gpui::{
    AnyElement, BoxShadow, FontWeight, Image, IntoElement, ObjectFit, ParentElement, Styled,
    StyledImage, div, img, linear_color_stop, linear_gradient, point, px,
};

use crate::api::{ApiLyricLine, ApiLyrics, ApiTrack};
use crate::theme::{color, color_alpha};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualLyricsMode {
    Tunnel,
    Book,
}

impl VisualLyricsMode {
    pub const ALL: [VisualLyricsMode; 2] = [VisualLyricsMode::Tunnel, VisualLyricsMode::Book];

    pub fn label(self) -> &'static str {
        match self {
            Self::Tunnel => "Tunnel",
            Self::Book => "Book",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::Tunnel => "3D Camera",
            Self::Book => "Novel Page",
        }
    }

    pub fn is_light_canvas(self) -> bool {
        matches!(self, Self::Book)
    }
}

#[derive(Clone)]
pub struct VisualWord {
    pub text: String,
    pub start_ms: f64,
    pub end_ms: f64,
    #[allow(dead_code)]
    pub line_idx: usize,
    pub syllables: Vec<(String, f64, f64)>,
}

/// Strictly verifies that the lyrics contain real word/syllable timestamps.
pub fn has_syllable_lyrics(lyrics: Option<&ApiLyrics>) -> bool {
    let Some(l) = lyrics else {
        return false;
    };
    let timed_words = l
        .synced_lines
        .iter()
        .filter(|line| !line.is_instrumental)
        .flat_map(|line| line.words.iter())
        .filter(|w| w.end_ms > w.start_ms || w.start_ms > 0)
        .count();
    timed_words >= 4
}

pub fn flatten_visual_words(lyrics: &ApiLyrics) -> Vec<VisualWord> {
    let mut out = Vec::new();
    for (line_idx, line) in lyrics.synced_lines.iter().enumerate() {
        if line.is_instrumental || line.words.is_empty() {
            continue;
        }
        let line_end = line.end_ms.unwrap_or(line.start_ms + 3000) as f64;
        for (wi, w) in line.words.iter().enumerate() {
            let trimmed = w.text.trim();
            if trimmed.is_empty() {
                continue;
            }
            let start = w.start_ms as f64;
            let next_start = line
                .words
                .get(wi + 1)
                .map(|nw| nw.start_ms as f64)
                .unwrap_or(line_end);
            let end = if w.end_ms > w.start_ms {
                w.end_ms as f64
            } else {
                next_start.max(start + 220.0)
            };
            let syllables = if !w.syllables.is_empty() {
                w.syllables
                    .iter()
                    .map(|s| {
                        (
                            s.text.clone(),
                            s.start_ms as f64,
                            s.end_ms.max(s.start_ms + 50) as f64,
                        )
                    })
                    .collect()
            } else {
                vec![(trimmed.to_string(), start, end)]
            };
            out.push(VisualWord {
                text: trimmed.to_string(),
                start_ms: start,
                end_ms: end,
                line_idx,
                syllables,
            });
        }
    }
    out
}

fn active_word_index(words: &[VisualWord], effective_ms: f64) -> Option<usize> {
    if words.is_empty() {
        return None;
    }
    words
        .iter()
        .rposition(|w| effective_ms + 40.0 >= w.start_ms)
}

/// Renders the full-viewport 120fps kinetic typography stage for `Tunnel` or `Book`.
#[allow(clippy::too_many_arguments)]
pub fn render_visual_canvas(
    mode: VisualLyricsMode,
    _track: &ApiTrack,
    lyrics: &ApiLyrics,
    effective_ms: f64,
    anim_time_s: f32,
    vw: f32,
    vh: f32,
    _base_rgb: u32,
    accent_rgbs: &[u32],
    orbs: &[Arc<Image>],
) -> AnyElement {
    let words = flatten_visual_words(lyrics);
    let scale = ((vw / 1280.0).min(vh / 800.0)).clamp(0.80, 1.50);

    match mode {
        VisualLyricsMode::Tunnel => render_tunnel_mode(
            &words,
            effective_ms,
            anim_time_s,
            vw,
            vh,
            scale,
            accent_rgbs,
            orbs,
        ),
        VisualLyricsMode::Book => render_book_mode(
            &lyrics.synced_lines,
            &words,
            effective_ms,
            anim_time_s,
            vw,
            vh,
            scale,
        ),
    }
}

// ─── Mode 1: 3D TUNNEL (True Fixed-World 3D Camera Fly-Through) ─────────────────────────
// - Every word is FROZEN at a fixed 3D world coordinate `(wx, wy, wz)` in a dark corridor.
// - Words NEVER drift or slide independently — instead, a virtual 3D CAMERA `(cam_x, cam_y, cam_z)`
//   smoothly glides forward and pans to frame each active word dead-center!
// - Because all words project through the same 3D camera, words ahead shift in true parallax
//   and stay locked in world space as the camera flies straight toward them!
// - ZERO repeated text ghosts; pure crisp Georgia serif typography + subtle album corner mist!

const TUNNEL_Z_STEP: f32 = 3.2;
const TUNNEL_FOCAL: f32 = 2.5;

#[inline]
fn word_world_pos(idx: usize) -> (f32, f32, f32) {
    let fi = idx as f32;
    // Gentle winding 3D corridor path so upcoming words sit naturally offset in depth
    let wx = (fi * 0.85).sin() * 2.1 + (fi * 1.93).cos() * 0.75;
    let wy = (fi * 0.62).cos() * 1.05 - (fi * 1.47).sin() * 0.45;
    let wz = fi * TUNNEL_Z_STEP;
    (wx, wy, wz)
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    c * c * (3.0 - 2.0 * c)
}

#[inline]
fn rgba_with_alpha(rgb: u32, alpha: f32) -> gpui::Rgba {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    color_alpha((rgb << 8) | a)
}

/// Renders a CONTINUOUS 360-degree animated Ambilight glow frame wrapping ALL 4 edges
/// (top, bottom, left, right) in the album cover's exact extracted colors while keeping the
/// center pitch-black cinema void — rendered 100% with GPU-analytic Gaussian `BoxShadow`
/// + `linear_gradient` (ZERO bitmap texture-atlas sprites, so 1px atlas bleed lines and
/// circular PNG banding are mathematically impossible!).
fn render_full_perimeter_glow(
    accent_rgbs: &[u32],
    _orbs: &[Arc<Image>],
    t: f32,
    vw: f32,
    vh: f32,
    hit_pulse: f32,
) -> Vec<AnyElement> {
    let c0 = accent_rgbs.first().copied().unwrap_or(0xA89CC8);
    let c1 = accent_rgbs.get(1).copied().unwrap_or(c0);
    let c2 = accent_rgbs.get(2).copied().unwrap_or(c0);
    let c3 = accent_rgbs.get(3).copied().unwrap_or(c1);

    // Subtle organic breathing & travelling wave intensity around the 4 borders
    let w_top = 0.16 + 0.10 * ((t * 0.72).sin() * 0.5 + 0.5) + hit_pulse * 0.06;
    let w_right = 0.22 + 0.12 * ((t * 0.72 + 1.57).sin() * 0.5 + 0.5) + hit_pulse * 0.08;
    let w_bot = 0.22 + 0.12 * ((t * 0.72 + 3.14).sin() * 0.5 + 0.5) + hit_pulse * 0.08;
    let w_left = 0.20 + 0.11 * ((t * 0.72 + 4.71).sin() * 0.5 + 0.5) + hit_pulse * 0.07;

    let band_v = (vh * 0.105).clamp(58.0, 120.0);
    let band_h = (vw * 0.09).clamp(68.0, 145.0);

    let blur_v = (vh * 0.145).clamp(88.0, 160.0);
    let blur_h = (vw * 0.125).clamp(92.0, 175.0);
    let bar_w = (vw * 0.34).clamp(240.0, 560.0);
    let bar_h = (vh * 0.36).clamp(200.0, 460.0);
    let pulse_mul = 0.85 + hit_pulse * 0.15;

    let make_glow_bar = |left_px: f32,
                         top_px: f32,
                         w_px: f32,
                         h_px: f32,
                         ox: f32,
                         oy: f32,
                         blur: f32,
                         spread: f32,
                         rgb: u32,
                         alpha: f32|
     -> AnyElement {
        div()
            .absolute()
            .left(px(left_px))
            .top(px(top_px))
            .w(px(w_px))
            .h(px(h_px))
            .rounded_full()
            .shadow(vec![BoxShadow {
                color: rgba_with_alpha(rgb, (alpha * pulse_mul).clamp(0.0, 0.85)).into(),
                offset: point(px(ox), px(oy)),
                blur_radius: px(blur),
                spread_radius: px(spread),
                inset: false,
            }])
            .into_any_element()
    };

    // Animated gliding coordinates along all 4 outer edges (bar body sits off-screen;
    // only its smooth analytic GPU Gaussian shadow washes softly onto the border!).
    let top_x1 = vw * (0.26 + 0.20 * (t * 0.52).sin()) - bar_w * 0.5;
    let top_x2 = vw * (0.74 + 0.19 * (t * 0.46 + 2.1).cos()) - bar_w * 0.5;
    let bot_x1 = vw * (0.28 + 0.20 * (t * 0.48 + 1.4).cos()) - bar_w * 0.5;
    let bot_x2 = vw * (0.72 + 0.20 * (t * 0.54 + 3.6).sin()) - bar_w * 0.5;
    let left_y1 = vh * (0.28 + 0.20 * (t * 0.44 + 0.9).sin()) - bar_h * 0.5;
    let left_y2 = vh * (0.74 + 0.18 * (t * 0.50 + 3.1).cos()) - bar_h * 0.5;
    let right_y1 = vh * (0.30 + 0.20 * (t * 0.47 + 2.5).cos()) - bar_h * 0.5;
    let right_y2 = vh * (0.72 + 0.19 * (t * 0.43 + 4.8).sin()) - bar_h * 0.5;

    vec![
        // 1. Continuous TOP edge glow band
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(band_v))
            .bg(linear_gradient(
                180.0,
                linear_color_stop(rgba_with_alpha(c0, w_top), 0.0),
                linear_color_stop(rgba_with_alpha(c0, 0.0), 1.0),
            ))
            .into_any_element(),
        // 2. Continuous BOTTOM edge glow band
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(band_v * 1.10))
            .bg(linear_gradient(
                0.0,
                linear_color_stop(rgba_with_alpha(c2, w_bot), 0.0),
                linear_color_stop(rgba_with_alpha(c2, 0.0), 1.0),
            ))
            .into_any_element(),
        // 3. Continuous LEFT edge glow band
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(px(band_h))
            .bg(linear_gradient(
                90.0,
                linear_color_stop(rgba_with_alpha(c3, w_left), 0.0),
                linear_color_stop(rgba_with_alpha(c3, 0.0), 1.0),
            ))
            .into_any_element(),
        // 4. Continuous RIGHT edge glow band
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(band_h))
            .bg(linear_gradient(
                270.0,
                linear_color_stop(rgba_with_alpha(c1, w_right), 0.0),
                linear_color_stop(rgba_with_alpha(c1, 0.0), 1.0),
            ))
            .into_any_element(),
        // 5. 8 GPU-analytic Gaussian Ambilight waves gliding cleanly around ALL 4 borders!
        make_glow_bar(top_x1, -34.0, bar_w, 24.0, 0.0, 8.0, blur_v, 10.0, c0, 0.56),
        make_glow_bar(top_x2, -34.0, bar_w, 24.0, 0.0, 8.0, blur_v, 10.0, c1, 0.52),
        make_glow_bar(
            bot_x1,
            vh + 10.0,
            bar_w,
            24.0,
            0.0,
            -8.0,
            blur_v,
            12.0,
            c2,
            0.62,
        ),
        make_glow_bar(
            bot_x2,
            vh + 10.0,
            bar_w,
            24.0,
            0.0,
            -8.0,
            blur_v,
            12.0,
            c3,
            0.58,
        ),
        make_glow_bar(-34.0, left_y1, 24.0, bar_h, 8.0, 0.0, blur_h, 12.0, c3, 0.60),
        make_glow_bar(-34.0, left_y2, 24.0, bar_h, 8.0, 0.0, blur_h, 12.0, c0, 0.56),
        make_glow_bar(
            vw + 10.0,
            right_y1,
            24.0,
            bar_h,
            -8.0,
            0.0,
            blur_h,
            12.0,
            c1,
            0.62,
        ),
        make_glow_bar(
            vw + 10.0,
            right_y2,
            24.0,
            bar_h,
            -8.0,
            0.0,
            blur_h,
            12.0,
            c2,
            0.58,
        ),
    ]
}

#[allow(clippy::too_many_arguments)]
fn render_tunnel_mode(
    words: &[VisualWord],
    effective_ms: f64,
    t: f32,
    vw: f32,
    vh: f32,
    scale: f32,
    accent_rgbs: &[u32],
    orbs: &[Arc<Image>],
) -> AnyElement {
    if words.is_empty() {
        return div()
            .size_full()
            .bg(color(0x030305))
            .flex()
            .items_center()
            .justify_center()
            .font_family("Georgia")
            .text_size(px(28.0))
            .text_color(color_alpha(0xFFFFFF55))
            .child("•  •  •")
            .into_any_element();
    }

    let cur_opt = active_word_index(words, effective_ms);
    let cur = cur_opt.unwrap_or(0);

    // Compute smooth camera target position `(cam_x, cam_y, cam_z)` in 3D world space!
    // The camera locks on word `cur` when `effective_ms` hits `word[cur].start_ms`,
    // and smoothly glides from `word[cur - 1]` -> `word[cur]` over the first ~260ms
    // (or anticipates slightly as the previous word ends) so the camera literally flies
    // from sculpture to sculpture!
    let (cam_x, cam_y, cam_z) = if cur_opt.is_none() {
        // Intro: camera approaches word 0 from down the corridor
        let first_start = words[0].start_ms.max(1.0);
        let approach = (effective_ms / first_start).clamp(0.0, 1.0) as f32;
        let (wx0, wy0, wz0) = word_world_pos(0);
        let z = wz0 - TUNNEL_FOCAL - (1.0 - smoothstep(approach)) * 6.0;
        (wx0, wy0, z)
    } else {
        let w_cur = &words[cur];
        let (wx_c, wy_c, wz_c) = word_world_pos(cur);
        let age_ms = (effective_ms - w_cur.start_ms).max(0.0) as f32;

        // Smooth camera pan-and-fly arrival from previous word to current word (240ms cubic ease-out)
        let trans_dur = if cur > 0 {
            let gap = (w_cur.start_ms - words[cur - 1].start_ms).clamp(140.0, 320.0) as f32;
            gap.min(260.0)
        } else {
            240.0
        };
        let arrive = (age_ms / trans_dur).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - arrive).powi(3);

        let (wx_prev, wy_prev, wz_prev) = if cur > 0 {
            word_world_pos(cur - 1)
        } else {
            (wx_c, wy_c, wz_c - TUNNEL_Z_STEP)
        };

        // Subtle anticipation creep during the tail of the current word toward the next word
        let dur_ms = (w_cur.end_ms - w_cur.start_ms).max(180.0) as f32;
        let hold_frac = (age_ms / dur_ms).clamp(0.0, 1.0);
        let micro_drift_z = hold_frac * 0.28;

        let cx = wx_prev + (wx_c - wx_prev) * ease;
        let cy = wy_prev + (wy_c - wy_prev) * ease;
        let cz = (wz_prev + (wz_c - wz_prev) * ease) - TUNNEL_FOCAL + micro_drift_z;
        (cx, cy, cz)
    };

    let hit_pulse = cur_opt
        .map(|ci| {
            let age_s = ((effective_ms - words[ci].start_ms).max(0.0) / 1000.0) as f32;
            (-age_s * 8.0).exp()
        })
        .unwrap_or(0.0);

    // Project fixed-world words in a deep corridor window `[cur - 1 ..= cur + 6]` through the 3D camera!
    let start_i = cur.saturating_sub(1);
    let end_i = (cur + 6).min(words.len() - 1);
    let mut projected: Vec<(f32, AnyElement)> = Vec::new();

    for idx in start_i..=end_i {
        let w = &words[idx];
        let (wx, wy, wz) = word_world_pos(idx);
        let dz = wz - cam_z;
        // Clip behind the near plane of the camera lens
        if dz <= 0.35 || dz > TUNNEL_Z_STEP * 7.2 {
            continue;
        }
        let dx = wx - cam_x;
        let dy = wy - cam_y;

        let persp = TUNNEL_FOCAL / dz;
        let sx = vw * 0.5 + dx * persp * (vw * 0.145);
        let sy = vh * 0.50 + dy * persp * (vh * 0.155);
        let font_sz = (112.0 * scale * persp).clamp(11.0, 224.0);

        let is_active = Some(idx) == cur_opt;

        // Clean depth-of-field fog:
        // - Far words ahead fade softly into the black depth of the corridor
        // - Active word at `dz ≈ TUNNEL_FOCAL` is 100% razor-sharp luminous white
        // - Past word clears cleanly before colliding with the newly focused center word!
        let opacity = if !is_active && dz < 2.35 {
            ((dz - 1.55) / 0.80).clamp(0.0, 1.0).powf(2.0) * 0.45
        } else if is_active {
            1.0
        } else {
            (TUNNEL_FOCAL / dz).powf(1.65).clamp(0.0, 0.85)
        };

        if opacity < 0.02 {
            continue;
        }

        // Keep text cleanly centered around projected `(sx, sy)` without clipping
        let box_w = (vw * 0.90).max(600.0);
        let el = div()
            .absolute()
            .left(px(sx - box_w * 0.5))
            .top(px(sy - font_sz * 0.58))
            .w(px(box_w))
            .flex()
            .justify_center()
            .opacity(opacity)
            .child(if is_active && w.syllables.len() > 1 {
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .children(w.syllables.iter().map(|(stxt, s0, _)| {
                        let lit = effective_ms + 30.0 >= *s0;
                        div()
                            .font_family("Georgia")
                            .text_size(px(font_sz))
                            .line_height(px(font_sz * 1.05))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if lit {
                                crate::theme::raw_color(0xFFFFFF)
                            } else {
                                color_alpha(0xFFFFFF80)
                            })
                            .child(stxt.clone())
                    }))
                    .into_any_element()
            } else {
                div()
                    .font_family("Georgia")
                    .text_size(px(font_sz))
                    .line_height(px(font_sz * 1.05))
                    .font_weight(if is_active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if is_active {
                        crate::theme::raw_color(0xFFFFFF)
                    } else {
                        color_alpha(0xD8DAE8CC)
                    })
                    .child(w.text.clone())
                    .into_any_element()
            })
            .into_any_element();

        projected.push((dz, el));
    }

    // Painter's algorithm: farthest `dz` drawn first, nearest `dz` drawn on top
    projected.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    // Fixed-world ambient dust motes projected through the exact same 3D camera so you FEEL forward motion!
    let cam_cell = (cam_z / 2.2).floor() as i32;
    let mut dust_layers: Vec<AnyElement> = Vec::new();
    for step in (cam_cell + 1)..=(cam_cell + 12) {
        for sub in 0..2 {
            let seed = (step as f32) * 3.17 + (sub as f32) * 19.4;
            let px_w = seed.sin() * 6.5;
            let py_w = (seed * 1.73).cos() * 4.2;
            let pz_w = (step as f32) * 2.2 + (sub as f32) * 1.1;
            let dz = pz_w - cam_z;
            if dz <= 0.6 {
                continue;
            }
            let persp = TUNNEL_FOCAL / dz;
            let sx = vw * 0.5 + (px_w - cam_x) * persp * (vw * 0.145);
            let sy = vh * 0.5 + (py_w - cam_y) * persp * (vh * 0.155);
            if sx < -10.0 || sx > vw + 10.0 || sy < -10.0 || sy > vh + 10.0 {
                continue;
            }
            let sz = (2.2 * persp).clamp(1.2, 4.5);
            let op = (TUNNEL_FOCAL / dz).clamp(0.0, 0.35) * ((dz - 0.6) / 1.4).clamp(0.0, 1.0);
            dust_layers.push(
                div()
                    .absolute()
                    .left(px(sx - sz * 0.5))
                    .top(px(sy - sz * 0.5))
                    .size(px(sz))
                    .rounded_full()
                    .bg(crate::theme::raw_color(0xFFFFFF))
                    .opacity(op)
                    .into_any_element(),
            );
        }
    }

    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(color(0x020204))
        // Continuous 360-degree animated album-cover glow hugging ALL 4 borders!
        .children(render_full_perimeter_glow(
            accent_rgbs,
            orbs,
            t * 0.95,
            vw,
            vh,
            hit_pulse,
        ))
        .children(dust_layers)
        .children(projected.into_iter().map(|(_, el)| el))
        .into_any_element()
}

// ─── Mode 2: BOOK PAGE (Exact Stop-Motion Match-Cut Book Page — TikTok 00:08–00:11!) ────
// - Every ~0.48s, the entire background novel page flips to a DIFFERENT printed book page
//   (different surrounding prose, subtle paper tone variation like photographed pages).
// - ONLY the focused active sung word stays LOCKED DEAD-CENTER on screen, updating strictly
//   word-by-word on the exact syllable timestamp, printed in bold black ink with a vivid
//   crimson-red oval ring (#DC2626) around it!

struct BookPageSpread {
    #[allow(dead_code)]
    paper_top: u32,
    #[allow(dead_code)]
    paper_bot: u32,
    top_lines: [&'static str; 5],
    center_left: &'static str,
    center_right: &'static str,
    bottom_lines: [&'static str; 5],
}

const BOOK_PAGES: &[BookPageSpread] = &[
    BookPageSpread {
        paper_top: 0xCBD4F6,
        paper_bot: 0xDCE2FA,
        top_lines: [
            "listening to the low voices behind them across the stone corridor, and",
            "the faint sound of a wooden chair being drawn slowly across the floor.",
            "It was still possible to see where the iron lantern hung above the wall,",
            "and there was already a faint pale brightness over the eastern rooftops,",
            "standing quietly, though the wind ruffled the surface of the dark canal",
        ],
        center_left: "for the very first time, left to",
        center_right: "while its faint red light remained",
        bottom_lines: [
            "steady above the narrow jetty until a sudden gust made it tremble once",
            "against the iron post. Farther away the stone towers stood nearly level",
            "with the drifting mist, and from the hillside one could already hear the",
            "distant morning bells begin to stir across the quiet water of the bay.",
            "Nobody spoke along the embankment as the folded shadows lengthened.",
        ],
    },
    BookPageSpread {
        paper_top: 0xD4DCFA,
        paper_bot: 0xC6D0F4,
        top_lines: [
            "moving slowly along the wet pavement beside the arched harbor wall,",
            "watching the grey water where the pale reflection disappeared beneath",
            "the rain that had begun again before midnight. Somewhere inside the old",
            "house a chair was drawn across the stone hearth before the small brass",
            "lantern had finally been taken away through the narrow hallway door,",
        ],
        center_left: "as though the hour had held",
        center_right: "in the shadow of the western",
        bottom_lines: [
            "houses along the lower quay. For a long while only the wind ruffled the",
            "surface of the basin where the silver light folded for the first time.",
            "As the sky grew paler above the slate roofs they gathered their coats",
            "near the doorway without a word and walked down toward the wooden steps",
            "where the moored boats rocked gently against the dark timber pilings.",
        ],
    },
    BookPageSpread {
        paper_top: 0xC4CEF2,
        paper_bot: 0xD8DFFA,
        top_lines: [
            "It was on the third evening that the boats came back through the mist",
            "carrying the heavy crates. The greater part of the lower town lay quiet",
            "along the wet pavement. They made no sound as they passed slowly under",
            "the dark branches beneath the trees. Only a single window stayed lit at",
            "the corner of the square while the rain drifted across the iron railings",
        ],
        center_left: "silent beneath the trees,",
        center_right: "and then the rain began again.",
        bottom_lines: [
            "There were several narrow paths leading down from the upper garden wall,",
            "though the gate itself was of no great size and half hidden by wet ivy.",
            "In the morning they carried the wooden boxes down to the stone steps",
            "while the cold river moved steadily beneath the arches of the bridge.",
            "Farther up the slope a chimney sent a thin pale thread into the sky.",
        ],
    },
    BookPageSpread {
        paper_top: 0xD9E0FC,
        paper_bot: 0xCBD4F6,
        top_lines: [
            "A thin veil of fog hung over the avenue where the tall streetlamps",
            "burned pale against the damp cobbles. No one stood beside the iron gate",
            "any longer, yet the upper shutter remained half open to the cold night",
            "air, letting the distant murmur of the harbor drift across the wooden",
            "floorboards of the empty room where the folded letters lay untouched",
        ],
        center_left: "waiting quietly beside the",
        center_right: "before the hour had fully passed.",
        bottom_lines: [
            "Across the stone courtyard a single latch clicked softly in the breeze,",
            "and the amber glow behind the curtain vanished before the bell struck.",
            "Down by the railway bridge the last lantern swayed once in the wind and",
            "settled back into the stillness of the sleeping town. Nothing moved on",
            "the gravel path except the drifting leaves along the base of the wall.",
        ],
    },
    BookPageSpread {
        paper_top: 0xC8D2F5,
        paper_bot: 0xDDE3FB,
        top_lines: [
            "By midnight the wind had turned toward the valley, bringing the faint",
            "scent of cedar and wet stone through the open shutters. On the desk by",
            "the folded maps a small glass lamp still flickered softly, casting long",
            "uneven shadows across the tall shelves where the old leather volumes",
            "stood in quiet rows. She paused on the landing to hear the distant clock",
        ],
        center_left: "lingering softly across the",
        center_right: "long after the footsteps faded.",
        bottom_lines: [
            "Outside the tall glass panes, low clouds drifted slowly across the pale",
            "moon while the harbor bells answered one another across the dark water.",
            "Somewhere beyond the orchard a train whistle echoed faintly through the",
            "valley before fading into the steady patter of rain upon the slate roof.",
            "They stood together near the threshold watching the wet street gleam.",
        ],
    },
    BookPageSpread {
        paper_top: 0xD2DAF9,
        paper_bot: 0xC5CFF3,
        top_lines: [
            "The pages lay open beneath the reading lamp as the evening settled into",
            "a deep and unhurried stillness. Beyond the low garden wall the tall",
            "cypresses swayed gently against the twilight sky, and far down the road",
            "the dim glow of a passing lantern disappeared quietly around the bend.",
            "Inside the study only the soft turn of paper broke the quiet air while",
        ],
        center_left: "marked in ink upon the",
        center_right: "until the pale dawn returned.",
        bottom_lines: [
            "Along the ridge the first cold wind stirred the grass beside the path,",
            "and from the harbor came the low creak of ropes tightening in the tide.",
            "He folded the corner of the sheet and set the brass weight beside the",
            "inkwell, listening to the rain ease to a whisper against the shutters.",
            "The square below remained empty save for the sheen of the wet stones.",
        ],
    },
    BookPageSpread {
        paper_top: 0xCCD5F7,
        paper_bot: 0xDFE5FC,
        top_lines: [
            "Near the eastern pier the fog bell sounded twice across the still bay,",
            "its low note rolling past the shuttered warehouses and up the narrow",
            "stone stairs. A solitary figure crossed the footbridge with a coat",
            "collar turned up against the drizzle, pausing halfway to watch the pale",
            "streamers of mist curl beneath the iron span and vanish into the dark",
        ],
        center_left: "echoing quietly through the",
        center_right: "across the silver surface below.",
        bottom_lines: [
            "At the far end of the lane a baker's window threw a square of warm gold",
            "onto the slick cobblestones. No cart had passed since evening, and the",
            "narrow awnings dripped steadily onto the flagstones in an even rhythm.",
            "Above the gables the first faint break in the clouds showed a cool blue",
            "depth where a single star lingered before disappearing into the light.",
        ],
    },
    BookPageSpread {
        paper_top: 0xD6DDFB,
        paper_bot: 0xC7D1F4,
        top_lines: [
            "He opened the battered notebook to the middle chapter where the margins",
            "were crowded with pencil marks made years earlier on the northern train.",
            "Outside, the station platform lay damp and nearly deserted beneath the",
            "tall iron canopy, and a cold draught swept down the empty track from",
            "the tunnel mouth, rattling the loose timetable boards against the wall",
        ],
        center_left: "written clearly between the",
        center_right: "before the signal turned green.",
        bottom_lines: [
            "A porter wheeled a wooden barrow past the waiting room doors, its iron",
            "rims ringing sharply on the concrete. Inside the carriage the windows",
            "were misted along their lower edges, framing the blurred yellow lamps",
            "of the sidings as the engine exhaled a slow plume of white steam into",
            "the chill air and began to move almost imperceptibly out of the yard.",
        ],
    },
    BookPageSpread {
        paper_top: 0xD0D7F6,
        paper_bot: 0xDDE3FA,
        top_lines: [
            "From the upper balcony one could follow the curve of the river road all",
            "the way past the stone mill to the dark line of pines along the crest.",
            "Every evening at dusk the shutters of the pharmacy were bolted one by",
            "one, leaving only the narrow strip of warm amber light beneath the oak",
            "doorway where the stray cat slept curled beside the brass umbrella stand",
        ],
        center_left: "glowing faintly through the",
        center_right: "until the last bell died away.",
        bottom_lines: [
            "Higher up the steep lane a bicycle leaned against the plastered wall,",
            "its chrome spokes catching the pale wash of the corner lamp. Footsteps",
            "echoed twice on the cobbles, hesitated near the fountain, and turned",
            "down the covered arcade where the iron gates stood half ajar to the",
            "cool breeze rising off the water after the long afternoon of rain.",
        ],
    },
    BookPageSpread {
        paper_top: 0xC9D2F3,
        paper_bot: 0xD6DDF8,
        top_lines: [
            "The library smelled faintly of cedar drawers and old linen bindings",
            "stacked three deep along the gallery rail. A ladder rested on brass",
            "rollers beside the tall arched window overlooking the botanical glass",
            "house, where condensation traced slow silver threads down each pane",
            "while the curator arranged the stamped index cards in neat timber trays",
        ],
        center_left: "preserved in silence among",
        center_right: "pages no one had opened since",
        bottom_lines: [
            "the winter of the great flood. On the oak table lay a magnifying lens",
            "and a folded chart of the coastline marked with faded vermilion ink.",
            "Through the corridor came the muffled chime of the hallway pendulum",
            "counting out the quarter hour, followed by the soft creak of floorboards",
            "as someone crossed the reading room toward the spiral iron staircase.",
        ],
    },
    BookPageSpread {
        paper_top: 0xD7DFFA,
        paper_bot: 0xC8D1F4,
        top_lines: [
            "At daybreak the fishermen sorted their coiled nets along the granite",
            "steps while the lighthouse lamp still revolved slowly against the grey",
            "horizon. Gulls wheeled low over the breakwater, their sharp cries lost",
            "in the steady rush of surf against the outer pilings. A blue kettle",
            "sang inside the wooden boathouse where the tide tables hung on a nail",
        ],
        center_left: "drifting outward toward the",
        center_right: "before the morning wind rose.",
        bottom_lines: [
            "Two skiffs pushed clear of the slipway, their oars dipping cleanly into",
            "the glassy swell as the town behind them began to wake window by window.",
            "Smoke curled straight upward from the bakery chimney near the quay,",
            "and across the channel the low headland emerged slowly out of the silver",
            "haze like the hull of an anchored vessel waiting for the turning tide.",
        ],
    },
    BookPageSpread {
        paper_top: 0xCED6F7,
        paper_bot: 0xDCE2FB,
        top_lines: [
            "Inside the watchmaker's workshop a dozen brass pendulums kept slightly",
            "different versions of the evening, ticking in an intricate chorus behind",
            "the frosted shopfront glass. Tiny springs and ruby bearings glinted on",
            "the green baize mat beneath the hooded green lamp as rain drummed softly",
            "against the copper awning overhanging the narrow cobbled street below",
        ],
        center_left: "measured carefully against",
        center_right: "a quiet rhythm in the dark.",
        bottom_lines: [
            "He set down the fine tweezers and wound the silver pocket case three",
            "turns until the balance wheel caught with a crisp, steady heartbeat.",
            "Across the square the theatre doors opened onto the damp pavement and",
            "umbrellas bloomed in small clusters beneath the glowing marquee before",
            "scattering down the side streets toward the waiting tramway shelter.",
        ],
    },
];

fn render_book_mode(
    _lines: &[ApiLyricLine],
    words: &[VisualWord],
    effective_ms: f64,
    anim_time_s: f32,
    vw: f32,
    vh: f32,
    scale: f32,
) -> AnyElement {
    let cur_word_idx = active_word_index(words, effective_ms);
    let active_word_text = cur_word_idx
        .map(|i| words[i].text.clone())
        .unwrap_or_else(|| "…".to_string());

    // Fast, crisp stop-motion match-cut cadence: flips the entire background book page every ~105ms
    // (~9.5 pages/second!) using prime-step indexing so consecutive frames ALWAYS feel electric & fresh!
    let clock_ms = if effective_ms > 1.0 {
        effective_ms
    } else {
        (anim_time_s as f64) * 1000.0
    };
    let time_flip = (clock_ms / 105.0).floor() as usize;
    let word_seed = cur_word_idx.unwrap_or(0);
    let flip_id = time_flip.wrapping_mul(5).wrapping_add(word_seed.wrapping_mul(7));
    let page = &BOOK_PAGES[flip_id % BOOK_PAGES.len()];

    // Energetic stop-motion camera micro-framing on every 105ms page flip
    let jitter_x = (((flip_id as f32) * 2.71).sin() * 56.0).round();
    let zoom_var = 0.91 + (((flip_id as f32) * 1.93).cos() * 0.5 + 0.5) * 0.17;

    let base_font = ((vw * 0.0265).min(vh * 0.046)).clamp(20.0, 40.0);
    let bg_font_sz = (base_font * zoom_var).clamp(18.0, 44.0);
    let line_h = (bg_font_sz * 1.46).round();
    let prose_ink = color(0x3D3A35); // Authentic warm charcoal-sepia printed book ink

    // Real-time highlighter swipe + punchy word impact!
    let word_age_ms = cur_word_idx
        .map(|i| (effective_ms - words[i].start_ms).max(0.0) as f32)
        .unwrap_or(999.0);
    let word_dur_ms = cur_word_idx
        .map(|i| (words[i].end_ms - words[i].start_ms).clamp(110.0, 420.0) as f32)
        .unwrap_or(200.0);
    // Crisp left-to-right marker swipe across the word as it is sung!
    let swipe_raw = (word_age_ms / (word_dur_ms * 0.55).clamp(75.0, 150.0)).clamp(0.0, 1.0);
    let swipe_pct = 1.0 - (1.0 - swipe_raw).powi(3);
    // Snappy elastic impact pop on the focused word
    let word_pop = 1.0 + 0.14 * (-word_age_ms / 55.0).exp();
    let focus_sz = base_font * 1.18 * word_pop;

    let render_bg_line = |text: &'static str, op: f32| {
        div()
            .w_full()
            .h(px(line_h))
            .overflow_hidden()
            .whitespace_nowrap()
            .flex()
            .items_center()
            .justify_center()
            .pl(px(jitter_x.max(0.0)))
            .pr(px((-jitter_x).max(0.0)))
            .opacity(op)
            .font_family("Georgia")
            .text_size(px(bg_font_sz))
            .line_height(px(line_h))
            .font_weight(FontWeight::NORMAL)
            .text_color(prose_ink)
            .child(text)
    };

    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(color(0xEFEAE0))
        // Layer 1: REAL Macro-Photographed Vintage Book Paper Texture (cellulose fibers & grain!)
        .child(
            img("images/book-paper.jpg")
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Cover),
        )
        // Steady warm ambient paper wash (no flashing between frames)
        .child(div().absolute().inset_0().bg(color_alpha(0xFBF6EB18)))
        // Subtle steady book-page edge vignette on both left & right margins
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(px((vw * 0.11).clamp(70.0, 170.0)))
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(color_alpha(0x1C17101E), 0.0),
                    linear_color_stop(color_alpha(0x1C171000), 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px((vw * 0.11).clamp(70.0, 170.0)))
                .bg(linear_gradient(
                    270.0,
                    linear_color_stop(color_alpha(0x1C17101E), 0.0),
                    linear_color_stop(color_alpha(0x1C171000), 1.0),
                )),
        )
        // Full-Bleed Dense Book Page Stack with Active Word LOCKED Dead-Center!
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .px(px(14.0))
                // 5 Dense Book Lines ABOVE center (rapidly flipping stop-motion pages)
                .child(render_bg_line(page.top_lines[0], 0.48))
                .child(render_bg_line(page.top_lines[1], 0.66))
                .child(render_bg_line(page.top_lines[2], 0.78))
                .child(render_bg_line(page.top_lines[3], 0.88))
                .child(render_bg_line(page.top_lines[4], 0.94))
                // THE CENTER MATCH-CUT LINE:
                // Left prose (right-aligned) + DEAD-CENTER HIGHLIGHTED WORD + Right prose (left-aligned)
                .child(
                    div()
                        .w_full()
                        .h(px(line_h * 1.18))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .gap(px(bg_font_sz * 0.34))
                        // Left sentence fragment
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .flex()
                                .justify_end()
                                .font_family("Georgia")
                                .text_size(px(bg_font_sz))
                                .line_height(px(line_h))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(prose_ink)
                                .child(page.center_left),
                        )
                        // DEAD-CENTER ACTIVE WORD WITH REAL STABILO HIGHLIGHTER SWIPE (ZERO PILL!)
                        .child(
                            div()
                                .relative()
                                .flex_shrink_0()
                                .px(px(8.0 * scale))
                                .py(px(1.0))
                                // Real translucent chisel-tip highlighter ink stroke sweeping left -> right!
                                .child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .bottom(px(3.0 * scale))
                                        .h(px(focus_sz * 0.78))
                                        .w(gpui::relative(swipe_pct))
                                        .rounded(px(3.0))
                                        .bg(linear_gradient(
                                            180.0,
                                            linear_color_stop(color_alpha(0xFDE047D8), 0.0),
                                            linear_color_stop(color_alpha(0xFACC15E8), 1.0),
                                        )),
                                )
                                // Crisp deep-ink bold Georgia word sitting right on top of the highlighter!
                                .child(
                                    div()
                                        .relative()
                                        .font_family("Georgia")
                                        .text_size(px(focus_sz))
                                        .line_height(px(focus_sz * 1.12))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(color(0x11100D))
                                        .child(active_word_text),
                                ),
                        )
                        // Right sentence fragment
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .flex()
                                .justify_start()
                                .font_family("Georgia")
                                .text_size(px(bg_font_sz))
                                .line_height(px(line_h))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(prose_ink)
                                .child(page.center_right),
                        ),
                )
                // 5 Dense Book Lines BELOW center
                .child(render_bg_line(page.bottom_lines[0], 0.94))
                .child(render_bg_line(page.bottom_lines[1], 0.88))
                .child(render_bg_line(page.bottom_lines[2], 0.78))
                .child(render_bg_line(page.bottom_lines[3], 0.66))
                .child(render_bg_line(page.bottom_lines[4], 0.48)),
        )
        // Soft natural top & bottom book-page vignette
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(64.0))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(color_alpha(0x1E1A1426), 0.0),
                    linear_color_stop(color_alpha(0x1E1A1400), 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(80.0))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(color_alpha(0x1E1A1400), 0.0),
                    linear_color_stop(color_alpha(0x1E1A1432), 1.0),
                )),
        )
        .into_any_element()
}

/// Renders a crisp mini visual preview card for `Tunnel` or `Book` inside the Studio Tools picker.
pub fn render_mode_preview_swatch(mode: VisualLyricsMode) -> AnyElement {
    match mode {
        VisualLyricsMode::Tunnel => div()
            .relative()
            .w_full()
            .h(px(74.0))
            .rounded(px(11.0))
            .overflow_hidden()
            .bg(color(0x030306))
            // 4-sided rim glow preview
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(11.0))
                    .border_2()
                    .border_color(color_alpha(0xC4B5FD88)),
            )
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(1.0))
            .child(
                div()
                    .pl(px(28.0))
                    .font_family("Georgia")
                    .text_size(px(9.0))
                    .text_color(color_alpha(0xFFFFFF44))
                    .child("on my"),
            )
            .child(
                div()
                    .font_family("Georgia")
                    .text_size(px(22.0))
                    .line_height(px(24.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(crate::theme::raw_color(0xFFFFFF))
                    .child("grind"),
            )
            .into_any_element(),
        VisualLyricsMode::Book => div()
            .relative()
            .w_full()
            .h(px(74.0))
            .rounded(px(11.0))
            .overflow_hidden()
            .bg(crate::theme::raw_color(0xEFEAE0))
            .border_1()
            .border_color(crate::theme::raw_color(0xD8D1C2))
            .child(
                img("images/book-paper.jpg")
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(11.0))
                    .object_fit(ObjectFit::Cover),
            )
            .child(
                div()
                    .relative()
                    .size_full()
                    .px(px(10.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(2.0))
                    .child(
                        div()
                            .font_family("Georgia")
                            .text_size(px(8.5))
                            .text_color(color(0x4F4A42))
                            .child("drawn across the stone floor"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .font_family("Georgia")
                                    .text_size(px(9.0))
                                    .text_color(color(0x4F4A42))
                                    .child("away"),
                            )
                            .child(
                                div()
                                    .px(px(5.0))
                                    .rounded(px(2.0))
                                    .bg(color_alpha(0xFDE047D8))
                                    .font_family("Georgia")
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(color(0x11100D))
                                    .child("wonder"),
                            )
                            .child(
                                div()
                                    .font_family("Georgia")
                                    .text_size(px(9.0))
                                    .text_color(color(0x4F4A42))
                                    .child("in the"),
                            ),
                    )
                    .child(
                        div()
                            .font_family("Georgia")
                            .text_size(px(8.5))
                            .text_color(color(0x4F4A42))
                            .child("wind ruffled the surface of"),
                    ),
            )
            .into_any_element(),
    }
}
