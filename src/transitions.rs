//! Mixed playlists: one song flows into the next, the way a DJ does it.
//!
//! `analyze` finds tempo, beats, key and where the music really starts and ends. `plan` picks where
//! the two songs meet, on a bar line and away from the singing. `render` builds the whole passage
//! ahead of time, so playback only has to read it. Everything is counted in frames at `RATE`.

use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

pub const RATE: u32 = 44_100;
const R: f64 = RATE as f64;
pub type Frame = [f32; 2];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Auto,
    Fade,
    Blend,
    Rise,
    Echo,
    /// The songs just follow each other.
    Off,
}

impl Style {
    pub const ALL: [Style; 6] = [Style::Auto, Style::Blend, Style::Rise, Style::Fade, Style::Echo, Style::Off];

    pub fn label(self) -> &'static str {
        match self {
            Style::Auto => "Auto",
            Style::Fade => "Fade",
            Style::Blend => "Blend",
            Style::Rise => "Rise",
            Style::Echo => "Echo",
            Style::Off => "None",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Style::Auto => "Loom picks what suits these two songs.",
            Style::Fade => "One goes down while the other comes up.",
            Style::Blend => "Both play together, and the bass changes hands halfway.",
            Style::Rise => "The next song opens up from its highs to its bass.",
            Style::Echo => "The song leaves in an echo and the next one drops in.",
            Style::Off => "No transition between these two songs.",
        }
    }
}

/// How the volume of both songs moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Volume {
    Crossfade,
    Smooth,
    Overlap,
    Cut,
}

/// Which song has the bass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bass {
    Both,
    Swap,
    EndSwap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    Nothing,
    HighPass,
    LowPass,
    Echo,
}

impl Volume {
    pub const ALL: [Volume; 4] = [Volume::Crossfade, Volume::Smooth, Volume::Overlap, Volume::Cut];

    pub fn label(self) -> &'static str {
        match self {
            Volume::Crossfade => "Crossfade",
            Volume::Smooth => "Smooth",
            Volume::Overlap => "Overlap",
            Volume::Cut => "Cut",
        }
    }
}

impl Bass {
    pub const ALL: [Bass; 3] = [Bass::Both, Bass::Swap, Bass::EndSwap];

    pub fn label(self) -> &'static str {
        match self {
            Bass::Both => "Flat",
            Bass::Swap => "Bass swap",
            Bass::EndSwap => "End bass swap",
        }
    }
}

impl Effect {
    pub const ALL: [Effect; 4] = [Effect::Nothing, Effect::HighPass, Effect::LowPass, Effect::Echo];

    pub fn label(self) -> &'static str {
        match self {
            Effect::Nothing => "None",
            Effect::HighPass => "High pass",
            Effect::LowPass => "Low pass",
            Effect::Echo => "Echo",
        }
    }
}

/// What a transition is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    pub volume: Volume,
    pub bass: Bass,
    pub effect: Effect,
}

/// Where everything stands at one moment: first song, then second. Volume and bass go from 0 to 1
/// (untouched), the effect from 0 (none) to 1.
pub struct Shape {
    pub volume: [f32; 2],
    pub bass: [f32; 2],
    pub effect: [f32; 2],
}

impl Mix {
    /// At `x`, from 0 to 1 across a passage of `beats` beats.
    pub fn shape(self, x: f64, beats: f64) -> Shape {
        let volume = match self.volume {
            Volume::Crossfade => {
                let (s, c) = (x as f32 * PI / 2.0).sin_cos();
                [c, s]
            }
            Volume::Smooth => [1.0 - ease((x - 0.62) / 0.38), ease(x / 0.4)],
            Volume::Overlap => [1.0 - ease((x - 0.86) / 0.14), ease(x / 0.1)],
            Volume::Cut => if x < 0.5 { [1.0, 0.0] } else { [0.0, 1.0] },
        };
        // The bass changes hands on a bar line, within a beat.
        let swap = |at: f64| {
            let t = ease((x - at) * beats + 0.5);
            [1.0 - t, t]
        };
        let bass = match self.bass {
            Bass::Both => [1.0; 2],
            Bass::Swap => swap(0.5),
            Bass::EndSwap => swap(0.75),
        };
        let part = |from: f64, to: f64| ((x - from) / (to - from)).clamp(0.0, 1.0) as f32;
        let effect = match self.effect {
            Effect::Nothing => [0.0; 2],
            Effect::HighPass => [part(0.7, 1.0), 1.0 - part(0.0, 0.7)],
            Effect::LowPass => [part(0.35, 1.0), 1.0 - part(0.0, 0.6)],
            Effect::Echo => {
                let at = self.throw();
                [if x < at { part(at - 0.12, at) } else { 1.0 - 0.8 * part(at, 1.0) }, 0.0]
            }
        };
        Shape { volume, bass, effect }
    }

    /// Where the first song is thrown into the echo.
    fn throw(self) -> f64 {
        if self.volume == Volume::Cut { 0.5 } else { 0.62 }
    }
}

impl Style {
    /// What the style is made of.
    fn mix(self) -> Mix {
        let (volume, bass, effect) = match self {
            Style::Blend => (Volume::Smooth, Bass::Swap, Effect::Nothing),
            Style::Rise => (Volume::Overlap, Bass::EndSwap, Effect::HighPass),
            Style::Echo => (Volume::Cut, Bass::Both, Effect::Echo),
            _ => (Volume::Crossfade, Bass::Both, Effect::Nothing),
        };
        Mix { volume, bass, effect }
    }
}

/// What the user asked for between two songs. `bars` 0 lets Loom decide, and the style gives
/// whatever was not picked by hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub style: Style,
    pub bars: u32,
    pub volume: Option<Volume>,
    pub bass: Option<Bass>,
    pub effect: Option<Effect>,
}

impl Choice {
    pub fn by_hand(&self) -> bool {
        self.volume.is_some() || self.bass.is_some() || self.effect.is_some()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Analysis {
    pub frames: u64,
    pub bpm: f32,
    /// How clearly the beat stands out near the start and near the end. Above `STEADY` it can be followed.
    pub steady_in: f32,
    pub steady_out: f32,
    /// A bar line near the start and one near the end, in seconds.
    pub bar_in: f64,
    pub bar_out: f64,
    /// Where the music starts and ends, without silence nor the last seconds of a fade-out.
    pub start: f64,
    pub end: f64,
    /// Camelot number 1-12, and whether the key is major (B) or minor (A).
    pub key: u8,
    pub major: bool,
    /// Loudness, 0-255, `WAVE_RATE` times per second.
    pub wave: Vec<u8>,
    /// The same, `DETAIL_RATE` times per second, to be drawn.
    #[serde(default)]
    pub detail: Vec<u8>,
    /// `EARS` when it was heard. Anything older is listened to again.
    #[serde(default)]
    pub ears: u8,
}

/// Goes up when `analyze` hears better.
pub const EARS: u8 = 1;

pub const STEADY: f32 = 1.9;
pub const WAVE_RATE: f64 = 10.0;
pub const DETAIL_RATE: f64 = 50.0;

impl Analysis {
    pub fn camelot(&self) -> String {
        format!("{}{}", self.key, if self.major { 'B' } else { 'A' })
    }

    fn secs(&self) -> f64 {
        self.frames as f64 / R
    }
}

/// Neighbours on the Camelot wheel sound right together.
fn keys_agree(a: &Analysis, b: &Analysis) -> bool {
    let gap = (a.key as i32 - b.key as i32).rem_euclid(12);
    if a.major == b.major { matches!(gap, 0 | 1 | 11) } else { gap == 0 }
}

// ─── Analysis ───────────────────────────────────────────────────────────────

/// In-place radix-2 FFT. `re.len()` is a power of two.
fn fft(re: &mut [f32], im: &mut [f32], twiddle: &[(f32, f32)]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (half, step) = (len / 2, n / len);
        for start in (0..n).step_by(len) {
            for k in 0..half {
                let (wr, wi) = twiddle[k * step];
                let (p, q) = (start + k, start + k + half);
                let (tr, ti) = (re[q] * wr - im[q] * wi, re[q] * wi + im[q] * wr);
                re[q] = re[p] - tr;
                im[q] = im[p] - ti;
                re[p] += tr;
                im[p] += ti;
            }
        }
        len *= 2;
    }
}

struct Spectrum {
    window: Vec<f32>,
    twiddle: Vec<(f32, f32)>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Spectrum {
    fn new(n: usize) -> Self {
        Self {
            window: (0..n).map(|i| 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos()).collect(),
            twiddle: (0..n / 2).map(|i| (TAU * i as f32 / n as f32).sin_cos()).map(|(s, c)| (c, -s)).collect(),
            re: vec![0.0; n],
            im: vec![0.0; n],
        }
    }

    /// Magnitude of bin `k` after this is `self.mag(k)`.
    fn run(&mut self, x: &[f32]) {
        for (i, w) in self.window.iter().enumerate() {
            self.re[i] = x[i] * w;
            self.im[i] = 0.0;
        }
        fft(&mut self.re, &mut self.im, &self.twiddle);
    }

    fn mag(&self, k: usize) -> f32 {
        self.re[k].hypot(self.im[k])
    }
}

const DOWN: usize = 4;
const LOW_RATE: f32 = RATE as f32 / DOWN as f32;
const HOP: usize = 128;
/// Onset values per second.
const ENV_RATE: f64 = LOW_RATE as f64 / HOP as f64;

fn percentile(values: &[f32], p: f32) -> f32 {
    let mut v = values.to_vec();
    v.sort_by(f32::total_cmp);
    v.get(((v.len().max(1) - 1) as f32 * p) as usize).copied().unwrap_or(0.0)
}

/// How strongly something starts at each instant: whole spectrum, and bass alone.
fn onsets(mono: &[f32]) -> (Vec<f32>, Vec<f32>) {
    const N: usize = 512;
    let mut spec = Spectrum::new(N);
    let mut last = vec![0.0f32; N / 2];
    let (mut all, mut low) = (Vec::new(), Vec::new());
    for at in (0..mono.len().saturating_sub(N)).step_by(HOP) {
        spec.run(&mono[at..at + N]);
        let (mut a, mut b) = (0.0, 0.0);
        for (k, prev) in last.iter_mut().enumerate().skip(1) {
            let m = (1.0 + 30.0 * spec.mag(k)).ln();
            let rise = (m - *prev).max(0.0);
            *prev = m;
            a += rise;
            if k <= 7 {
                b += rise;
            }
        }
        all.push(a);
        low.push(b);
    }
    // Each against its own surroundings, so that quiet passages count too.
    let clean = |v: Vec<f32>| -> Vec<f32> {
        let reach = (ENV_RATE * 0.25) as usize;
        let mut sum = vec![0.0f64; v.len() + 1];
        for (i, x) in v.iter().enumerate() {
            sum[i + 1] = sum[i] + *x as f64;
        }
        let out: Vec<f32> = (0..v.len())
            .map(|i| {
                let (p, q) = (i.saturating_sub(reach), (i + reach + 1).min(v.len()));
                (v[i] - ((sum[q] - sum[p]) / (q - p) as f64) as f32).max(0.0)
            })
            .collect();
        let mean = (out.iter().sum::<f32>() / out.len().max(1) as f32).max(1e-6);
        out.into_iter().map(|x| (x / mean).min(12.0)).collect()
    };
    (clean(all), clean(low))
}

fn at(v: &[f32], i: f64) -> f32 {
    let k = i.floor();
    let t = (i - k) as f32;
    let g = |j: f64| if j >= 0.0 { v.get(j as usize).copied().unwrap_or(0.0) } else { 0.0 };
    g(k) * (1.0 - t) + g(k + 1.0) * t
}

fn tempo(env: &[f32]) -> f32 {
    let n = env.len();
    let mean = env.iter().sum::<f32>() / n.max(1) as f32;
    let max_lag = (ENV_RATE * 60.0 / 60.0 * 4.0) as usize + 2;
    let acf: Vec<f32> = (0..max_lag)
        .map(|lag| {
            (0..n.saturating_sub(lag)).map(|i| (env[i] - mean) * (env[i + lag] - mean)).sum::<f32>()
                / n.saturating_sub(lag).max(1) as f32
        })
        .collect();
    let mut best = (f32::MIN, 120.0f32);
    for i in 0..=230 {
        let bpm = 65.0 + i as f32 * 0.5;
        let lag = ENV_RATE * 60.0 / bpm as f64;
        let sum = at(&acf, lag) + 0.6 * at(&acf, lag * 2.0) + 0.4 * at(&acf, lag * 4.0) + 0.3 * at(&acf, lag * 0.5);
        let taste = (-0.5 * ((bpm / 115.0).log2() / 0.75).powi(2)).exp();
        if sum * taste > best.0 {
            best = (sum * taste, bpm);
        }
    }
    // The pulse of the whole song, to a few hundredths of a beat per minute.
    let pulse = |bpm: f64| -> f64 {
        [1.0, 2.0].iter().map(|h| {
            let w = std::f64::consts::TAU * bpm * h / 60.0 / ENV_RATE;
            let (s, c) = w.sin_cos();
            let (mut x, mut y, mut re, mut im) = (1.0f64, 0.0f64, 0.0f64, 0.0f64);
            for e in env {
                re += *e as f64 * x;
                im += *e as f64 * y;
                (x, y) = (x * c - y * s, x * s + y * c);
            }
            re.hypot(im)
        }).sum()
    };
    let (mut centre, mut step) = (best.1 as f64, 0.2);
    for _ in 0..3 {
        centre = (-8..=8)
            .map(|i| centre + i as f64 * step)
            .map(|b| (pulse(b), b))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(centre, |p| p.1);
        step /= 6.0;
    }
    // Most songs are made on a whole tempo.
    if (centre - centre.round()).abs() < 0.04 { centre.round() as f32 } else { centre as f32 }
}

/// Bar line inside `from..to` (seconds) and how clear the beat is there.
fn bar_line(all: &[f32], low: &[f32], bpm: f32, from: f64, to: f64) -> (f64, f32) {
    let beat = ENV_RATE * 60.0 / bpm as f64;
    let (a, b) = ((from * ENV_RATE).max(0.0), (to * ENV_RATE).min(all.len() as f64));
    let beats = ((b - a) / beat).floor() as usize;
    if beats < 8 {
        return (from, 0.0);
    }
    let score = |phase: f64| -> f32 {
        (0..beats).map(|k| { let i = a + phase + k as f64 * beat; at(all, i) + at(low, i) }).sum::<f32>() / beats as f32
    };
    let steps = (beat * 2.0) as usize;
    let scores: Vec<f32> = (0..steps).map(|i| score(i as f64 * 0.5)).collect();
    let top = (0..steps).max_by(|x, y| scores[*x].total_cmp(&scores[*y])).unwrap_or(0);
    let mean = (scores.iter().sum::<f32>() / steps as f32).max(1e-3);
    let phase = top as f64 * 0.5;
    // The first beat of a bar carries the most weight.
    let weight = |q: usize| -> f32 {
        let hits: Vec<f32> = (q..beats).step_by(4).map(|k| {
            let i = a + phase + k as f64 * beat;
            at(low, i) * 1.5 + at(all, i)
        }).collect();
        hits.iter().sum::<f32>() / hits.len().max(1) as f32
    };
    let one = (0..4).max_by(|x, y| weight(*x).total_cmp(&weight(*y))).unwrap_or(0);
    // A frame of the envelope looks at what is under its window, half of it ahead.
    let centre = 256.0 / LOW_RATE as f64;
    ((a + phase + one as f64 * beat) / ENV_RATE + centre, scores[top] / mean)
}

fn key(mono: &[f32]) -> (u8, bool) {
    const N: usize = 4096;
    let mut spec = Spectrum::new(N);
    let mut chroma = [0.0f32; 12];
    for from in (0..mono.len().saturating_sub(N)).step_by(N) {
        spec.run(&mono[from..from + N]);
        let mut one = [0.0f32; 12];
        for k in 22..500 {
            let hz = k as f32 * LOW_RATE / N as f32;
            let pitch = 69.0 + 12.0 * (hz / 440.0).log2();
            one[(pitch.round() as i32).rem_euclid(12) as usize] += spec.mag(k);
        }
        let sum = one.iter().sum::<f32>();
        if sum > 1.0 {
            for (c, o) in chroma.iter_mut().zip(one) {
                *c += o / sum;
            }
        }
    }
    // Krumhansl's profiles: how much each degree belongs to a major or a minor key.
    const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let fit = |profile: &[f32; 12], root: usize| -> f32 {
        let (mp, mc) = (profile.iter().sum::<f32>() / 12.0, chroma.iter().sum::<f32>() / 12.0);
        let (mut xy, mut xx, mut yy) = (0.0, 0.0, 1e-9);
        for i in 0..12 {
            let (x, y) = (profile[i] - mp, chroma[(i + root) % 12] - mc);
            xy += x * y;
            xx += x * x;
            yy += y * y;
        }
        xy / (xx * yy).sqrt()
    };
    let (root, major, _) = (0..12)
        .flat_map(|r| [(r, true, fit(&MAJOR, r)), (r, false, fit(&MINOR, r))])
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .unwrap_or((0, true, 0.0));
    // C major is 8B, and each fifth up adds one. A minor shares its number with C major.
    let tonic = if major { root } else { (root + 3) % 12 };
    (((tonic * 7 + 7) % 12 + 1) as u8, major)
}

pub fn analyze(pcm: &[Frame]) -> Analysis {
    let mono: Vec<f32> = pcm
        .chunks_exact(DOWN)
        .map(|c| c.iter().map(|f| f[0] + f[1]).sum::<f32>() / (2 * DOWN) as f32)
        .collect();
    let secs = pcm.len() as f64 / R;

    const SLICE: f64 = 0.05;
    let per = (LOW_RATE as f64 * SLICE) as usize;
    let rms: Vec<f32> = mono.chunks(per).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let smooth: Vec<f32> = (0..rms.len())
        .map(|i| {
            let w = &rms[i.saturating_sub(4)..(i + 5).min(rms.len())];
            w.iter().sum::<f32>() / w.len() as f32
        })
        .collect();
    // A slice holds a whole number of frames: its real length keeps long songs in time.
    let real = per as f64 / LOW_RATE as f64;
    let usual = percentile(&smooth, 0.7).max(1e-5);
    let start = rms.iter().position(|r| *r > usual * 0.12).unwrap_or(0) as f64 * real;
    let end = smooth.iter().rposition(|r| *r > usual * 0.32).map_or(secs, |i| ((i + 1) as f64 * real).min(secs));

    let (all, low) = onsets(&mono);
    let bpm = tempo(&all.iter().zip(&low).map(|(a, b)| a + b).collect::<Vec<_>>());
    // The beat is looked for where the song is in full swing, not in a quiet opening or ending.
    let span = (4.0 / real) as usize;
    let full: Vec<bool> = smooth.chunks(span).map(|c| c.iter().sum::<f32>() / c.len() as f32 > usual * 0.5).collect();
    let moment = |i: usize| (i * span) as f64 * real;
    let from = full.iter().position(|f| *f).map_or(start, |i| moment(i).clamp(start, start + 20.0));
    let to = full.iter().rposition(|f| *f).map_or(end, |i| moment(i + 1).clamp(end - 30.0, end));
    let (bar_in, steady_in) = bar_line(&all, &low, bpm, from, (from + 32.0).min(secs));
    let (bar_out, steady_out) = bar_line(&all, &low, bpm, (to - 40.0).max(0.0), to);
    let (key, major) = key(&mono);

    let peak = percentile(&rms, 0.98).max(1e-5);
    let wave = rms
        .chunks((1.0 / SLICE / WAVE_RATE).round() as usize)
        .map(|c| ((c.iter().copied().fold(0.0, f32::max) / peak).min(1.0) * 255.0) as u8)
        .collect();
    let per = LOW_RATE as f64 / DETAIL_RATE;
    let tops: Vec<f32> = (0..(mono.len() as f64 / per) as usize)
        .map(|i| mono[(i as f64 * per) as usize..((i + 1) as f64 * per) as usize].iter().fold(0.0, |m: f32, x| m.max(x.abs())))
        .collect();
    let top = percentile(&tops, 0.99).max(1e-5);
    let detail = tops.iter().map(|t| ((t / top).min(1.0) * 255.0) as u8).collect();
    Analysis { frames: pcm.len() as u64, bpm, steady_in, steady_out, bar_in, bar_out, start, end, key, major, wave, detail, ears: EARS }
}

/// How far the beats of `b` come after those of `a`, in seconds, with the likeness there and as is.
pub fn beat_lag(a: &[Frame], b: &[Frame], beat: f64) -> (f64, f32, f32) {
    let env = |x: &[Frame]| {
        let mono: Vec<f32> = x
            .chunks_exact(DOWN)
            .map(|c| c.iter().map(|f| f[0] + f[1]).sum::<f32>() / (2 * DOWN) as f32)
            .collect();
        let (all, low) = onsets(&mono);
        all.iter().zip(&low).map(|(a, b)| a + b - 2.0).collect::<Vec<f32>>()
    };
    let (a, b) = (env(a), env(b));
    let norm = (a.iter().map(|x| x * x).sum::<f32>() * b.iter().map(|x| x * x).sum::<f32>()).sqrt().max(1e-6);
    let like = |lag: i64| -> f32 {
        let at = |i: usize| usize::try_from(i as i64 + lag).ok().and_then(|k| b.get(k)).copied().unwrap_or(0.0);
        a.iter().enumerate().map(|(i, x)| x * at(i)).sum::<f32>() / norm
    };
    let half = (beat / R * ENV_RATE / 2.0) as i64;
    let best = (-half..=half).map(|l| (l, like(l))).max_by(|x, y| x.1.total_cmp(&y.1)).unwrap_or((0, 0.0));
    (best.0 as f64 / ENV_RATE, best.1, like(0))
}

// ─── Plan ───────────────────────────────────────────────────────────────────

/// When the singing ends in the first song and starts in the second, in seconds, when lyrics tell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Voices {
    pub out_ends: Option<f64>,
    pub in_starts: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub style: Style,
    pub mix: Mix,
    pub bars: u32,
    /// Frame of the first song where the passage starts, and its length.
    pub out: u64,
    pub len: u64,
    /// Where the second song starts, in seconds. Below zero it waits.
    pub b_in: f64,
    /// Speed of the second song while both play, and the time it takes to come back to its own.
    pub ratio: f64,
    pub settle: u64,
    /// Frames in one beat of the first song.
    pub beat: f64,
}

impl Plan {
    /// Length in beats.
    pub fn beats(&self) -> f64 {
        self.len as f64 / self.beat
    }

    /// Frames in the whole passage, back to normal speed and with room for an echo to die away.
    fn total(&self, min_len: usize) -> usize {
        let echo = if self.mix.effect == Effect::Echo { self.len as f64 * self.mix.throw() + self.beat * 7.0 } else { 0.0 };
        ((self.len + self.settle) as usize).max(echo as usize).max(min_len)
    }

    /// How much of the second song `render` reads.
    pub fn b_frames(&self, min_len: usize) -> usize {
        let long = self.total(min_len) as f64;
        (self.b_in.max(0.0) * R + long * self.ratio.max(1.0)) as usize + RATE as usize
    }
}

/// Brings `b` next to `a` by halving or doubling: 70 and 140 share the same beat.
fn nearest_tempo(a: f32, b: f32) -> f32 {
    [b * 0.5, b, b * 2.0].into_iter().min_by(|x, y| (x / a).ln().abs().total_cmp(&(y / a).ln().abs())).unwrap_or(b)
}

/// Loudness of a song over time, 1 being its usual loudness.
struct Loudness {
    /// Running total of `wave`, each value capped at 1.
    sums: Vec<f32>,
}

impl Loudness {
    fn of(song: &Analysis) -> Self {
        let mut all = song.wave.clone();
        all.sort_unstable();
        let usual = all.get(all.len() * 7 / 10).copied().unwrap_or(1).max(1) as f32;
        let mut sums = vec![0.0; song.wave.len() + 1];
        for (i, v) in song.wave.iter().enumerate() {
            sums[i + 1] = sums[i] + (*v as f32 / usual).min(1.0);
        }
        Self { sums }
    }

    /// Seconds of full sound between two moments: a quiet one counts for less, silence for nothing.
    fn music(&self, from: f64, to: f64) -> f64 {
        if self.sums.len() == 1 {
            return (to - from).max(0.0);
        }
        let last = self.sums.len() - 1;
        let at = |t: f64| {
            let i = (t.max(0.0) * WAVE_RATE).min(last as f64);
            let k = (i as usize).min(last - 1);
            lerp(self.sums[k], self.sums[k + 1], (i - k as f64) as f32) as f64
        };
        ((at(to) - at(from)) / WAVE_RATE).max(0.0)
    }

    fn level(&self, from: f64, to: f64) -> f64 {
        self.music(from, to) / (to - from).max(1e-6)
    }
}

/// How much is missing for this level to sound full, from 0 to 1.
fn hole(level: f64) -> f64 {
    (1.0 - level / 0.75).max(0.0)
}

/// Goes through the places where the songs can meet, and the styles and lengths left open, and keeps
/// what sounds best: no hole in the sound, no voice over another, and as little music lost as
/// possible. Costs are in seconds: one second of silence weighs more than one of music left out.
pub fn plan(a: &Analysis, b: &Analysis, voices: Voices, choice: Choice) -> Option<Plan> {
    weigh(a, b, voices, choice).map(|(_, plan)| plan)
}

/// The best plan, and its cost.
fn weigh(a: &Analysis, b: &Analysis, voices: Voices, choice: Choice) -> Option<(f64, Plan)> {
    /// How far from the end, or from the start, the songs may meet, and the full music this may cost.
    const LEAVE: (f64, f64) = (32.0, 7.0);
    const ENTER: (f64, f64) = (18.0, 5.0);
    if choice.style == Style::Off || a.secs() < 40.0 || b.secs() < 40.0 {
        return None;
    }
    let near = (a.bpm / nearest_tempo(a.bpm, b.bpm)) as f64;
    let (steady_out, steady_in) = (a.steady_out > STEADY, b.steady_in > STEADY);
    let on_beat = steady_out && steady_in && (0.92..=1.08).contains(&near);
    let agree = keys_agree(a, b);
    let beat = 60.0 / a.bpm as f64;
    let (bar, bar_b) = (beat * 4.0, 240.0 / b.bpm as f64);
    let (loud_a, loud_b) = (Loudness::of(a), Loudness::of(b));

    // Bar lines where the first song can be gone, and what this leaves out.
    let latest = (a.end + bar).min(a.secs());
    let line = if steady_out { a.bar_out + ((latest - a.bar_out) / bar).floor() * bar } else { a.end };
    let sung_until = voices.out_ends.filter(|v| *v < a.secs());
    let exits: Vec<(f64, f64)> = (0..)
        .map(|k| line - k as f64 * bar)
        .take_while(|at| *at > a.end - LEAVE.0)
        .filter_map(|at| {
            let lost = loud_a.music(at, a.end);
            let unsung = sung_until.map_or(0.0, |v| loud_a.music(at, v));
            (lost <= LEAVE.1).then_some((at, lost * 0.5 + unsung * 2.0))
        })
        .collect();
    // Bar lines where the second one can come in.
    let line = if steady_in { b.bar_in + ((b.start - 0.08 - b.bar_in) / bar_b).ceil() * bar_b } else { b.start };
    let entries: Vec<(f64, f64)> = (-1..)
        .map(|k| line + k as f64 * bar_b)
        .take_while(|at| *at < b.start + ENTER.0)
        .filter_map(|at| {
            let lost = loud_b.music(b.start, at);
            let unsung = voices.in_starts.map_or(0.0, |v| (at - v + 0.3).max(0.0));
            (at >= 0.0 && lost <= ENTER.1 && unsung < bar_b).then_some((at, lost * 0.5 + unsung * 3.0))
        })
        .collect();

    // Two beats that do not go together, if both are heard.
    let fight = !on_beat && steady_out && steady_in;
    let styles: Vec<(Style, Mix)> = match choice.style {
        Style::Auto => {
            let mut all: Vec<_> = [Style::Blend, Style::Rise, Style::Echo, Style::Fade].map(|s| (s, s.mix())).into();
            // The first song stays up while a quiet beginning comes in under it.
            all.push((Style::Fade, Mix { volume: Volume::Smooth, ..Style::Fade.mix() }));
            all
        }
        one => vec![(one, one.mix())],
    };
    let mut best: Option<(f64, Plan)> = None;
    for (style, base) in styles {
        let mix = Mix {
            volume: choice.volume.unwrap_or(base.volume),
            bass: choice.bass.unwrap_or(base.bass),
            effect: choice.effect.unwrap_or(base.effect),
        };
        let cut = mix.volume == Volume::Cut;
        // How well the style suits these two songs, wherever they meet.
        let taste = match style {
            _ if choice.style != Style::Auto => 0.0,
            Style::Blend if on_beat => if agree { 0.0 } else { 3.0 },
            Style::Rise if on_beat => if agree { 1.0 } else { 0.0 },
            Style::Echo if steady_out => if on_beat { 2.5 } else { 0.0 },
            Style::Fade if on_beat => 4.0,
            Style::Fade => 1.0,
            _ => continue,
        };
        let lengths: &[(u32, f64)] = match choice.bars {
            0 if cut => &[(2, 0.0)],
            0 if style == Style::Blend => &[(8, 0.0), (4, 0.8), (2, 2.5)],
            0 if style == Style::Rise => &[(4, 0.0), (8, 0.3), (2, 1.5)],
            0 => &[(4, 0.0), (2, 0.6), (8, 0.5)],
            n => &[(n, 0.0)],
        };
        let ratio = if on_beat && !cut { near } else { 1.0 };
        for &(bars, short) in lengths {
            let len = (bars as f64 * bar).min(a.secs() * 0.4).min((b.secs() - b.start) * 0.4);
            let half = if cut { len * 0.5 } else { 0.0 };
            let long = if choice.bars == 0 { (len - 20.0).max(0.0) * 0.3 } else { 0.0 };
            // Volumes in the middle of each beat.
            let steps = (len / beat).round().max(1.0);
            let step = len / steps;
            let volumes: Vec<[f64; 2]> =
                (0..steps as usize).map(|k| mix.shape((k as f64 + 0.5) / steps, steps).volume.map(f64::from)).collect();
            for &(end, gone) in &exits {
                let mut out = end - len;
                if steady_out {
                    // Only a length cut short can fall beside a bar line.
                    out = a.bar_out + ((out - a.bar_out) / bar + 0.01).floor() * bar;
                }
                if out < a.secs() * 0.4 {
                    continue;
                }
                let fixed = taste + short + long + gone;
                if best.as_ref().is_some_and(|b| b.0 <= fixed) {
                    continue;
                }
                let first: Vec<f64> = volumes
                    .iter()
                    .enumerate()
                    .map(|(k, v)| v[0] * loud_a.level(out + k as f64 * step, out + (k + 1) as f64 * step))
                    .collect();
                // An echo needs something to throw.
                let thrown = if mix.effect == Effect::Echo {
                    let at = out + len * mix.throw();
                    hole(loud_a.level(at - 2.0 * beat, at)) * 5.0
                } else {
                    0.0
                };
                for &(from, skipped) in &entries {
                    let mut cost = fixed + skipped + thrown;
                    let mut both = 0.0;
                    for (k, v) in volumes.iter().enumerate() {
                        let t = k as f64 * step;
                        let t_b = from + (t - half) * ratio;
                        let second = v[1] * loud_b.level(t_b, t_b + step * ratio);
                        cost += hole(first[k].hypot(second)) * step * 2.5;
                        if fight {
                            cost += (first[k].min(second) - 0.15).max(0.0) * step * 1.5;
                        }
                        let sings_a = sung_until.is_some_and(|s| out + t + step * 0.5 < s) && v[0] > 0.35;
                        let sings_b = voices.in_starts.is_some_and(|s| t_b + step * 0.5 > s) && v[1] > 0.35;
                        if sings_a && sings_b {
                            both += step;
                        }
                    }
                    cost += (both - bar * 0.5).max(0.0) * 1.5;
                    // The second song must hold by itself once it is alone.
                    let alone = from + (len - half) * ratio;
                    cost += (0..4)
                        .map(|k| alone + k as f64 * bar_b)
                        .map(|t| hole(loud_b.level(t, t + bar_b)) * bar_b * 0.6)
                        .sum::<f64>();
                    if best.as_ref().is_none_or(|b| cost < b.0) {
                        let settle = if (ratio - 1.0).abs() > 0.0005 { 8.0 } else { 0.0 };
                        best = Some((cost, Plan {
                            style,
                            mix,
                            bars,
                            out: (out * R).round() as u64,
                            len: (len * R).round() as u64,
                            // On a cut, the second song drops in halfway, on its first beat.
                            b_in: from - half,
                            ratio,
                            settle: (settle * R) as u64,
                            beat: beat * R,
                        }));
                    }
                }
            }
        }
    }
    best
}

// ─── Order ──────────────────────────────────────────────────────────────────

/// A song of a playlist to be put in order.
pub struct Listed<'a> {
    pub song: &'a Analysis,
    pub voices: Voices,
    /// Main artist: the same one twice in a row is better avoided.
    pub artist: &'a str,
}

/// How far apart two songs are, before looking at where they could meet.
fn distance(a: &Listed, b: &Listed) -> f64 {
    let (x, y) = (a.song, b.song);
    let gap = ((x.bpm / nearest_tempo(x.bpm, y.bpm)) as f64).ln().abs();
    let tempo = if x.steady_out <= STEADY || y.steady_in <= STEADY {
        3.0
    } else if gap <= 0.08 {
        gap * 20.0
    } else {
        5.0 + (gap * 5.0).min(2.0)
    };
    let steps = (x.key as i32 - y.key as i32).rem_euclid(12);
    let key = match (x.major == y.major, steps.min(12 - steps)) {
        (true, 0) => 0.0,
        (true, 1) => 0.4,
        (true, 2) => 2.0,
        (false, 0) => 0.5,
        (false, 1) => 1.5,
        _ => 3.5,
    };
    tempo + key + if a.artist == b.artist { 1.5 } else { 0.0 }
}

/// The order in which each song mixes best into the next one. Takes a few seconds for long lists.
pub fn mix_order(songs: &[Listed], choice: Choice) -> Vec<usize> {
    /// For each song, how many of the closest ones are looked at in detail.
    const CLOSE: usize = 8;
    let n = songs.len();
    if n < 3 {
        return (0..n).collect();
    }
    let choice = if choice.style == Style::Off { Choice::default() } else { choice };
    let row = |i: usize| -> Vec<f64> {
        let far: Vec<f64> = songs.iter().map(|b| distance(&songs[i], b)).collect();
        let mut near: Vec<usize> = (0..n).filter(|j| *j != i).collect();
        near.sort_by(|x, y| far[*x].total_cmp(&far[*y]));
        let mut row: Vec<f64> = far.iter().map(|d| d + 4.0).collect();
        for &j in near.iter().take(CLOSE) {
            let voices = Voices { out_ends: songs[i].voices.out_ends, in_starts: songs[j].voices.in_starts };
            row[j] = far[j] + weigh(songs[i].song, songs[j].song, voices, choice).map_or(12.0, |w| w.0.min(12.0));
        }
        row
    };
    let workers = std::thread::available_parallelism().map_or(2, |c| c.get() / 2).clamp(1, 6);
    let costs: Vec<Vec<f64>> = std::thread::scope(|s| {
        let size = n.div_ceil(workers);
        let parts: Vec<_> = (0..n)
            .step_by(size)
            .map(|from| {
                let row = &row;
                s.spawn(move || (from..(from + size).min(n)).map(row).collect::<Vec<_>>())
            })
            .collect();
        parts.into_iter().flat_map(|p| p.join().expect("a song could not be compared")).collect()
    });
    let total = |path: &[usize]| path.windows(2).map(|w| costs[w[0]][w[1]]).sum::<f64>();

    // From a few starting points, always on to the closest song left. The best one is then improved.
    let mut path: Vec<usize> = (0..n)
        .step_by(n.div_ceil(12))
        .map(|start| {
            let mut left: Vec<usize> = (0..n).filter(|i| *i != start).collect();
            let mut path = vec![start];
            while !left.is_empty() {
                let last = path[path.len() - 1];
                let k = (0..left.len()).min_by(|x, y| costs[last][left[*x]].total_cmp(&costs[last][left[*y]])).unwrap_or(0);
                path.push(left.remove(k));
            }
            path
        })
        .min_by(|x, y| total(x).total_cmp(&total(y)))
        .unwrap_or_default();

    // Moves stretches of songs to wherever they fit better, as long as something gets better.
    let edge = |a: Option<&usize>, b: Option<&usize>| a.zip(b).map_or(0.0, |(a, b)| costs[*a][*b]);
    for _ in 0..40 {
        let mut better = false;
        for size in 1..=(n / 2).min(24) {
            let mut i = 0;
            while i + size <= n {
                let before = i.checked_sub(1).map(|k| &path[k]);
                let (first, last, after) = (&path[i], &path[i + size - 1], path.get(i + size));
                let gain = edge(before, Some(first)) + edge(Some(last), after) - edge(before, after);
                let mut best = (1e-6, None);
                // Between `k - 1` and `k`.
                for k in (0..=n).filter(|k| *k < i || *k > i + size) {
                    let (p, q) = (k.checked_sub(1).map(|k| &path[k]), path.get(k));
                    let saved = gain - (edge(p, Some(first)) + edge(Some(last), q) - edge(p, q));
                    if saved > best.0 {
                        best = (saved, Some(k));
                    }
                }
                if let Some(k) = best.1 {
                    if k < i { path[k..i + size].rotate_right(size) } else { path[i..k].rotate_left(size) }
                    better = true;
                }
                i += 1;
            }
        }
        if !better {
            break;
        }
    }
    path
}

// ─── Render ─────────────────────────────────────────────────────────────────

/// Compares the real beats of both songs where they meet, and moves the second one if it would fall
/// beside, on the off-beat for example.
pub fn tighten(a: &[Frame], b: &[Frame], p: &mut Plan) {
    if p.mix.volume == Volume::Cut || !matches!(p.style, Style::Blend | Style::Rise) {
        return;
    }
    let len = p.len as usize;
    let side: Vec<Frame> = (0..len).map(|i| cubic(b, p.b_in * R + i as f64 * p.ratio)).collect();
    let (lag, best, now) = beat_lag(&a[..len.min(a.len())], &side, p.beat);
    if best > 0.25 && best > now * 1.3 && p.b_in + lag > 0.0 {
        p.b_in += lag * p.ratio;
    }
}

/// Second-order filter, run twice for a steep slope.
#[derive(Default, Clone, Copy)]
struct Filter {
    c: [f32; 5],
    z: [[[f32; 2]; 2]; 2],
}

impl Filter {
    /// Keeps what is above `hz`, or below when `low`.
    fn tune(&mut self, hz: f32, low: bool) {
        let w = TAU * hz.clamp(10.0, 18_000.0) / RATE as f32;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * 0.7071);
        let a0 = 1.0 + alpha;
        let (side, middle) = if low { ((1.0 - c) / 2.0, 1.0 - c) } else { ((1.0 + c) / 2.0, -(1.0 + c)) };
        self.c = [side / a0, middle / a0, side / a0, -2.0 * c / a0, (1.0 - alpha) / a0];
    }

    fn run(&mut self, f: Frame) -> Frame {
        let [b0, b1, b2, a1, a2] = self.c;
        let mut out = f;
        for stage in &mut self.z {
            for (x, z) in out.iter_mut().zip(stage.iter_mut()) {
                let y = b0 * *x + z[0];
                z[0] = b1 * *x - a1 * y + z[1];
                z[1] = b2 * *x - a2 * y;
                *x = y;
            }
        }
        out
    }
}

fn ease(x: f64) -> f32 {
    let x = x.clamp(0.0, 1.0) as f32;
    x * x * (3.0 - 2.0 * x)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Catmull-Rom between frames.
pub fn cubic(pcm: &[Frame], pos: f64) -> Frame {
    if pos < 0.0 {
        return [0.0; 2];
    }
    let i = pos as usize;
    let t = (pos - i as f64) as f32;
    let g = |k: usize| pcm.get(k).copied().unwrap_or([0.0; 2]);
    if t == 0.0 {
        return g(i);
    }
    let (p, q, r, s) = (g(i.saturating_sub(1)), g(i), g(i + 1), g(i + 2));
    std::array::from_fn(|c| {
        0.5 * (2.0 * q[c]
            + (r[c] - p[c]) * t
            + (2.0 * p[c] - 5.0 * q[c] + 4.0 * r[c] - s[c]) * t * t
            + (3.0 * q[c] - p[c] - 3.0 * r[c] + s[c]) * t * t * t)
    })
}

pub struct Passage {
    pub pcm: Vec<Frame>,
    /// From this frame on, the second song is the one being listened to.
    pub lead: usize,
    /// Position in the second song (frames) every `MARK` frames of the passage.
    pub marks: Vec<f64>,
    /// Frame of the second song that follows the passage.
    pub resume: u64,
}

pub const MARK: usize = 1024;

impl Passage {
    pub fn b_at(&self, frame: f64) -> f64 {
        let i = (frame / MARK as f64).max(0.0);
        let k = (i as usize).min(self.marks.len().saturating_sub(2));
        let (p, q) = (self.marks[k], self.marks[k + 1]);
        (p + (q - p) * (i - k as f64)).max(0.0)
    }
}

/// `a` starts at `p.out`, `b` at its very beginning.
/// `min_len` makes the passage run at least that long, the second song going on alone at the end.
pub fn render(a: &[Frame], b: &[Frame], p: &Plan, min_len: usize) -> Passage {
    let len = p.len as usize;
    let total = p.total(min_len);
    let half = len / 2;
    let throw = (len as f64 * p.mix.throw()) as usize;
    let echoes = p.mix.effect == Effect::Echo;
    let mut pcm = Vec::with_capacity(total);
    let mut marks = Vec::with_capacity(total / MARK + 2);
    // Without bass, then through the effect: one of each per song.
    let (mut thin, mut swept) = ([Filter::default(); 2], [Filter::default(); 2]);
    thin.iter_mut().for_each(|f| f.tune(200.0, false));
    let beats = p.beats();
    let delay = (p.beat * 0.75) as usize;
    let mut echo: Vec<Frame> = vec![[0.0; 2]; if echoes { delay.max(1) } else { 1 }];
    let mut pos = p.b_in * R;
    if p.ratio == 1.0 {
        // No need to guess between frames when the speed does not change.
        pos = pos.round();
    }

    for n in 0..total {
        if n % MARK == 0 {
            marks.push(pos);
        }
        let x = n as f64 / len as f64;
        let fa = if n < len { a.get(n).copied().unwrap_or([0.0; 2]) } else { [0.0; 2] };
        let fb = cubic(b, pos);

        let mut s = if n < len {
            p.mix.shape(x, beats)
        } else {
            Shape { volume: [0.0, 1.0], bass: [1.0; 2], effect: [0.0; 2] }
        };
        if n < len && p.mix.volume == Volume::Cut {
            // Too quick to be heard as a fade, slow enough not to click.
            let cut = ease((n as f64 - half as f64) / (R * 0.012) + 1.0);
            s.volume = [1.0 - cut, cut];
        }
        let mut thrown = [0.0; 2];
        let mut both = [fa, fb];
        for (i, f) in both.iter_mut().enumerate() {
            let bare = thin[i].run(*f);
            if i == 0 {
                thrown = bare;
            }
            *f = std::array::from_fn(|c| lerp(bare[c], f[c], s.bass[i]));
            if matches!(p.mix.effect, Effect::HighPass | Effect::LowPass) && n < len {
                let low = p.mix.effect == Effect::LowPass;
                if n % 32 == 0 {
                    let (rest, full): (f32, f32) = match (low, i) {
                        (true, _) => (18_000.0, 350.0),
                        (false, 0) => (20.0, 900.0),
                        (false, _) => (20.0, 1800.0),
                    };
                    swept[i].tune(rest * (full / rest).powf(s.effect[i]), low);
                }
                let wet = ease(s.effect[i] as f64 / 0.08);
                let through = swept[i].run(*f);
                *f = std::array::from_fn(|c| lerp(f[c], through[c], wet));
            }
        }
        // Two songs at full volume are louder than one.
        let [ga, gb] = s.volume;
        let trim = 1.0 / (ga * ga + gb * gb).sqrt().max(1.0);
        let mut out: Frame = std::array::from_fn(|c| trim * (ga * both[0][c] + gb * both[1][c]));

        if echoes {
            // The last beats before the throw keep coming back, thinner and quieter.
            let slot = n % echo.len();
            let back = echo[slot];
            let feed = if n + delay >= throw && n < throw { ga } else { 0.0 };
            let gone = 1.0 - ease((n as f64 - throw as f64 - p.beat * 2.0) / (p.beat * 5.0));
            let wet = if n < throw { 0.0 } else { 0.62 * gone };
            for c in 0..2 {
                echo[slot][c] = thrown[c] * feed + back[c] * 0.58;
                out[c] += back[c] * wet;
            }
        }
        // Rounds off the rare peak instead of letting it crackle.
        for v in &mut out {
            if v.abs() > 0.95 && n < len + RATE as usize * 4 {
                *v = v.signum() * (0.95 + 0.05 * ((v.abs() - 0.95) / 0.05).tanh());
            }
        }
        pcm.push(out);

        let back = ease((n as f64 - len as f64) / (p.settle.max(1)) as f64) as f64;
        pos += if n < len { p.ratio } else { p.ratio + (1.0 - p.ratio) * back };
    }
    marks.push(pos);
    marks.push(pos + MARK as f64);
    Passage { pcm, lead: half, marks, resume: pos.round().max(0.0) as u64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kick on each beat (louder on the first), hats between, and a chord.
    pub fn song(bpm: f64, secs: f64, lead_in: f64, chord: [f32; 3]) -> Vec<Frame> {
        let beat = 60.0 / bpm;
        let mut noise = 1u32;
        (0..(secs * R) as usize)
            .map(|i| {
                let t = i as f64 / R - lead_in;
                if t < 0.0 || t > secs - lead_in - 1.0 {
                    return [0.0; 2];
                }
                let k = (t / beat).floor();
                let since = (t - k * beat) as f32;
                let loud = if k as u64 % 4 == 0 { 0.75 } else { 0.45 };
                let kick = loud * (-since * 18.0).exp() * (TAU * 60.0 * since).sin();
                let off = ((t / beat + 0.5).fract() * beat) as f32;
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hat = 0.1 * (-off * 60.0).exp() * (noise as f32 / u32::MAX as f32 - 0.5);
                let tone: f32 = chord.iter().map(|hz| 0.04 * (TAU * hz * (t as f32 % 100.0)).sin()).sum();
                [kick + hat + tone; 2]
            })
            .collect()
    }

    const A_MINOR: [f32; 3] = [220.0, 261.63, 329.63];
    const E_MAJOR_FLAT: [f32; 3] = [311.13, 392.0, 466.16];

    fn off_grid(t: f64, bpm: f64, origin: f64, beats: f64) -> f64 {
        let n = (t - origin) * bpm / 60.0 / beats;
        (n - n.round()).abs() * beats * 60.0 / bpm
    }

    #[test]
    fn hears_tempo_bars_and_key() {
        for (bpm, lead_in) in [(92.0, 1.3), (124.0, 0.4), (143.5, 2.0)] {
            let a = analyze(&song(bpm, 90.0, lead_in, A_MINOR));
            assert!((a.bpm as f64 - bpm).abs() < 0.06, "{bpm} heard as {}", a.bpm);
            assert!(off_grid(a.bar_in, bpm, lead_in, 4.0) < 0.02, "bar in {bpm}: {}", off_grid(a.bar_in, bpm, lead_in, 4.0));
            assert!(off_grid(a.bar_out, bpm, lead_in, 4.0) < 0.03, "bar out {bpm}: {}", off_grid(a.bar_out, bpm, lead_in, 4.0));
            assert!(a.steady_in > STEADY && a.steady_out > STEADY, "{} {}", a.steady_in, a.steady_out);
            assert!((a.start - lead_in).abs() < 0.15 && (a.end - 89.0).abs() < 0.5, "{} {}", a.start, a.end);
            assert_eq!(a.camelot(), "8A");
        }
    }

    #[test]
    fn beats_of_both_songs_fall_together() {
        let (sa, sb) = (song(120.0, 80.0, 0.5, A_MINOR), song(125.0, 80.0, 1.1, A_MINOR));
        let (a, b) = (analyze(&sa), analyze(&sb));
        let p = plan(&a, &b, Voices::default(), Choice::default()).unwrap();
        assert_eq!((p.style, p.bars), (Style::Blend, 8));
        assert!((p.ratio - 0.96).abs() < 0.001);
        let m = render(&sa[p.out as usize..], &sb, &p, 0);
        // Each beat of the first song meets a beat of the second one.
        for k in 0..32 {
            let n = k as f64 * p.beat;
            assert!(off_grid(p.out as f64 / R + n / R, 120.0, 0.5, 1.0) < 0.03);
            assert!(off_grid(m.b_at(n) / R, 125.0, 1.1, 1.0) < 0.04, "beat {k}");
        }
        // Enters as the first song, leaves as the second one at its own speed.
        for i in 0..50 {
            assert!((m.pcm[i][0] - sa[p.out as usize + i][0]).abs() < 0.01);
            let last = m.pcm.len() - 1 - i;
            assert!((m.pcm[last][0] - sb[m.resume as usize - 1 - i][0]).abs() < 0.05);
        }
        assert!(m.pcm.iter().all(|f| f[0].abs() <= 1.0 && f[0].is_finite()));
    }

    #[test]
    fn every_style_keeps_the_level_and_lands_right() {
        let (sa, sb) = (song(100.0, 70.0, 0.0, A_MINOR), song(100.0, 70.0, 0.0, A_MINOR));
        let (a, b) = (analyze(&sa), analyze(&sb));
        let level = |f: &[Frame]| (f.iter().map(|x| x[0] * x[0]).sum::<f32>() / f.len() as f32).sqrt();
        let usual = level(&sa[RATE as usize * 10..RATE as usize * 30]);
        for style in [Style::Fade, Style::Blend, Style::Rise, Style::Echo] {
            let p = plan(&a, &b, Voices::default(), Choice { style, bars: 4, ..Default::default() }).unwrap();
            let long = p.len as usize + 3 * RATE as usize;
            let m = render(&sa[p.out as usize..], &sb, &p, long);
            assert_eq!(m.pcm.len(), long);
            for part in m.pcm.chunks(p.beat as usize * 4) {
                let l = level(part) / usual;
                assert!((0.3..1.6).contains(&l), "{style:?} {l}");
            }
            let tail = m.pcm.len() - 200;
            for i in 0..200 {
                let want = sb[m.resume as usize - 200 + i][0];
                assert!((m.pcm[tail + i][0] - want).abs() < 0.02, "{style:?}");
            }
        }
    }

    #[test]
    fn volume_bass_and_effect_can_be_picked_apart() {
        let song = song(100.0, 70.0, 0.0, A_MINOR);
        let a = analyze(&song);
        let usual = (song[RATE as usize * 10..RATE as usize * 30].iter().map(|x| x[0] * x[0]).sum::<f32>() / (20.0 * RATE as f32)).sqrt();
        for volume in Volume::ALL {
            for bass in Bass::ALL {
                for effect in Effect::ALL {
                    let choice = Choice { bars: 4, volume: Some(volume), bass: Some(bass), effect: Some(effect), ..Default::default() };
                    let p = plan(&a, &a, Voices::default(), choice).unwrap();
                    assert_eq!(p.mix, Mix { volume, bass, effect });
                    let m = render(&song[p.out as usize..], &song, &p, 0);
                    assert!(m.pcm.iter().all(|f| f[0].is_finite() && f[0].abs() <= 1.0));
                    for bar in m.pcm.chunks_exact(p.beat as usize * 4) {
                        let l = (bar.iter().map(|x| x[0] * x[0]).sum::<f32>() / bar.len() as f32).sqrt() / usual;
                        assert!((0.15..1.7).contains(&l), "{choice:?} {l}");
                    }
                    // Starts as the first song and ends as the second, whatever was picked.
                    assert!((0..40).all(|i| (m.pcm[i][0] - song[p.out as usize + i][0]).abs() < 0.03), "{choice:?}");
                    let last = m.pcm.len() - 1;
                    assert!((m.pcm[last][0] - song[m.resume as usize - 1][0]).abs() < 0.03, "{choice:?}");
                }
            }
        }
        // Choices saved before these existed are still read.
        let old: Choice = serde_json::from_str(r#"{"style":"Rise","bars":4}"#).unwrap();
        assert_eq!(old, Choice { style: Style::Rise, bars: 4, ..Default::default() });
    }

    #[test]
    fn order_puts_songs_that_mix_well_side_by_side() {
        let song = |bpm: f32, key: u8| Analysis {
            frames: 200 * RATE as u64, bpm, steady_in: 4.0, steady_out: 4.0, end: 200.0, key,
            wave: vec![200; 2000], ears: EARS, ..Default::default()
        };
        // Two families, shuffled: 120 BPM around 8A, 95 BPM around 2A.
        let all = [song(120.0, 8), song(95.0, 2), song(121.0, 9), song(96.0, 3), song(119.0, 7), song(94.0, 1), song(122.0, 10)];
        let names = ["a", "b", "c", "d", "e", "f", "g"];
        let list: Vec<Listed> =
            all.iter().zip(names).map(|(song, artist)| Listed { song, voices: Voices::default(), artist }).collect();
        let order = mix_order(&list, Choice::default());
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..7).collect::<Vec<_>>());
        let fast = |i: &usize| all[*i].bpm > 110.0;
        assert_eq!(order.windows(2).filter(|w| fast(&w[0]) != fast(&w[1])).count(), 1, "{order:?}");
        assert!(order.windows(2).filter(|w| fast(&w[0]) == fast(&w[1])).all(|w| all[w[0]].key.abs_diff(all[w[1]].key) == 1), "{order:?}");
    }

    #[test]
    fn automatic_stays_where_there_is_sound() {
        let song = |parts: &[(usize, u8)]| {
            let secs: usize = parts.iter().map(|p| p.0).sum();
            Analysis {
                frames: secs as u64 * RATE as u64, bpm: 120.0, steady_in: 4.0, steady_out: 4.0, bar_in: 0.0, bar_out: 0.0,
                start: 0.0, end: secs as f64, key: 8, major: false, detail: vec![], ears: EARS,
                wave: parts.iter().flat_map(|(secs, level)| vec![*level; secs * 10]).collect(),
            }
        };
        let auto = |a: &Analysis, b: &Analysis| plan(a, b, Voices::default(), Choice::default()).unwrap();
        let gone = |p: &Plan| (p.out + p.len) as f64 / R;
        let full = song(&[(200, 200)]);
        // A long ending without sound: the next song is there before it. In full swing to the end: nothing is lost.
        let p = auto(&song(&[(180, 200), (20, 5)]), &full);
        assert!(p.out as f64 / R <= 176.0 && (180.0..=192.0).contains(&gone(&p)));
        assert_eq!((gone(&auto(&full, &full)), auto(&full, &full).b_in), (200.0, 0.0));
        // A silent beginning is jumped over, but never too far into the song.
        let p = auto(&full, &song(&[(12, 5), (190, 200)]));
        assert!(p.b_in + p.len as f64 / R * p.ratio >= 12.0);
        assert!(auto(&full, &song(&[(40, 110), (160, 200)])).b_in <= 18.0);
    }

    #[test]
    fn leaves_room_for_the_voices_and_picks_what_fits() {
        let base = Analysis {
            frames: (200.0 * R) as u64, bpm: 120.0, steady_in: 4.0, steady_out: 4.0,
            bar_in: 0.0, bar_out: 160.0, start: 0.0, end: 198.0, key: 8, major: false, wave: vec![], detail: vec![], ears: EARS,
        };
        let p = |b: &Analysis, out_ends, in_starts| {
            plan(&base, b, Voices { out_ends, in_starts }, Choice::default()).unwrap()
        };
        // Nobody sings over anybody: long blend. Less and less room: shorter, then a clean cut.
        assert_eq!(p(&base, Some(180.0), Some(16.0)).bars, 8);
        assert_eq!(p(&base, Some(192.0), Some(4.0)).bars, 4);
        assert_eq!(p(&base, Some(198.0), Some(0.0)).style, Style::Echo);
        let far = Analysis { key: 2, ..base.clone() };
        assert_eq!(p(&far, None, None).style, Style::Rise);
        let slow = Analysis { bpm: 95.0, ..base.clone() };
        assert_eq!((p(&slow, None, None).style, p(&slow, None, None).ratio), (Style::Echo, 1.0));
        let half = Analysis { bpm: 61.0, ..base.clone() };
        assert!((p(&half, None, None).ratio - 120.0 / 122.0).abs() < 1e-4);
        let loose = Analysis { steady_out: 1.0, ..base.clone() };
        assert_eq!(plan(&loose, &base, Voices::default(), Choice::default()).unwrap().style, Style::Fade);
        assert!(plan(&base, &base, Voices::default(), Choice { style: Style::Off, ..Default::default() }).is_none());
        let other = analyze(&song(120.0, 60.0, 0.0, E_MAJOR_FLAT));
        assert_eq!(other.camelot(), "5B");
    }
}
