use rodio::{OutputStream, Sink, Source};
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

/// Custom rodio::Source powered directly by Symphonia — handles YouTube's fragmented DASH M4A
/// (`moof`/`mdat` AAC) cleanly without rodio 0.20's init-seek panic!
pub struct SymphoniaSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    track_id: u32,
    sample_buf: Vec<f32>,
    sample_idx: usize,
    channels: u16,
    sample_rate: u32,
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
        };
        // Pre-decode the first packet BEFORE handing to rodio so `channels()` and `sample_rate()`
        // reflect the true decoded stream spec rather than container header defaults!
        source.decode_next_packet();
        Ok(source)
    }

    fn decode_next_packet(&mut self) -> bool {
        self.sample_buf.clear();
        self.sample_idx = 0;

        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => return false,
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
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
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(_) => return false,
            }
        }
    }
}

impl Iterator for SymphoniaSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.sample_idx >= self.sample_buf.len() && !self.decode_next_packet() {
            return None;
        }
        let s = self.sample_buf[self.sample_idx];
        self.sample_idx += 1;
        Some(s)
    }
}

impl Source for SymphoniaSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        let secs = pos.as_secs();
        let frac = pos.subsec_nanos() as f64 / 1_000_000_000.0;
        let target = Time::new(secs, frac);
        self.format
            .seek(
                SeekMode::Coarse,
                SeekTo::Time {
                    time: target,
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|_| rodio::source::SeekError::NotSupported {
                underlying_source: "symphonia",
            })?;
        self.decoder.reset();
        self.sample_buf.clear();
        self.sample_idx = 0;
        Ok(())
    }
}

enum AudioCmd {
    LoadAndPlay { bytes: Vec<u8>, volume: f32 },
    Play,
    Pause,
    Seek(u64),
    SetVolume(f32),
    Stop,
}

#[derive(Clone)]
pub struct AudioEngine {
    tx: Sender<AudioCmd>,
    position_ms: Arc<AtomicU64>,
    #[allow(dead_code)]
    is_playing: Arc<AtomicBool>,
    has_track: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let position_ms = Arc::new(AtomicU64::new(0));
        let is_playing = Arc::new(AtomicBool::new(false));
        let has_track = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));

        let pos_c = Arc::clone(&position_ms);
        let playing_c = Arc::clone(&is_playing);
        let has_c = Arc::clone(&has_track);
        let fin_c = Arc::clone(&finished);

        thread::Builder::new()
            .name("loom-audio".into())
            .spawn(move || {
                let Ok((_stream, stream_handle)) = OutputStream::try_default() else {
                    return;
                };
                let mut sink: Option<Sink> = None;

                loop {
                    while let Ok(cmd) = rx.try_recv() {
                        match cmd {
                            AudioCmd::LoadAndPlay { bytes, volume } => {
                                if let Some(old) = sink.take() {
                                    old.stop();
                                }
                                fin_c.store(false, Ordering::SeqCst);
                                pos_c.store(0, Ordering::SeqCst);

                                match SymphoniaSource::from_bytes(bytes) {
                                    Ok(source) => {
                                        if let Ok(new_sink) = Sink::try_new(&stream_handle) {
                                            new_sink.set_volume(volume.clamp(0.0, 1.5));
                                            new_sink.append(source);
                                            new_sink.play();
                                            has_c.store(true, Ordering::SeqCst);
                                            playing_c.store(true, Ordering::SeqCst);
                                            sink = Some(new_sink);
                                        }
                                    }
                                    Err(_) => {
                                        has_c.store(false, Ordering::SeqCst);
                                        playing_c.store(false, Ordering::SeqCst);
                                    }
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
                                if let Some(s) = &sink {
                                    s.set_volume(vol.clamp(0.0, 1.5));
                                }
                            }
                            AudioCmd::Stop => {
                                if let Some(old) = sink.take() {
                                    old.stop();
                                }
                                has_c.store(false, Ordering::SeqCst);
                                playing_c.store(false, Ordering::SeqCst);
                                pos_c.store(0, Ordering::SeqCst);
                                fin_c.store(false, Ordering::SeqCst);
                            }
                        }
                    }

                    if let Some(s) = &sink {
                        if s.empty() {
                            if has_c.swap(false, Ordering::SeqCst) {
                                playing_c.store(false, Ordering::SeqCst);
                                fin_c.store(true, Ordering::SeqCst);
                            }
                        } else {
                            let ms = s.get_pos().as_millis() as u64;
                            pos_c.store(ms, Ordering::Relaxed);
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
        }
    }

    pub fn load_and_play(&self, bytes: Vec<u8>, volume: f32) {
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
