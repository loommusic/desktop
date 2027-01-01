//! Woven artwork, tinted with the current accent or with cover colours.
//!
//! `hero` and `band` hold thread shading in RGB and thread presence in alpha, so they are
//! multiplied by a colour and dissolve into any background. `wrapped`, `liked` and `weave` are
//! overlays composited over the accent. Mixes and genre tiles keep their own colours.
//!
//! The weave is very fine: every image is resampled once to its exact on-screen size, because
//! letting the GPU shrink it would create moiré.

use gpui::{Image, ImageSource, RenderImage};
use image::{Frame, RgbaImage, imageops};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tint {
    /// Untouched colours.
    None,
    /// Coloured thread on a transparent ground, blended left to right across four colours.
    Thread([u32; 4]),
    /// Overlay composited on a solid colour.
    Over(u32),
}

type Key = (&'static str, u32, u32, Tint);

static SCALE: AtomicU32 = AtomicU32::new(100);
static SOURCES: LazyLock<Mutex<HashMap<&'static str, Arc<RgbaImage>>>> = LazyLock::new(Mutex::default);
static CACHE: LazyLock<Mutex<HashMap<Key, Arc<RenderImage>>>> = LazyLock::new(Mutex::default);
const MAX_CACHED: usize = 160;

pub fn set_scale(scale: f32) {
    SCALE.store((scale * 100.0).round() as u32, Ordering::Relaxed);
}

fn bytes(name: &str) -> &'static [u8] {
    macro_rules! art {
        ($($n:literal),* $(,)?) => {
            match name {
                $($n => include_bytes!(concat!("../assets/woven/", $n, ".webp")).as_slice(),)*
                _ => include_bytes!("../assets/woven/weave.webp").as_slice(),
            }
        };
    }
    art!(
        "hero", "band", "wrapped", "liked", "saved", "mix1", "mix2", "mix3", "mix4", "mix5", "g_rap", "g_pop",
        "g_electronic", "g_rnb", "g_indie", "g_rock", "g_jazz", "g_classical", "g_chill", "g_focus",
    )
}

fn source(name: &'static str) -> Arc<RgbaImage> {
    let mut sources = SOURCES.lock().unwrap_or_else(|e| e.into_inner());
    sources
        .entry(name)
        .or_insert_with(|| {
            Arc::new(
                image::load_from_memory(bytes(name))
                    .map(|i| i.to_rgba8())
                    .unwrap_or_else(|_| RgbaImage::new(1, 1)),
            )
        })
        .clone()
}

fn channels(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| ((c >> s) & 0xFF) as f32)
}

/// Artwork `name` covering a `w` x `h` logical box, anchored to the right edge when cropped.
pub fn woven(name: &'static str, w: f32, h: f32, tint: Tint) -> Arc<RenderImage> {
    let scale = SCALE.load(Ordering::Relaxed) as f32 / 100.0;
    let (pw, ph) = (((w * scale).round() as u32).max(1), ((h * scale).round() as u32).max(1));
    let key = (name, pw, ph, tint);
    if let Some(hit) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return hit.clone();
    }

    let src = source(name);
    let (sw, sh) = src.dimensions();
    let fit = (pw as f32 / sw as f32).max(ph as f32 / sh as f32);
    let (cw, ch) = (
        ((pw as f32 / fit).round() as u32).clamp(1, sw),
        ((ph as f32 / fit).round() as u32).clamp(1, sh),
    );
    let centered = matches!(name, "liked" | "saved" | "weave" | "band");
    let x0 = if centered { (sw - cw) / 2 } else { sw - cw };
    let y0 = if name == "wrapped" { sh - ch } else { (sh - ch) / 2 };
    let mut im = imageops::crop_imm(src.as_ref(), x0, y0, cw, ch).to_image();

    // Tint first, premultiplied, so thread edges stay clean after resampling.
    for (x, _, p) in im.enumerate_pixels_mut() {
        let a = p[3] as f32 / 255.0;
        match tint {
            Tint::None => {}
            Tint::Thread(stops) => {
                let pos = x as f32 / cw.max(2) as f32 * 3.0;
                let i = (pos as usize).min(2);
                let (from, to, t) = (channels(stops[i]), channels(stops[i + 1]), pos - i as f32);
                for k in 0..3 {
                    let c = from[k] + (to[k] - from[k]) * t;
                    p[k] = (p[k] as f32 / 255.0 * c * a) as u8;
                }
            }
            Tint::Over(c) => {
                let under = channels(c);
                for k in 0..3 {
                    p[k] = (p[k] as f32 * a + under[k] * (1.0 - a)) as u8;
                }
                p[3] = 255;
            }
        }
    }
    let filter = if fit < 1.0 {
        imageops::FilterType::Triangle
    } else {
        imageops::FilterType::CatmullRom
    };
    let mut out = imageops::resize(&im, pw, ph, filter);
    for p in out.pixels_mut() {
        if matches!(tint, Tint::Thread(_)) && p[3] > 0 {
            for k in 0..3 {
                p[k] = (p[k] as u32 * 255 / p[3] as u32).min(255) as u8;
            }
        }
        p.0.swap(0, 2); // GPUI expects BGRA
    }

    let made = Arc::new(RenderImage::new(vec![Frame::new(out)]));
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= MAX_CACHED {
        cache.clear();
    }
    cache.insert(key, made.clone());
    made
}

static COVER_MIPS: LazyLock<Mutex<HashMap<u64, Vec<Arc<RenderImage>>>>> = LazyLock::new(Mutex::default);

/// Smaller versions of a downloaded cover, each half the size of the previous one. Without them
/// the GPU skips pixels when it shrinks a cover to a thumbnail and the result looks jagged.
/// Slow: call it off the main thread.
pub fn build_mips(encoded: &[u8]) -> Vec<Arc<RenderImage>> {
    let Ok(full) = image::load_from_memory(encoded) else {
        return Vec::new();
    };
    let mut level = full.to_rgba8();
    for p in level.pixels_mut() {
        p.0.swap(0, 2); // GPUI expects BGRA
    }
    let mut mips = Vec::new();
    while level.width().min(level.height()) >= 64 {
        level = imageops::resize(&level, level.width() / 2, level.height() / 2, imageops::FilterType::Triangle);
        if level.width() <= 640 {
            mips.push(Arc::new(RenderImage::new(vec![Frame::new(level.clone())])));
        }
    }
    mips
}

pub fn store_mips(image_id: u64, mips: Vec<Arc<RenderImage>>) {
    COVER_MIPS.lock().unwrap_or_else(|e| e.into_inner()).insert(image_id, mips);
}

/// Smallest version of `image` that still covers a `size` px square on this screen.
pub fn cover(image: &Arc<Image>, size: f32) -> ImageSource {
    let need = (size * SCALE.load(Ordering::Relaxed) as f32 / 100.0) as u32;
    COVER_MIPS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&image.id())
        .and_then(|mips| {
            mips.iter()
                .rev()
                .find(|m| {
                    let s = m.size(0);
                    i32::from(s.width).min(i32::from(s.height)) as u32 >= need
                })
                .cloned()
        })
        .map(ImageSource::from)
        .unwrap_or_else(|| image.clone().into())
}

/// Four thread colours taken from encoded cover images.
pub fn cover_stops(covers: &[Vec<u8>]) -> Option<[u32; 4]> {
    let mut colors: Vec<u32> = covers.iter().filter_map(|b| vivid_average(b)).collect();
    if colors.is_empty() {
        return None;
    }
    let n = colors.len();
    for i in n..4 {
        colors.push(colors[i % n]);
    }
    Some([colors[0], colors[1], colors[2], colors[3]])
}

fn vivid_average(encoded: &[u8]) -> Option<u32> {
    let small = image::load_from_memory(encoded).ok()?.thumbnail_exact(16, 16).to_rgb8();
    let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
    for p in small.pixels() {
        let (max, min) = (p.0.iter().max()?, p.0.iter().min()?);
        let k = 0.05 + ((max - min) as f32 / 255.0) * (*max as f32 / 255.0);
        for i in 0..3 {
            sum[i] += p[i] as f32 * k;
        }
        weight += k;
    }
    let avg = sum.map(|v| v / weight);
    let lift = (150.0 / avg[0].max(avg[1]).max(avg[2]).max(1.0)).clamp(1.0, 3.0);
    let [r, g, b] = avg.map(|v| (v * lift).min(225.0) as u32);
    Some((r << 16) | (g << 8) | b)
}
