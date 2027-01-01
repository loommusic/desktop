use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{OutputStream, OutputStreamHandle, Sink, Source};
use std::collections::VecDeque;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

use crate::transitions::{self, Frame, Passage, RATE};

/// Custom rodio::Source powered directly by Symphonia — handles YouTube's fragmented DASH M4A
/// (`moof`/`mdat` AAC) cleanly without rodio 0.20's init-seek panic!
pub struct SymphoniaSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    track_id: u32,
    sample_buf: Vec<f32>,
    sample_idx: usize,
    pub channels: u16,
    pub sample_rate: u32,
    time_base: Option<TimeBase>,
}

/// Fast (<1ms) container duration probe so the downloader can reject truncated/preview streams
/// before starting playback.
pub fn probe_duration_ms(bytes: &[u8]) -> Option<u64> {
    let mut hint = Hint::new();
    if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
        hint.with_extension("m4a");
    } else if bytes.starts_with(b"ID3")
        || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
    {
        hint.with_extension("mp3");
    } else if bytes.starts_with(b"OggS") {
        hint.with_extension("ogg");
    }
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes.to_vec())), Default::default());
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions {
                enable_gapless: true,
                ..Default::default()
            },
            &MetadataOptions::default(),
        )
        .ok()?;
    let track = probed
        .format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL)?;
    let n_frames = track.codec_params.n_frames?;
    let sr = track.codec_params.sample_rate? as u64;
    if sr == 0 || n_frames == 0 {
        return None;
    }
    Some((n_frames.saturating_mul(1000)) / sr)
}

impl SymphoniaSource {
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        let mut hint = Hint::new();
        if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
            hint.with_extension("m4a");
        } else if bytes.starts_with(b"ID3")
            || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
        {
            hint.with_extension("mp3");
        } else if bytes.starts_with(b"OggS") {
            hint.with_extension("ogg");
        }
        let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());

        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|e| format!("Audio probe failed: {e}"))?;

        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL)
            .ok_or_else(|| "No decodable audio track found.".to_string())?;

        let track_id = track.id;
        let channels = track
            .codec_params
            .channels
            .map(|c| c.count() as u16)
            .unwrap_or(2);
        let sample_rate = track.codec_params.sample_rate.unwrap_or(44_100);
        let time_base = track.codec_params.time_base;

        let decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .map_err(|e| format!("Audio decoder init failed: {e}"))?;

        let mut source = Self {
            format,
            decoder,
            track_id,
            sample_buf: Vec::new(),
            sample_idx: 0,
            channels,
            sample_rate,
            time_base,
        };
        // Pre-decode the first packet BEFORE handing to rodio so `channels()` and `sample_rate()`
        // reflect the true decoded stream spec rather than container header defaults!
        source.decode_next_packet();
        Ok(source)
    }

    fn decode_next_packet(&mut self) -> bool {
        self.sample_buf.clear();
        self.sample_idx = 0;

        let mut consecutive_errors = 0u32;
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    consecutive_errors += 1;
                    if consecutive_errors > 16 {
                        return false;
                    }
                    continue;
                }
                Err(SymphoniaError::DecodeError(_)) => {
                    consecutive_errors += 1;
                    if consecutive_errors > 16 {
                        return false;
                    }
                    continue;
                }
                Err(_) => return false,
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    consecutive_errors = 0;
                    let spec = *decoded.spec();
                    self.channels = spec.channels.count() as u16;
                    self.sample_rate = spec.rate;
                    let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                    buf.copy_interleaved_ref(decoded);
                    self.sample_buf.extend_from_slice(buf.samples());
                    if !self.sample_buf.is_empty() {
                        return true;
                    }
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    consecutive_errors += 1;
                    if consecutive_errors > 16 {
                        return false;
                    }
                    continue;
                }
                Err(SymphoniaError::DecodeError(_)) => {
                    consecutive_errors += 1;
                    if consecutive_errors > 16 {
                        return false;
                    }
                    continue;
                }
                Err(_) => return false,
            }
        }
    }
}

impl SymphoniaSource {
    fn next_frame(&mut self) -> Option<Frame> {
        if self.sample_idx >= self.sample_buf.len() && !self.decode_next_packet() {
            return None;
        }
        let n = self.channels.max(1) as usize;
        let l = self.sample_buf[self.sample_idx];
        let r = if n > 1 { self.sample_buf.get(self.sample_idx + 1).copied().unwrap_or(l) } else { l };
        self.sample_idx += n;
        Some([l, r])
    }

    /// Goes to an exact frame. Containers only jump to a packet: the rest is decoded and dropped.
    fn seek_frame(&mut self, frame: u64) -> Result<(), String> {
        let rate = self.sample_rate.max(1) as u64;
        // A little early: the first packet after a jump is not clean with AAC.
        let early = frame.saturating_sub(4096);
        let time = Time::new(early / rate, (early % rate) as f64 / rate as f64);
        let to = self
            .format
            .seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track_id) })
            .map_err(|e| e.to_string())?;
        self.decoder.reset();
        self.sample_buf.clear();
        self.sample_idx = 0;
        let landed = match self.time_base {
            Some(tb) => {
                let t = tb.calc_time(to.actual_ts);
                t.seconds * rate + (t.frac * rate as f64).round() as u64
            }
            None => to.actual_ts,
        };
        for _ in landed..frame {
            if self.next_frame().is_none() {
                break;
            }
        }
        Ok(())
    }
}

/// A song read frame by frame at `RATE`, whatever its own rate.
pub struct Deck {
    src: SymphoniaSource,
    /// Frames of the file for one frame out.
    step: f64,
    pos: f64,
    /// Frame of the file held in `around[1]`.
    base: i64,
    around: [Frame; 4],
    left: usize,
}

impl Deck {
    pub fn open(bytes: Vec<u8>) -> Result<Self, String> {
        let src = SymphoniaSource::from_bytes(bytes)?;
        let step = src.sample_rate.max(8_000) as f64 / RATE as f64;
        let mut deck = Self { src, step, pos: 0.0, base: 0, around: [[0.0; 2]; 4], left: 2 };
        deck.prime();
        Ok(deck)
    }

    fn prime(&mut self) {
        self.left = 2;
        if self.step != 1.0 {
            for i in 1..4 {
                self.around[i] = self.src.next_frame().unwrap_or([0.0; 2]);
            }
            self.around[0] = self.around[1];
        }
    }

    pub fn next(&mut self) -> Option<Frame> {
        if self.step == 1.0 {
            return self.src.next_frame();
        }
        while (self.base as f64) < self.pos.floor() {
            self.around.rotate_left(1);
            self.around[3] = match self.src.next_frame() {
                Some(f) => f,
                None if self.left > 0 => {
                    self.left -= 1;
                    [0.0; 2]
                }
                None => return None,
            };
            self.base += 1;
        }
        let out = transitions::cubic(&self.around, 1.0 + self.pos - self.base as f64);
        self.pos += self.step;
        Some(out)
    }

    pub fn seek(&mut self, frame: u64) -> Result<(), String> {
        self.pos = frame as f64 * self.step;
        self.base = self.pos.floor() as i64;
        self.src.seek_frame(self.base as u64)?;
        self.prime();
        Ok(())
    }

}

/// Every frame of a song.
pub fn decode(bytes: Vec<u8>) -> Result<Vec<Frame>, String> {
    decode_part(bytes, 0, usize::MAX)
}

pub fn decode_part(bytes: Vec<u8>, from: u64, frames: usize) -> Result<Vec<Frame>, String> {
    let mut deck = Deck::open(bytes)?;
    if from > 0 {
        deck.seek(from)?;
    }
    let mut pcm = Vec::with_capacity(frames.min(RATE as usize * 240));
    while pcm.len() < frames {
        match deck.next() {
            Some(f) => pcm.push(f),
            None => break,
        }
    }
    Ok(pcm)
}

/// The passage towards the next song, ready to be read when `out` comes.
pub struct NextMix {
    /// Frame of the current song where the passage takes over.
    pub out: u64,
    pub passage: Passage,
    /// The next song, standing at `passage.resume`.
    pub deck: Deck,
    pub bytes: Vec<u8>,
}

/// Where the player thread and the sound stream meet.
#[derive(Default)]
struct MixSlot {
    incoming: std::sync::Mutex<Option<NextMix>>,
    waiting: AtomicBool,
    /// Counts the songs entered through a passage.
    entered: AtomicU64,
    /// The passage was dropped, by a jump in the song for example.
    lost: AtomicBool,
}

// ─── Real-Time Studio Audio FX (Speed, Pitch Shift, Vinyl Link, Stereo Reverb) ──

pub const EQ_BAND_FREQS: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

pub struct AudioFxShared {
    speed_bits: AtomicU32,
    pitch_st_bits: AtomicU32,
    link_speed_pitch: AtomicBool,
    reverb_enabled: AtomicBool,
    eq_enabled: AtomicBool,
    eq_bands_bits: [AtomicU32; 10],
}

impl AudioFxShared {
    fn new() -> Self {
        Self {
            speed_bits: AtomicU32::new(1.0f32.to_bits()),
            pitch_st_bits: AtomicU32::new(0.0f32.to_bits()),
            link_speed_pitch: AtomicBool::new(true),
            reverb_enabled: AtomicBool::new(false),
            eq_enabled: AtomicBool::new(false),
            eq_bands_bits: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
        }
    }

    fn speed(&self) -> f32 {
        f32::from_bits(self.speed_bits.load(Ordering::Relaxed)).clamp(0.5, 2.0)
    }

    fn pitch_st(&self) -> f32 {
        f32::from_bits(self.pitch_st_bits.load(Ordering::Relaxed)).clamp(-12.0, 12.0)
    }

    fn linked(&self) -> bool {
        self.link_speed_pitch.load(Ordering::Relaxed)
    }

    fn reverb(&self) -> bool {
        self.reverb_enabled.load(Ordering::Relaxed)
    }

    fn eq_enabled(&self) -> bool {
        self.eq_enabled.load(Ordering::Relaxed)
    }

    fn eq_bands(&self) -> [f32; 10] {
        std::array::from_fn(|i| {
            f32::from_bits(self.eq_bands_bits[i].load(Ordering::Relaxed)).clamp(-12.0, 12.0)
        })
    }
}

/// Robert Bristow-Johnson (RBJ) Audio EQ Cookbook stereo biquad filter (Direct Form II Transposed).
#[derive(Clone, Copy)]
struct StereoBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
}

impl StereoBiquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    fn update_low_shelf(&mut self, sr: f32, freq: f32, gain_db: f32) {
        if gain_db.abs() < 0.02 {
            self.set_bypass_coeffs();
            return;
        }
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = std::f32::consts::TAU * (freq.min(sr * 0.45) / sr);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * 2.0f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn update_peaking(&mut self, sr: f32, freq: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 0.02 {
            self.set_bypass_coeffs();
            return;
        }
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = std::f32::consts::TAU * (freq.min(sr * 0.45) / sr);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn update_high_shelf(&mut self, sr: f32, freq: f32, gain_db: f32) {
        if gain_db.abs() < 0.02 {
            self.set_bypass_coeffs();
            return;
        }
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = std::f32::consts::TAU * (freq.min(sr * 0.45) / sr);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * 2.0f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn set_bypass_coeffs(&mut self) {
        self.b0 = 1.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.a1 = 0.0;
        self.a2 = 0.0;
    }

    #[inline]
    fn process(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let out_l = self.b0 * in_l + self.z1_l;
        self.z1_l = self.b1 * in_l - self.a1 * out_l + self.z2_l;
        self.z2_l = self.b2 * in_l - self.a2 * out_l;

        let out_r = self.b0 * in_r + self.z1_r;
        self.z1_r = self.b1 * in_r - self.a1 * out_r + self.z2_r;
        self.z2_r = self.b2 * in_r - self.a2 * out_r;

        (out_l, out_r)
    }

    fn clear_state(&mut self) {
        self.z1_l = 0.0;
        self.z2_l = 0.0;
        self.z1_r = 0.0;
        self.z2_r = 0.0;
    }
}

/// Real-time 10-band studio graphic equalizer with automatic headroom compensation & soft limiter.
struct TenBandEq {
    sample_rate: f32,
    filters: [StereoBiquad; 10],
    last_gains: [f32; 10],
    preamp: f32,
}

impl TenBandEq {
    fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(22_050) as f32,
            filters: [StereoBiquad::identity(); 10],
            last_gains: [0.0; 10],
            preamp: 1.0,
        }
    }

    fn sync_gains(&mut self, gains: [f32; 10]) {
        let mut changed = false;
        for i in 0..10 {
            if (gains[i] - self.last_gains[i]).abs() > 0.01 {
                changed = true;
                self.last_gains[i] = gains[i];
                let sr = self.sample_rate;
                let freq = EQ_BAND_FREQS[i];
                if i == 0 {
                    self.filters[i].update_low_shelf(sr, freq, gains[i]);
                } else if i == 9 {
                    self.filters[i].update_high_shelf(sr, freq, gains[i]);
                } else {
                    self.filters[i].update_peaking(sr, freq, 1.414, gains[i]);
                }
            }
        }
        if changed {
            let max_boost = gains.iter().copied().fold(0.0f32, f32::max);
            // Gentle headroom compensation so big bass/treble boosts stay punchy without harsh clipping
            self.preamp = 10.0f32.powf((-max_boost * 0.42) / 20.0);
        }
    }

    #[inline]
    fn process(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let mut l = in_l * self.preamp;
        let mut r = in_r * self.preamp;
        for f in &mut self.filters {
            let (nl, nr) = f.process(l, r);
            l = nl;
            r = nr;
        }
        // Silky soft-clipping ceiling safeguard
        let soft = |x: f32| {
            if x.abs() > 0.88 {
                x.signum() * (0.88 + 0.11 * ((x.abs() - 0.88) / 0.11).tanh())
            } else {
                x
            }
        };
        (soft(l), soft(r))
    }

    fn clear(&mut self) {
        for f in &mut self.filters {
            f.clear_state();
        }
    }
}

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(16)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let output = self.buf[self.idx];
        self.filter_store = output * (1.0 - damp) + self.filter_store * damp;
        self.buf[self.idx] = input + self.filter_store * feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.filter_store = 0.0;
        self.idx = 0;
    }
}

struct AllpassFilter {
    buf: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(16)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let bufout = self.buf[self.idx];
        let output = -input + bufout;
        self.buf[self.idx] = input + bufout * 0.5;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
    }
}

/// Lush Freeverb-style stereo ambient reverberator tuned for Slowed + Reverb & atmospheric depth.
struct StereoReverb {
    combs_l: [CombFilter; 4],
    combs_r: [CombFilter; 4],
    allpass_l: [AllpassFilter; 2],
    allpass_r: [AllpassFilter; 2],
    wet_mix: f32,
}

impl StereoReverb {
    fn new(sample_rate: u32) -> Self {
        let scale = (sample_rate.max(22_050) as f32) / 44_100.0;
        let s = |n: usize| ((n as f32 * scale).round() as usize).max(32);
        Self {
            combs_l: [
                CombFilter::new(s(1116)),
                CombFilter::new(s(1188)),
                CombFilter::new(s(1277)),
                CombFilter::new(s(1356)),
            ],
            combs_r: [
                CombFilter::new(s(1116 + 23)),
                CombFilter::new(s(1188 + 23)),
                CombFilter::new(s(1277 + 23)),
                CombFilter::new(s(1356 + 23)),
            ],
            allpass_l: [AllpassFilter::new(s(556)), AllpassFilter::new(s(441))],
            allpass_r: [
                AllpassFilter::new(s(556 + 23)),
                AllpassFilter::new(s(441 + 23)),
            ],
            wet_mix: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, in_l: f32, in_r: f32, enabled: bool) -> (f32, f32) {
        let target_wet = if enabled { 0.34 } else { 0.0 };
        // Smooth 40ms click-free glide on toggle
        self.wet_mix += (target_wet - self.wet_mix) * 0.0018;
        if self.wet_mix < 0.0002 && !enabled {
            return (in_l, in_r);
        }

        let mono = (in_l + in_r) * 0.018;
        let feedback = 0.855;
        let damp = 0.28;

        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        for c in &mut self.combs_l {
            out_l += c.process(mono, feedback, damp);
        }
        for c in &mut self.combs_r {
            out_r += c.process(mono, feedback, damp);
        }
        for a in &mut self.allpass_l {
            out_l = a.process(out_l);
        }
        for a in &mut self.allpass_r {
            out_r = a.process(out_r);
        }

        let dry = 1.0 - self.wet_mix * 0.35;
        let wet = self.wet_mix * 1.45;
        let l = (in_l * dry + out_l * wet).clamp(-0.99, 0.99);
        let r = (in_r * dry + out_r * wet).clamp(-0.99, 0.99);
        (l, r)
    }

    fn clear(&mut self) {
        for c in &mut self.combs_l {
            c.clear();
        }
        for c in &mut self.combs_r {
            c.clear();
        }
        for a in &mut self.allpass_l {
            a.clear();
        }
        for a in &mut self.allpass_r {
            a.clear();
        }
    }
}

const GRAIN_LEN: usize = 2048;
const GRAIN_HOP: usize = GRAIN_LEN / 2;

/// Real-time stereo DSP wrapper around the song being played, and the passage to the next one:
/// - Vinyl/Tape mode (`link_speed_pitch = true`): pure Catmull-Rom cubic resampling
/// - Independent mode (`link_speed_pitch = false`): stereo-phase-locked dual-Hann OLA time+pitch processor
/// - Click-free stereo Freeverb ambient reverb
/// - Accurate source-timeline position reporting (keeps lyrics 100% synced at any speed!)
pub struct FxSource {
    deck: Deck,
    slot: Arc<MixSlot>,
    /// Passage in use, and its first frame on the timeline of `read_pos`.
    mix: Option<(u64, NextMix)>,
    entered: bool,
    /// Frame of the current song = frame of the timeline + this.
    shift: i64,
    fx: Arc<AudioFxShared>,
    pos_ms_atomic: Arc<AtomicU64>,
    sample_rate: u32,
    ring: VecDeque<(f32, f32)>,
    ring_base_frame: u64,
    inner_eof: bool,
    // Timeline cursor in source frames
    read_pos: f64,
    // Independent OLA dual-grain state
    ola_active: bool,
    grain_phase: usize,
    grain_a_pos: f64,
    grain_b_pos: f64,
    hann: Vec<f32>,
    // 10-Band Equalizer + Stereo reverb + output interleave queue
    eq: TenBandEq,
    reverb: StereoReverb,
    pending_r: Option<f32>,
    tail_frames_left: usize,
}

impl FxSource {
    fn new(deck: Deck, fx: Arc<AudioFxShared>, pos_ms_atomic: Arc<AtomicU64>, slot: Arc<MixSlot>) -> Self {
        let sample_rate = RATE;
        let hann: Vec<f32> = (0..GRAIN_LEN)
            .map(|i| {
                let t = (i as f32) / (GRAIN_LEN as f32);
                0.5 * (1.0 - (std::f32::consts::TAU * t).cos())
            })
            .collect();

        let mut s = Self {
            deck,
            slot,
            mix: None,
            entered: false,
            shift: 0,
            fx,
            pos_ms_atomic,
            sample_rate,
            ring: VecDeque::with_capacity(16_384),
            ring_base_frame: 0,
            inner_eof: false,
            read_pos: 0.0,
            ola_active: false,
            grain_phase: 0,
            grain_a_pos: 0.0,
            grain_b_pos: 0.0,
            hann,
            eq: TenBandEq::new(sample_rate),
            reverb: StereoReverb::new(sample_rate),
            pending_r: None,
            tail_frames_left: 0,
        };
        s.fill_ring_to(GRAIN_LEN * 4);
        s
    }

    fn pull_source_frame(&mut self) -> Option<(f32, f32)> {
        if let Some((from, mix)) = &mut self.mix {
            let now = self.ring_base_frame + self.ring.len() as u64;
            if now >= *from {
                let i = (now - *from) as usize;
                if let Some(f) = mix.passage.pcm.get(i) {
                    return Some((f[0], f[1]));
                }
                let f = mix.deck.next()?;
                return Some((f[0], f[1]));
            }
        }
        self.deck.next().map(|f| (f[0], f[1]))
    }

    /// Takes the passage prepared by the player thread, unless its time has gone by.
    /// An empty slot means the passage is no longer wanted.
    fn take_mix(&mut self) {
        if !self.slot.waiting.load(Ordering::Acquire) {
            return;
        }
        let now = self.ring_base_frame + self.ring.len() as u64;
        if self.mix.as_ref().is_some_and(|(from, _)| now > *from) {
            // Already being played: it goes to its end.
            return;
        }
        let Ok(mut incoming) = self.slot.incoming.try_lock() else { return };
        self.slot.waiting.store(false, Ordering::Release);
        self.mix = None;
        let Some(mix) = incoming.take() else { return };
        let from = mix.out as i64 - self.shift;
        if from >= now as i64 {
            self.mix = Some((from as u64, mix));
        } else {
            self.slot.lost.store(true, Ordering::Release);
        }
    }

    /// Frame of the song being listened to. Turns to the next song halfway through a passage.
    fn song_frame(&mut self) -> f64 {
        if let Some((from, mix)) = &self.mix {
            let i = self.read_pos - *from as f64;
            if i >= mix.passage.lead as f64 {
                if !self.entered {
                    self.entered = true;
                    self.slot.entered.fetch_add(1, Ordering::AcqRel);
                }
                let len = mix.passage.pcm.len() as f64;
                return if i < len { mix.passage.b_at(i) } else { mix.passage.resume as f64 + i - len };
            }
        }
        self.read_pos + self.shift as f64
    }

    /// Well past the passage: the next song becomes the plain current one.
    fn settle_mix(&mut self) {
        let done = self.mix.as_ref().is_some_and(|(from, mix)| {
            self.ring_base_frame > *from + mix.passage.pcm.len() as u64
        });
        if done {
            if let Some((from, mix)) = self.mix.take() {
                self.shift = mix.passage.resume as i64 - (from + mix.passage.pcm.len() as u64) as i64;
                self.deck = mix.deck;
                self.entered = false;
            }
        }
    }

    fn goto(&mut self, pos: Duration) -> Result<(), String> {
        let mut target = (pos.as_secs_f64() * RATE as f64).round() as u64;
        // Halfway through a passage, the position asked for is one of the next song.
        if self.entered {
            if let Some((_, mix)) = self.mix.take() {
                self.deck = mix.deck;
            }
            self.entered = false;
        } else if let Some((from, mix)) = &mut self.mix {
            let out = (*from as i64 + self.shift) as u64;
            *from = out;
            if target >= out {
                // Joins the passage on its way. What came after it in the song is not played.
                target = target.min(out + mix.passage.pcm.len() as u64 - 1);
            }
        }
        self.shift = 0;
        if self.mix.as_ref().is_none_or(|(from, _)| target < *from) {
            self.deck.seek(target)?;
        }
        self.ring.clear();
        self.ring_base_frame = target;
        self.inner_eof = false;
        self.read_pos = target as f64;
        self.grain_a_pos = target as f64;
        self.grain_b_pos = target as f64;
        self.grain_phase = 0;
        self.ola_active = false;
        self.pending_r = None;
        self.tail_frames_left = 0;
        self.eq.clear();
        self.reverb.clear();
        let at = self.song_frame();
        self.pos_ms_atomic.store((at * 1000.0 / RATE as f64) as u64, Ordering::SeqCst);
        self.fill_ring_to(GRAIN_LEN * 4);
        Ok(())
    }

    fn fill_ring_to(&mut self, target_frame_ahead: usize) {
        self.take_mix();
        if self.inner_eof {
            return;
        }
        let needed_abs = (self.read_pos.max(0.0) as u64) + target_frame_ahead as u64;
        while self.ring_base_frame + (self.ring.len() as u64) < needed_abs {
            if let Some(frame) = self.pull_source_frame() {
                self.ring.push_back(frame);
            } else {
                self.inner_eof = true;
                break;
            }
        }
    }

    fn trim_ring(&mut self) {
        let earliest = if self.ola_active {
            self.read_pos.min(self.grain_a_pos).min(self.grain_b_pos)
        } else {
            self.read_pos
        };
        let min_keep = (earliest - 2048.0).max(0.0) as u64;
        while self.ring_base_frame < min_keep && self.ring.len() > 4096 {
            self.ring.pop_front();
            self.ring_base_frame += 1;
        }
    }

    #[inline]
    fn sample_ring_at(&self, abs_idx: i64) -> (f32, f32) {
        if self.ring.is_empty() {
            return (0.0, 0.0);
        }
        let rel = abs_idx - (self.ring_base_frame as i64);
        if rel <= 0 {
            self.ring[0]
        } else if (rel as usize) >= self.ring.len() {
            self.ring[self.ring.len() - 1]
        } else {
            self.ring[rel as usize]
        }
    }

    /// Catmull-Rom cubic interpolation for silky-smooth vinyl resampling & pitch shifting.
    #[inline]
    fn read_cubic(&self, pos: f64) -> (f32, f32) {
        let i = pos.floor() as i64;
        let t = (pos - (i as f64)) as f32;
        let (l0, r0) = self.sample_ring_at(i - 1);
        let (l1, r1) = self.sample_ring_at(i);
        let (l2, r2) = self.sample_ring_at(i + 1);
        let (l3, r3) = self.sample_ring_at(i + 2);
        let t2 = t * t;
        let t3 = t2 * t;
        let interp = |y0: f32, y1: f32, y2: f32, y3: f32| {
            0.5 * ((2.0 * y1)
                + (-y0 + y2) * t
                + (2.0 * y0 - 5.0 * y1 + 4.0 * y2 - y3) * t2
                + (-y0 + 3.0 * y1 - 3.0 * y2 + y3) * t3)
        };
        (interp(l0, l1, l2, l3), interp(r0, r1, r2, r3))
    }

    /// WSOLA-lite phase alignment: nudges the new grain start by ±160 samples to match the active grain's waveform phase.
    fn align_grain_start(&self, target: f64, reference: f64) -> f64 {
        let ref_i = reference.floor() as i64;
        let tgt_i = target.floor() as i64;
        let mut best_offset = 0i64;
        let mut best_corr = f32::NEG_INFINITY;
        for off in (-160..=160).step_by(8) {
            let mut corr = 0.0f32;
            for k in (0..96).step_by(4) {
                let (rl, rr) = self.sample_ring_at(ref_i + k);
                let (tl, tr) = self.sample_ring_at(tgt_i + off + k);
                corr += (rl + rr) * (tl + tr);
            }
            if corr > best_corr {
                best_corr = corr;
                best_offset = off;
            }
        }
        (target + best_offset as f64).max(self.ring_base_frame as f64)
    }

    fn next_stereo_frame(&mut self) -> Option<(f32, f32)> {
        let speed = self.fx.speed();
        let pitch_st = self.fx.pitch_st();
        let linked = self.fx.linked();
        let reverb_on = self.fx.reverb();

        let pitch_ratio = if linked {
            speed
        } else {
            2.0f32.powf(pitch_st / 12.0)
        };

        self.fill_ring_to(GRAIN_LEN * 4);
        let max_avail = (self.ring_base_frame + self.ring.len() as u64) as f64;

        if self.inner_eof && self.read_pos >= max_avail {
            if reverb_on && self.tail_frames_left == 0 {
                self.tail_frames_left = (self.sample_rate as usize) / 2;
            }
            if self.tail_frames_left > 0 {
                self.tail_frames_left -= 1;
                return Some(self.reverb.process(0.0, 0.0, reverb_on));
            }
            return None;
        }

        let need_ola = !linked && (speed - pitch_ratio).abs() > 0.002;
        let (dry_l, dry_r) = if !need_ola {
            self.ola_active = false;
            let sample = if (pitch_ratio - 1.0).abs() < 0.0005 {
                self.sample_ring_at(self.read_pos.floor() as i64)
            } else {
                self.read_cubic(self.read_pos)
            };
            self.read_pos += pitch_ratio as f64;
            sample
        } else {
            if !self.ola_active {
                self.ola_active = true;
                self.grain_phase = 0;
                self.grain_a_pos = self.read_pos;
                self.grain_b_pos = self.read_pos;
            }
            let pa = self.grain_phase;
            let pb = (self.grain_phase + GRAIN_HOP) % GRAIN_LEN;
            let wa = self.hann[pa];
            let wb = self.hann[pb];

            let (al, ar) = self.read_cubic(self.grain_a_pos);
            let (bl, br) = self.read_cubic(self.grain_b_pos);
            let out = (al * wa + bl * wb, ar * wa + br * wb);

            self.grain_a_pos += pitch_ratio as f64;
            self.grain_b_pos += pitch_ratio as f64;
            self.read_pos += speed as f64;
            self.grain_phase = (self.grain_phase + 1) % GRAIN_LEN;

            if self.grain_phase == 0 {
                self.grain_a_pos = self.align_grain_start(self.read_pos, self.grain_b_pos);
            } else if self.grain_phase == GRAIN_HOP {
                self.grain_b_pos = self.align_grain_start(self.read_pos, self.grain_a_pos);
            }
            out
        };

        self.trim_ring();
        self.settle_mix();

        // Update accurate source-timeline playback position for seekbar & 120fps Live Lyrics!
        let pos_ms = ((self.song_frame().max(0.0) * 1000.0) / (self.sample_rate as f64)) as u64;
        self.pos_ms_atomic.store(pos_ms, Ordering::Relaxed);

        let (eq_l, eq_r) = if self.fx.eq_enabled() {
            self.eq.sync_gains(self.fx.eq_bands());
            self.eq.process(dry_l, dry_r)
        } else {
            (dry_l, dry_r)
        };

        Some(self.reverb.process(eq_l, eq_r, reverb_on))
    }
}

impl Iterator for FxSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(r) = self.pending_r.take() {
            return Some(r);
        }
        let (l, r) = self.next_stereo_frame()?;
        self.pending_r = Some(r);
        Some(l)
    }
}

impl Source for FxSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        2
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.goto(pos).map_err(|_| rodio::source::SeekError::NotSupported { underlying_source: "deck" })
    }
}

enum AudioCmd {
    LoadAndPlay { bytes: Vec<u8>, volume: f32 },
    Play,
    Pause,
    Seek(u64),
    SetVolume(f32),
    Stop,
    /// Song that will be entered through the passage waiting in the slot.
    Next(Vec<u8>),
}

#[derive(Clone)]
pub struct AudioEngine {
    tx: Sender<AudioCmd>,
    position_ms: Arc<AtomicU64>,
    #[allow(dead_code)]
    is_playing: Arc<AtomicBool>,
    has_track: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    fx: Arc<AudioFxShared>,
    slot: Arc<MixSlot>,
}

fn current_default_output_name() -> Option<String> {
    rodio::cpal::default_host()
        .default_output_device()
        .and_then(|d| d.name().ok())
}

fn spawn_sink_for_bytes(
    handle: &OutputStreamHandle,
    bytes: &[u8],
    volume: f32,
    start_ms: u64,
    should_play: bool,
    fx: &Arc<AudioFxShared>,
    pos_c: &Arc<AtomicU64>,
    slot: &Arc<MixSlot>,
) -> Option<Sink> {
    let source = Deck::open(bytes.to_vec()).ok()?;
    let new_sink = Sink::try_new(handle).ok()?;
    let mut fx_source = FxSource::new(source, Arc::clone(fx), Arc::clone(pos_c), Arc::clone(slot));
    if start_ms > 0 {
        let _ = fx_source.try_seek(Duration::from_millis(start_ms));
    }
    new_sink.set_volume(volume.clamp(0.0, 1.5));
    new_sink.append(fx_source);
    if should_play {
        new_sink.play();
    } else {
        new_sink.pause();
    }
    Some(new_sink)
}

impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let position_ms = Arc::new(AtomicU64::new(0));
        let is_playing = Arc::new(AtomicBool::new(false));
        let has_track = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let fx = Arc::new(AudioFxShared::new());
        let slot = Arc::new(MixSlot::default());

        let pos_c = Arc::clone(&position_ms);
        let playing_c = Arc::clone(&is_playing);
        let has_c = Arc::clone(&has_track);
        let fin_c = Arc::clone(&finished);
        let fx_c = Arc::clone(&fx);
        let slot_c = Arc::clone(&slot);

        thread::Builder::new()
            .name("loom-audio".into())
            .spawn(move || {
                let mut stream_pair: Option<(OutputStream, OutputStreamHandle)> =
                    OutputStream::try_default().ok();
                let mut active_device_name = current_default_output_name();
                let mut sink: Option<Sink> = None;
                let mut current_bytes: Option<Vec<u8>> = None;
                let mut next_bytes: Option<Vec<u8>> = None;
                let mut entered = 0u64;
                let mut current_volume: f32 = 0.85;
                let mut last_device_check = Instant::now();

                loop {
                    while let Ok(cmd) = rx.try_recv() {
                        match cmd {
                            AudioCmd::LoadAndPlay { bytes, volume } => {
                                if let Some(old) = sink.take() {
                                    old.stop();
                                }
                                fin_c.store(false, Ordering::SeqCst);
                                pos_c.store(0, Ordering::SeqCst);
                                next_bytes = None;
                                entered = slot_c.entered.load(Ordering::Acquire);
                                current_volume = volume.clamp(0.0, 1.5);

                                // Always pick up the latest Windows default output device on new track
                                let latest_dev = current_default_output_name();
                                if stream_pair.is_none() || latest_dev != active_device_name {
                                    drop(stream_pair.take());
                                    stream_pair = OutputStream::try_default().ok();
                                    active_device_name = latest_dev;
                                }

                                if let Some((_, ref handle)) = stream_pair {
                                    if let Some(new_sink) = spawn_sink_for_bytes(
                                        handle,
                                        &bytes,
                                        current_volume,
                                        0,
                                        true,
                                        &fx_c,
                                        &pos_c,
                                        &slot_c,
                                    ) {
                                        current_bytes = Some(bytes);
                                        has_c.store(true, Ordering::SeqCst);
                                        playing_c.store(true, Ordering::SeqCst);
                                        sink = Some(new_sink);
                                    } else {
                                        current_bytes = None;
                                        has_c.store(false, Ordering::SeqCst);
                                        playing_c.store(false, Ordering::SeqCst);
                                    }
                                } else {
                                    current_bytes = Some(bytes);
                                    has_c.store(false, Ordering::SeqCst);
                                    playing_c.store(false, Ordering::SeqCst);
                                }
                            }
                            AudioCmd::Play => {
                                if let Some(s) = &sink {
                                    s.play();
                                    playing_c.store(true, Ordering::SeqCst);
                                }
                            }
                            AudioCmd::Pause => {
                                if let Some(s) = &sink {
                                    s.pause();
                                    playing_c.store(false, Ordering::SeqCst);
                                }
                            }
                            AudioCmd::Seek(ms) => {
                                if let Some(s) = &sink {
                                    let _ = s.try_seek(Duration::from_millis(ms));
                                    pos_c.store(ms, Ordering::SeqCst);
                                }
                            }
                            AudioCmd::SetVolume(vol) => {
                                current_volume = vol.clamp(0.0, 1.5);
                                if let Some(s) = &sink {
                                    s.set_volume(current_volume);
                                }
                            }
                            AudioCmd::Next(bytes) => next_bytes = Some(bytes),
                            AudioCmd::Stop => {
                                next_bytes = None;
                                if let Some(old) = sink.take() {
                                    old.stop();
                                }
                                current_bytes = None;
                                has_c.store(false, Ordering::SeqCst);
                                playing_c.store(false, Ordering::SeqCst);
                                pos_c.store(0, Ordering::SeqCst);
                                fin_c.store(false, Ordering::SeqCst);
                            }
                        }
                    }

                    let now = slot_c.entered.load(Ordering::Acquire);
                    if now != entered {
                        entered = now;
                        if next_bytes.is_some() {
                            current_bytes = next_bytes.take();
                        }
                    }

                    // Hot-swap audio output automatically whenever Windows default playback device changes
                    // (e.g. switching Headphones <-> Speakers, unplugging headset, connecting Bluetooth!)
                    if last_device_check.elapsed() >= Duration::from_millis(400) {
                        last_device_check = Instant::now();
                        let latest_dev = current_default_output_name();
                        if latest_dev != active_device_name || stream_pair.is_none() {
                            let had_track = has_c.load(Ordering::SeqCst);
                            let was_playing = playing_c.load(Ordering::SeqCst);
                            let saved_pos_ms = pos_c.load(Ordering::SeqCst);

                            if let Some(old) = sink.take() {
                                old.stop();
                            }
                            stream_pair = None;
                            slot_c.lost.store(true, Ordering::Release);

                            if let Ok((new_stream, new_handle)) = OutputStream::try_default() {
                                active_device_name = latest_dev;
                                if had_track {
                                    if let Some(ref bytes) = current_bytes {
                                        if let Some(new_sink) = spawn_sink_for_bytes(
                                            &new_handle,
                                            bytes,
                                            current_volume,
                                            saved_pos_ms,
                                            was_playing,
                                            &fx_c,
                                            &pos_c,
                                            &slot_c,
                                        ) {
                                            sink = Some(new_sink);
                                            has_c.store(true, Ordering::SeqCst);
                                            playing_c.store(was_playing, Ordering::SeqCst);
                                            fin_c.store(false, Ordering::SeqCst);
                                        }
                                    }
                                }
                                stream_pair = Some((new_stream, new_handle));
                            }
                        }
                    }

                    if stream_pair.is_some() {
                        if let Some(s) = &sink {
                            if s.empty() {
                                if has_c.swap(false, Ordering::SeqCst) {
                                    playing_c.store(false, Ordering::SeqCst);
                                    fin_c.store(true, Ordering::SeqCst);
                                    current_bytes = None;
                                }
                            }
                        }
                    }

                    thread::sleep(Duration::from_millis(12));
                }
            })
            .ok();

        Self {
            tx,
            position_ms,
            is_playing,
            has_track,
            finished,
            fx,
            slot,
        }
    }

    pub fn set_fx(&self, speed: f32, pitch_st: f32, link_speed_pitch: bool, reverb: bool) {
        self.fx
            .speed_bits
            .store(speed.clamp(0.5, 2.0).to_bits(), Ordering::Relaxed);
        self.fx
            .pitch_st_bits
            .store(pitch_st.clamp(-12.0, 12.0).to_bits(), Ordering::Relaxed);
        self.fx
            .link_speed_pitch
            .store(link_speed_pitch, Ordering::Relaxed);
        self.fx.reverb_enabled.store(reverb, Ordering::Relaxed);
    }

    pub fn set_eq(&self, enabled: bool, bands_db: [f32; 10]) {
        self.fx.eq_enabled.store(enabled, Ordering::Relaxed);
        for (i, &db) in bands_db.iter().enumerate() {
            self.fx.eq_bands_bits[i].store(db.clamp(-12.0, 12.0).to_bits(), Ordering::Relaxed);
        }
    }

    /// Hands over the passage to the next song.
    pub fn set_next(&self, mix: NextMix) {
        let _ = self.tx.send(AudioCmd::Next(mix.bytes.clone()));
        self.slot.lost.store(false, Ordering::Release);
        if let Ok(mut incoming) = self.slot.incoming.lock() {
            *incoming = Some(mix);
            self.slot.waiting.store(true, Ordering::Release);
        }
    }

    /// Number of songs entered through a passage so far.
    pub fn entered(&self) -> u64 {
        self.slot.entered.load(Ordering::Acquire)
    }

    pub fn take_lost(&self) -> bool {
        self.slot.lost.swap(false, Ordering::AcqRel)
    }

    /// The passage is no longer wanted. One already being heard goes to its end.
    pub fn cancel_next(&self) {
        if let Ok(mut incoming) = self.slot.incoming.lock() {
            *incoming = None;
            self.slot.waiting.store(true, Ordering::Release);
        }
    }

    fn drop_waiting(&self) {
        if let Ok(mut incoming) = self.slot.incoming.lock() {
            *incoming = None;
            self.slot.waiting.store(false, Ordering::Release);
        }
    }

    pub fn load_and_play(&self, bytes: Vec<u8>, volume: f32) {
        self.drop_waiting();
        // Synchronously reset position & has_track BEFORE sending async command so the 120fps
        // ticker NEVER reads a stale position from the previous track (fixes lyrics jumping to end!)
        self.has_track.store(false, Ordering::SeqCst);
        self.position_ms.store(0, Ordering::SeqCst);
        self.finished.store(false, Ordering::SeqCst);
        let _ = self.tx.send(AudioCmd::LoadAndPlay { bytes, volume });
    }

    pub fn play(&self) {
        let _ = self.tx.send(AudioCmd::Play);
    }

    pub fn pause(&self) {
        let _ = self.tx.send(AudioCmd::Pause);
    }

    pub fn seek(&self, ms: u64) {
        self.position_ms.store(ms, Ordering::SeqCst);
        let _ = self.tx.send(AudioCmd::Seek(ms));
    }

    pub fn set_volume(&self, volume: f32) {
        let _ = self.tx.send(AudioCmd::SetVolume(volume));
    }

    pub fn stop(&self) {
        self.drop_waiting();
        self.has_track.store(false, Ordering::SeqCst);
        self.is_playing.store(false, Ordering::SeqCst);
        self.position_ms.store(0, Ordering::SeqCst);
        self.finished.store(false, Ordering::SeqCst);
        let _ = self.tx.send(AudioCmd::Stop);
    }

    pub fn position_ms(&self) -> u64 {
        self.position_ms.load(Ordering::Relaxed)
    }

    pub fn has_track(&self) -> bool {
        self.has_track.load(Ordering::Relaxed)
    }

    pub fn take_finished(&self) -> bool {
        self.finished.swap(false, Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transitions::{Choice, Style, Voices, analyze, plan, render};

    fn wav(rate: u32, secs: u32, hz: f32) -> Vec<u8> {
        let n = rate * secs;
        let mut w = Vec::new();
        w.extend(b"RIFF");
        w.extend((36 + n * 4).to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        w.extend([1, 0, 2, 0]);
        w.extend(rate.to_le_bytes());
        w.extend((rate * 4).to_le_bytes());
        w.extend([4, 0, 16, 0]);
        w.extend(b"data");
        w.extend((n * 4).to_le_bytes());
        for i in 0..n {
            let t = i as f32 / rate as f32;
            // Louder and louder, so that no two places are alike.
            let v = (std::f32::consts::TAU * hz * t).sin() * (0.1 + 0.4 * t / secs as f32);
            let s = (v * 32767.0) as i16;
            w.extend(s.to_le_bytes());
            w.extend(s.to_le_bytes());
        }
        w
    }

    fn close(a: &[Frame], b: &[Frame], by: f32) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x[0] - y[0]).abs() < by && (x[1] - y[1]).abs() < by)
    }

    fn source(bytes: &[u8]) -> (FxSource, Arc<MixSlot>, Arc<AtomicU64>) {
        let (slot, pos) = (Arc::new(MixSlot::default()), Arc::new(AtomicU64::new(0)));
        let fx = Arc::new(AudioFxShared::new());
        let deck = Deck::open(bytes.to_vec()).unwrap();
        (FxSource::new(deck, fx, Arc::clone(&pos), Arc::clone(&slot)), slot, pos)
    }

    fn read(src: &mut FxSource, frames: usize) -> Vec<Frame> {
        (0..frames).map_while(|_| Some([src.next()?, src.next()?])).collect()
    }

    fn put(slot: &MixSlot, a: &[Frame], b: &[Frame], bytes_b: &[u8]) -> (crate::transitions::Plan, Vec<Frame>, u64) {
        let p = plan(&analyze(a), &analyze(b), Voices::default(), Choice { style: Style::Fade, bars: 2, ..Default::default() }).unwrap();
        let passage = render(&a[p.out as usize..], &b[..p.b_frames(0)], &p, 0);
        let (pcm, resume) = (passage.pcm.clone(), passage.resume);
        let mut deck = Deck::open(bytes_b.to_vec()).unwrap();
        deck.seek(resume).unwrap();
        *slot.incoming.lock().unwrap() = Some(NextMix { out: p.out, passage, deck, bytes: bytes_b.to_vec() });
        slot.waiting.store(true, Ordering::Release);
        (p, pcm, resume)
    }

    #[test]
    fn seeks_to_the_exact_frame() {
        for rate in [44_100, 48_000] {
            let bytes = wav(rate, 20, 330.0);
            let all = decode(bytes.clone()).unwrap();
            assert!((all.len() as i64 - 20 * RATE as i64).abs() < 4, "{}", all.len());
            let mut deck = Deck::open(bytes).unwrap();
            for at in [700_001usize, 3, 400_000] {
                deck.seek(at as u64).unwrap();
                let got: Vec<Frame> = (0..2000).filter_map(|_| deck.next()).collect();
                assert!(close(&got, &all[at..at + 2000], 0.001), "{rate} {at}");
            }
        }
    }

    #[test]
    fn plays_through_a_passage_without_a_seam() {
        let (ba, bb) = (wav(44_100, 45, 220.0), wav(48_000, 50, 277.0));
        let (a, b) = (decode(ba.clone()).unwrap(), decode(bb.clone()).unwrap());
        let (mut src, slot, pos) = source(&ba);
        let (p, pcm, resume) = put(&slot, &a, &b, &bb);
        let out = p.out as usize;
        let got = read(&mut src, out + pcm.len() + 100_000);
        assert!(close(&got[1000..out], &a[1000..out], 0.002));
        assert!(close(&got[out..out + pcm.len()], &pcm, 0.002));
        let r = resume as usize;
        assert!(close(&got[out + pcm.len()..], &b[r..r + 100_000], 0.004));
        assert_eq!(slot.entered.load(Ordering::Acquire), 1);
        let want = (r + 100_000) as f64 / RATE as f64 * 1000.0;
        assert!((pos.load(Ordering::SeqCst) as f64 - want).abs() < 60.0, "{} {want}", pos.load(Ordering::SeqCst));
        // From there on, the second song is an ordinary one.
        src.goto(Duration::from_secs(5)).unwrap();
        let back = read(&mut src, 3000);
        let five = 5 * RATE as usize;
        assert!(close(&back[1000..], &b[five + 1000..five + 3000], 0.004));
        // And it ends where it should.
        let rest = read(&mut src, 60 * RATE as usize).len();
        assert!((rest as i64 - (45 * RATE as i64 - 3000)).abs() < RATE as i64, "{rest}");
    }

    #[test]
    fn jumps_keep_or_join_the_passage_and_it_can_be_cancelled() {
        let (ba, bb) = (wav(44_100, 45, 220.0), wav(44_100, 50, 277.0));
        let (a, b) = (decode(ba.clone()).unwrap(), decode(bb.clone()).unwrap());
        let (mut src, slot, _) = source(&ba);
        let (p, pcm, _) = put(&slot, &a, &b, &bb);
        read(&mut src, 1000);
        // Near the end, then the passage still comes on time.
        let before = p.out - RATE as u64;
        src.goto(Duration::from_secs_f64(before as f64 / RATE as f64)).unwrap();
        let got = read(&mut src, RATE as usize + 5000);
        let n = RATE as usize;
        assert!(close(&got[n + 1000..n + 5000], &pcm[1000..5000], 0.002));
        assert_eq!(slot.entered.load(Ordering::Acquire), 0);
        // Straight into it.
        src.goto(Duration::from_secs_f64((p.out + 4410) as f64 / RATE as f64)).unwrap();
        let got = read(&mut src, 3000);
        assert!(close(&got[1000..], &pcm[4410 + 1000..4410 + 3000], 0.002));

        let (mut src, slot, _) = source(&ba);
        put(&slot, &a, &b, &bb);
        read(&mut src, 1000);
        assert!(src.mix.is_some());
        *slot.incoming.lock().unwrap() = None;
        slot.waiting.store(true, Ordering::Release);
        let all = read(&mut src, 50 * RATE as usize);
        assert!(src.mix.is_none());
        assert!((all.len() as i64 + 1000 - a.len() as i64).abs() < RATE as i64, "{}", all.len());
    }

    /// LOOM_SONGS=folder cargo test real_songs -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_songs() {
        let dir = std::env::var("LOOM_SONGS").unwrap();
        let mut last: Option<(crate::transitions::Analysis, Vec<Frame>)> = None;
        for e in std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.metadata().unwrap().len() > 1_000_000).skip(std::env::var("SKIP").map_or(0, |s| s.parse().unwrap())).take(8) {
            let bytes = std::fs::read(e.path()).unwrap();
            let t = Instant::now();
            let Ok(pcm) = decode(bytes.clone()) else { println!("unreadable"); continue };
            let decoded = t.elapsed();
            let an = analyze(&pcm);
            let took = t.elapsed();
            let mut deck = Deck::open(bytes).unwrap();
            let mut worst = 0.0f32;
            for at in [1_234_567usize, 50_001, 3_000_003] {
                let t = Instant::now();
                deck.seek(at as u64).unwrap();
                let got: Vec<Frame> = (0..4000).filter_map(|_| deck.next()).collect();
                worst = got.iter().zip(&pcm[at..]).map(|(x, y)| (x[0] - y[0]).abs()).fold(worst, f32::max);
                assert!(t.elapsed().as_secs() < 2);
            }
            println!("{:>6.1}s bpm {:>6.2} steady {:.2}/{:.2} {} start {:.2} end {:.2} decode {:?} all {:?} seek error {:.5}",
                pcm.len() as f64 / RATE as f64, an.bpm, an.steady_in, an.steady_out, an.camelot(), an.start, an.end, decoded, took, worst);
            if let Some((pa, prev)) = &last {
                let p = plan(pa, &an, Voices::default(), Choice::default());
                if let Some(mut p) = p {
                    crate::transitions::tighten(&prev[p.out as usize..], &pcm[..p.b_frames(0)], &mut p);
                    let (out, len) = (p.out as usize, p.len as usize);
                    let m = render(&prev[out..], &pcm[..p.b_frames(0)], &p, 0);
                    let rms = |f: &[Frame]| (f.iter().map(|x| x[0] * x[0]).sum::<f32>() / f.len().max(1) as f32).sqrt();
                    let sec = RATE as usize;
                    let usual = rms(&prev[out - 8 * sec..out]).min(rms(&pcm[m.resume as usize..m.resume as usize + 8 * sec]));
                    let levels: Vec<String> = m.pcm[..len].chunks(sec).map(|c| format!("{:.1}", rms(c) / usual)).collect();
                    let b: Vec<Frame> = (0..len).map(|i| crate::transitions::cubic(&pcm, m.b_at(i as f64))).collect();
                    let (lag, peak, _) = crate::transitions::beat_lag(&prev[out..out + len], &b, p.beat);
                    println!("   {:?} {} bars ratio {:.3} out {:.1} in {:.2}  beats apart {:.0} ms ({:.2})  level {}",
                        p.style, p.bars, p.ratio, out as f64 / RATE as f64, p.b_in, lag * 1000.0, peak, levels.join(" "));
                }
            }
            last = Some((an, pcm));
        }
    }
}
