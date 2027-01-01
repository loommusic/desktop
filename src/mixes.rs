//! Taste engine: quick picks and daily mixes.
//!
//! The listener's own library (history, likes, playlists, monthly top) and a small local log of
//! full plays and skips give every artist and song a weight. Each mix then starts from one artist
//! the listener loves: the YouTube Music radio of one of their songs brings discoveries, and songs
//! they already know from the same circle are woven in between.

use crate::api::{self, ApiTrack, ApiWrapped};
use crate::youtube;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: u64 = 86_400;
const MIX_LEN: usize = 30;
const MIX_MIN: usize = 8;
const DISCOVERY_LEN: usize = 25;
const RADIO_SEEDS: usize = 8;
const MAX_ARTIST_MIXES: usize = 4;
const MAX_LOGGED_SONGS: usize = 800;

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn today() -> u64 {
    now_secs() / DAY
}

// ─── Identity ───────────────────────────────────────────────────────────────

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn artist_key(t: &ApiTrack) -> String {
    t.artists.first().map(|a| norm(a)).unwrap_or_default()
}

/// Same song across sources: "Title (feat. X)" and "Title - Radio Edit" share one key.
pub fn song_key(t: &ApiTrack) -> String {
    let title = t.title.to_lowercase();
    let cut = ["(", "[", " - ", " feat", " ft."]
        .iter()
        .filter_map(|p| title.find(p))
        .filter(|i| *i > 0)
        .min()
        .unwrap_or(title.len());
    let base = norm(&title[..cut]);
    let base = if base.is_empty() { norm(&title) } else { base };
    format!("{base}|{}", artist_key(t))
}

/// Altered versions and non-songs that radios sometimes return.
fn is_filler(t: &ApiTrack) -> bool {
    let title = t.title.to_lowercase();
    let altered = [
        "sped up", "speed up", "slowed", "nightcore", "karaoke", "8d audio", "instrumental", "reverb", "cover)",
        "remix", "1 hour",
    ];
    altered.iter().any(|w| title.contains(w))
        || (t.duration_ms > 0 && !(60_000..=600_000).contains(&t.duration_ms))
}

// ─── Local listening log ────────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
pub struct SongLog {
    pub track: ApiTrack,
    pub plays: u32,
    pub skips: u32,
    /// Seconds since the epoch.
    pub last: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct TasteLog {
    songs: HashMap<String, SongLog>,
}

impl TasteLog {
    pub fn note(&mut self, track: &ApiTrack, skipped: bool, now: u64) {
        let song = self.songs.entry(song_key(track)).or_insert_with(|| SongLog {
            track: track.clone(),
            plays: 0,
            skips: 0,
            last: now,
        });
        if skipped {
            song.skips += 1;
        } else {
            song.plays += 1;
        }
        song.last = now;
        if self.songs.len() > MAX_LOGGED_SONGS {
            let oldest = self.songs.iter().min_by_key(|(_, s)| s.last).map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.songs.remove(&k);
            }
        }
    }

    fn disliked(&self, key: &str) -> bool {
        self.songs.get(key).is_some_and(|s| s.skips >= 2 && s.skips > s.plays * 2)
    }
}

// ─── Saved state ────────────────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
pub struct DailyMix {
    pub number: usize,
    pub title: String,
    pub blurb: String,
    pub tracks: Vec<ApiTrack>,
}

/// A song the listener has not played, with the artist that led to it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Fresh {
    pub track: ApiTrack,
    pub because: String,
}

/// Most played this month, from Wrapped.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Month {
    pub artists: Vec<(String, u64)>,
    pub tracks: Vec<(String, u64)>,
}

impl From<ApiWrapped> for Month {
    fn from(w: ApiWrapped) -> Self {
        Month {
            artists: w.top_artists.into_iter().map(|a| (a.name, a.plays)).collect(),
            tracks: w.top_tracks.into_iter().map(|t| (t.track_id, t.plays)).collect(),
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Daily {
    pub day: u64,
    pub mixes: Vec<DailyMix>,
    pub fresh: Vec<Fresh>,
    pub month: Month,
}

fn file(kind: &str, user_id: &str) -> Option<PathBuf> {
    let safe: String = user_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    Some(api::data_dir()?.join(format!("{kind}-{safe}.json")))
}

fn load<T: for<'de> Deserialize<'de> + Default>(kind: &str, user_id: &str) -> T {
    file(kind, user_id)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save<T: Serialize>(kind: &str, user_id: &str, value: &T) {
    let (Some(path), Ok(json)) = (file(kind, user_id), serde_json::to_string(value)) else {
        return;
    };
    // Written aside then renamed: closing the app mid-write never leaves a broken file.
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, json).is_ok() {
        let _ = std::fs::rename(tmp, path);
    }
}

pub fn load_mixing(user_id: &str) -> crate::mix_store::Settings {
    load("mixing", user_id)
}

pub fn save_mixing(user_id: &str, settings: &crate::mix_store::Settings) {
    save("mixing", user_id, settings);
}

pub fn load_log(user_id: &str) -> TasteLog {
    load("taste", user_id)
}

pub fn save_log(user_id: &str, log: &TasteLog) {
    save("taste", user_id, log);
}

pub fn load_daily(user_id: &str) -> Daily {
    load("mixes", user_id)
}

pub fn save_daily(user_id: &str, daily: &Daily) {
    save("mixes", user_id, daily);
}

// ─── Home ───────────────────────────────────────────────────────────────────

/// What the app showed last, to open on it next time instead of waiting for the network.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct HomeSnapshot {
    pub user: Option<api::UserProfile>,
    pub playlists: Vec<api::ApiPlaylist>,
    pub playlist_covers: std::collections::HashMap<String, Vec<String>>,
    pub playlist_counts: std::collections::HashMap<String, usize>,
    pub playlist_tracks: Vec<ApiTrack>,
    pub liked: Vec<ApiTrack>,
    pub history: Vec<ApiTrack>,
    pub recommendations: Vec<ApiTrack>,
    pub current: Option<ApiTrack>,
    pub queue: Vec<ApiTrack>,
}

pub fn load_home() -> HomeSnapshot {
    load("home", "last")
}

pub fn save_home(home: &HomeSnapshot) {
    save("home", "last", home);
}

pub fn forget_home() {
    if let Some(path) = file("home", "last") {
        let _ = std::fs::remove_file(path);
    }
}

// ─── Taste ──────────────────────────────────────────────────────────────────

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
    }

    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u32 << 24) as f32
    }

    /// Weighted shuffle: heavier items tend to come first without always being the same ones.
    fn shuffle_by<T>(&mut self, items: Vec<T>, weight: impl Fn(&T) -> f32) -> Vec<T> {
        let mut keyed: Vec<(f32, T)> = items
            .into_iter()
            .map(|t| (-self.unit().max(1e-6).ln() / weight(&t).max(0.01), t))
            .collect();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
        keyed.into_iter().map(|(_, t)| t).collect()
    }
}

struct Song {
    track: ApiTrack,
    score: f32,
    /// Times heard, as far as we can tell.
    plays: u64,
    liked: bool,
    /// In the last plays, or played on this computer in the last two weeks.
    recent: bool,
}

/// Everything known about the listener, weighted.
pub struct Taste {
    songs: HashMap<String, Song>,
    artists: HashMap<String, (String, f32)>,
    last_played: HashSet<String>,
    log: TasteLog,
}

pub struct Sources<'a> {
    /// Newest first, repeats kept: they show what is on repeat.
    pub history: &'a [ApiTrack],
    pub liked: &'a [ApiTrack],
    pub playlists: &'a [ApiTrack],
    pub month: &'a Month,
    pub log: &'a TasteLog,
}

impl Taste {
    pub fn new(src: &Sources) -> Self {
        let mut taste = Taste {
            songs: HashMap::new(),
            artists: HashMap::new(),
            last_played: src.history.iter().take(3).map(song_key).collect(),
            log: src.log.clone(),
        };
        for (i, t) in src.history.iter().enumerate() {
            let weight = 3.0 * 0.98_f32.powi(i as i32);
            let song = taste.add(t, weight);
            song.plays += 1;
            song.recent = true;
        }
        for t in src.liked {
            taste.add(t, 2.0).liked = true;
        }
        for t in src.playlists {
            taste.add(t, 0.8);
        }
        let now = now_secs();
        for s in src.log.songs.values() {
            let age_days = now.saturating_sub(s.last) as f32 / DAY as f32;
            let weight = (s.plays as f32 - s.skips as f32 * 1.5) * 0.5_f32.powf(age_days / 21.0) * 2.0;
            let song = taste.add(&s.track, weight);
            // The server history already holds some of these plays.
            song.plays = song.plays.max(s.plays as u64);
            song.recent |= age_days < 14.0;
        }
        for (id, plays) in &src.month.tracks {
            if let Some(song) = taste.songs.values_mut().find(|s| s.track.id == *id) {
                song.plays = song.plays.max(*plays);
                song.score += (*plays as f32).sqrt() * 1.5;
            }
        }
        let most = src.month.artists.iter().map(|a| a.1).max().unwrap_or(1).max(1) as f32;
        for (name, plays) in &src.month.artists {
            let entry = taste.artists.entry(norm(name)).or_insert_with(|| (name.clone(), 0.0));
            entry.1 += 14.0 * *plays as f32 / most;
        }
        taste
    }

    fn add(&mut self, t: &ApiTrack, weight: f32) -> &mut Song {
        let artist = artist_key(t);
        if !artist.is_empty() && artist != "unknownartist" {
            let entry = self.artists.entry(artist).or_insert_with(|| (t.artists[0].clone(), 0.0));
            entry.1 += weight;
        }
        let song = self.songs.entry(song_key(t)).or_insert_with(|| Song {
            track: t.clone(),
            score: 0.0,
            plays: 0,
            liked: false,
            recent: false,
        });
        song.score += weight;
        // Keep the richest copy.
        if song.track.cover_url.is_none() && t.cover_url.is_some() {
            song.track = t.clone();
        }
        song
    }

    fn knows(&self, key: &str) -> bool {
        self.songs.contains_key(key)
    }

    /// One song for each of the artists that will anchor today's mixes. The two favourites are
    /// always there, the others rotate from day to day.
    pub fn seeds(&self, day: u64) -> Vec<ApiTrack> {
        let mut rng = Rng::new(day);
        let mut ranked: Vec<(&String, f32)> = self
            .artists
            .iter()
            .filter(|(_, (_, s))| *s > 0.0)
            .map(|(k, (_, s))| (k, *s))
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        ranked.truncate(18);
        let rest = ranked.split_off(ranked.len().min(2));
        ranked.extend(rng.shuffle_by(rest, |a| a.1));
        ranked
            .into_iter()
            .filter_map(|(artist, _)| {
                let mut own: Vec<&Song> = self
                    .songs
                    .values()
                    .filter(|s| s.score > 0.0 && artist_key(&s.track) == *artist)
                    .collect();
                own.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.track.id.cmp(&b.track.id)));
                own.truncate(4);
                rng.shuffle_by(own, |s| s.score).first().map(|s| s.track.clone())
            })
            .take(RADIO_SEEDS)
            .collect()
    }

    pub fn build(&self, radios: Vec<Radio>, day: u64, month: Month) -> Daily {
        let mut rng = Rng::new(day ^ 0x5EED);
        let radios: Vec<Radio> = radios
            .into_iter()
            .map(|mut r| {
                r.tracks.retain(|t| !is_filler(t) && !self.log.disliked(&song_key(t)));
                r
            })
            .filter(|r| !r.tracks.is_empty())
            .collect();
        let circle = |r: &Radio| -> HashSet<String> {
            r.tracks.iter().map(artist_key).chain([artist_key(&r.seed)]).collect()
        };

        // Radios of neighbouring artists return the same names: keep the ones that differ.
        let mut chosen: Vec<usize> = Vec::new();
        for limit in [0.35, 0.6, 1.1] {
            for (i, r) in radios.iter().enumerate() {
                if chosen.len() == MAX_ARTIST_MIXES || chosen.contains(&i) {
                    continue;
                }
                let mine = circle(r);
                let near = chosen.iter().any(|j| {
                    let other = circle(&radios[*j]);
                    let common = mine.intersection(&other).count() as f32;
                    common / mine.len().min(other.len()).max(1) as f32 >= limit
                });
                if !near {
                    chosen.push(i);
                }
            }
        }

        // Every mix opens with its own seed: the others may not take it.
        let mut used: HashSet<String> = chosen.iter().map(|i| song_key(&radios[*i].seed)).collect();
        let mut mixes: Vec<DailyMix> = Vec::new();
        for i in &chosen {
            let radio = &radios[*i];
            used.remove(&song_key(&radio.seed));
            let anchor = artist_key(&radio.seed);
            let around = circle(radio);
            let known: Vec<(ApiTrack, f32)> = self
                .songs
                .values()
                .filter(|s| s.score > 0.0 && around.contains(&artist_key(&s.track)))
                .map(|s| (s.track.clone(), s.score * if artist_key(&s.track) == anchor { 1.6 } else { 1.0 }))
                .collect();
            let mut known = sorted(known);
            known = rng.shuffle_by(known, |k| k.1);
            let familiar: Vec<ApiTrack> = [radio.seed.clone()].into_iter().chain(known.into_iter().map(|k| k.0)).collect();
            let fresh: Vec<ApiTrack> = radio.tracks.iter().filter(|t| !self.knows(&song_key(t))).cloned().collect();
            let tracks = weave(familiar, fresh, MIX_LEN, 3, &mut used);
            if tracks.len() < MIX_MIN {
                continue;
            }
            mixes.push(DailyMix {
                number: mixes.len() + 1,
                title: radio.seed.artists.first().cloned().unwrap_or_default(),
                blurb: blurb(&tracks, &anchor),
                tracks,
            });
        }

        // Songs by artists absent from the library, one each, taken from every radio in turn.
        let mut fresh: Vec<Fresh> = Vec::new();
        let mut names = HashSet::new();
        let longest = radios.iter().map(|r| r.tracks.len()).max().unwrap_or(0);
        for k in 0..longest {
            for r in &radios {
                let Some(t) = r.tracks.get(k) else { continue };
                let (key, artist) = (song_key(t), artist_key(t));
                if !self.knows(&key) && !self.artists.contains_key(&artist) && !used.contains(&key) && names.insert(artist) {
                    fresh.push(Fresh {
                        track: t.clone(),
                        because: r.seed.artists.first().cloned().unwrap_or_default(),
                    });
                }
            }
        }
        // Artists already heard in today's other mixes come last.
        let heard: HashSet<String> = mixes.iter().flat_map(|m| m.tracks.iter().map(artist_key)).collect();
        fresh.sort_by_key(|f| heard.contains(&artist_key(&f.track)));
        if fresh.len() >= MIX_MIN {
            let tracks: Vec<ApiTrack> = fresh.iter().take(DISCOVERY_LEN).map(|f| f.track.clone()).collect();
            mixes.push(DailyMix {
                number: mixes.len() + 1,
                title: "Discovery".into(),
                blurb: format!("{} artists you have never played", tracks.len()),
                tracks,
            });
        }
        // Quick picks also draw from new songs by artists the listener already knows.
        for r in &radios {
            for t in r.tracks.iter().take(12) {
                let key = song_key(t);
                if !self.knows(&key) && !fresh.iter().any(|f| song_key(&f.track) == key) {
                    fresh.push(Fresh {
                        track: t.clone(),
                        because: r.seed.artists.first().cloned().unwrap_or_default(),
                    });
                }
            }
        }
        Daily { day, mixes, fresh, month }
    }

    /// Offline fallback: the library alone, split so that an artist stays in a single mix.
    pub fn build_offline(&self, day: u64) -> Vec<DailyMix> {
        let mut groups: HashMap<String, Vec<(ApiTrack, f32)>> = HashMap::new();
        for s in self.songs.values().filter(|s| s.score > 0.0) {
            groups.entry(artist_key(&s.track)).or_default().push((s.track.clone(), s.score));
        }
        let mut groups: Vec<_> = groups.into_values().map(sorted).collect();
        groups.sort_by(|a, b| {
            let sum = |g: &[(ApiTrack, f32)]| g.iter().map(|t| t.1).sum::<f32>();
            sum(b).total_cmp(&sum(a)).then_with(|| a[0].0.id.cmp(&b[0].0.id))
        });
        let total: usize = groups.iter().map(|g| g.len().min(6)).sum();
        let count = (total / MIX_MIN).min(groups.len()).min(MAX_ARTIST_MIXES);
        let mut bins: Vec<Vec<ApiTrack>> = vec![Vec::new(); count];
        for g in groups {
            if let Some(bin) = bins.iter_mut().min_by_key(|b| b.len()) {
                bin.extend(g.into_iter().take(6).map(|t| t.0));
            }
        }
        let mut rng = Rng::new(day);
        let mut used = HashSet::new();
        let mut mixes: Vec<DailyMix> = Vec::new();
        for bin in bins {
            let Some(first) = bin.first().cloned() else { continue };
            let anchor = artist_key(&first);
            let rest = rng.shuffle_by(bin, |_| 1.0);
            let tracks = weave([first.clone()].into_iter().chain(rest).collect(), Vec::new(), MIX_LEN, 6, &mut used);
            if tracks.len() < 4 {
                continue;
            }
            mixes.push(DailyMix {
                number: mixes.len() + 1,
                title: first.artists.first().cloned().unwrap_or_default(),
                blurb: blurb(&tracks, &anchor),
                tracks,
            });
        }
        mixes
    }

    /// Songs for right now: new finds, what is on repeat and forgotten favourites, each with the
    /// reason it is there. Another `seed` gives another set.
    pub fn quick_picks(&self, fresh: &[Fresh], suggestions: &[ApiTrack], seed: u64, n: usize) -> Vec<Pick> {
        let mut rng = Rng::new(seed);
        let ok = |key: &str| !self.last_played.contains(key) && !self.log.disliked(key);
        let new: Vec<Pick> = fresh
            .iter()
            .filter(|f| {
                let key = song_key(&f.track);
                ok(&key) && !self.knows(&key)
            })
            .map(|f| {
                let own = artist_key(&f.track) == norm(&f.because);
                Pick::new(&f.track, if own { format!("More from {}", f.because) } else { format!("New, close to {}", f.because) })
            })
            .collect();
        let mut repeat = Vec::new();
        let mut back = Vec::new();
        for (key, s) in &self.songs {
            if s.score <= 0.0 || !ok(key) {
                continue;
            }
            if s.plays >= 3 {
                repeat.push((s.track.clone(), s.score));
            } else if !s.recent {
                back.push((s.track.clone(), s.score + if s.liked { 0.5 } else { 0.0 }));
            }
        }
        let liked: HashSet<String> = self.songs.iter().filter(|(_, s)| s.liked).map(|(k, _)| k.clone()).collect();
        let repeat = rng.shuffle_by(sorted(repeat), |t| t.1);
        let back = rng.shuffle_by(sorted(back), |t| t.1);
        let len = new.len() as f32;
        let mut ranked: Vec<(usize, Pick)> = new.into_iter().enumerate().collect();
        ranked = rng.shuffle_by(ranked, |(i, _)| 2.0 - *i as f32 / len.max(1.0));

        let mut lanes: [std::collections::VecDeque<Pick>; 3] = [
            ranked.into_iter().map(|p| p.1).collect(),
            repeat.into_iter().map(|t| Pick::new(&t.0, "On repeat")).collect(),
            back.into_iter()
                .map(|t| {
                    let why = if liked.contains(&song_key(&t.0)) { "Liked, not played lately" } else { "From your playlists" };
                    Pick::new(&t.0, why)
                })
                .collect(),
        ];
        let mut out: Vec<Pick> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut per_artist: HashMap<String, usize> = HashMap::new();
        let mut take = |p: Pick, out: &mut Vec<Pick>| {
            let count = per_artist.entry(artist_key(&p.track)).or_default();
            if *count < 2 && seen.insert(song_key(&p.track)) {
                *count += 1;
                out.push(p);
                return true;
            }
            false
        };
        let pattern = [0, 1, 2, 0, 2, 0, 1, 2];
        let mut step = 0;
        while out.len() < n && lanes.iter().any(|l| !l.is_empty()) {
            let lane = pattern[step % pattern.len()];
            step += 1;
            while let Some(p) = lanes[lane].pop_front() {
                if take(p, &mut out) {
                    break;
                }
            }
        }
        for t in suggestions {
            if out.len() >= n {
                break;
            }
            if ok(&song_key(t)) && !is_filler(t) {
                take(Pick::new(t, "Suggested for you"), &mut out);
            }
        }
        out
    }
}

#[derive(Clone)]
pub struct Pick {
    pub track: ApiTrack,
    pub why: String,
}

impl Pick {
    fn new(track: &ApiTrack, why: impl Into<String>) -> Self {
        Pick { track: track.clone(), why: why.into() }
    }
}

/// Hash map order is random: fix it before drawing, so a day always gives the same mixes.
fn sorted(mut v: Vec<(ApiTrack, f32)>) -> Vec<(ApiTrack, f32)> {
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
    v
}

fn blurb(tracks: &[ApiTrack], anchor: &str) -> String {
    let mut names: Vec<&str> = Vec::new();
    for t in tracks {
        if let Some(a) = t.artists.first() {
            if artist_key(t) != anchor && !names.contains(&a.as_str()) {
                names.push(a);
            }
        }
        if names.len() == 3 {
            break;
        }
    }
    if names.is_empty() { "Your favourites".into() } else { format!("With {}", names.join(", ")) }
}

/// One known song, then two discoveries, never the same artist twice in a row.
fn weave(
    familiar: Vec<ApiTrack>,
    fresh: Vec<ApiTrack>,
    len: usize,
    per_artist: usize,
    used: &mut HashSet<String>,
) -> Vec<ApiTrack> {
    let mut lanes = [familiar, fresh];
    let mut out: Vec<ApiTrack> = Vec::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    while out.len() < len {
        let first = usize::from(!out.len().is_multiple_of(3));
        let last = out.last().map(artist_key);
        let mut found = None;
        // Relax the "not twice in a row" rule only when nothing else is left.
        'search: for strict in [true, false] {
            for lane in [first, 1 - first] {
                let hit = lanes[lane].iter().position(|t| {
                    let artist = artist_key(t);
                    counts.get(&artist).copied().unwrap_or(0) < per_artist
                        && !used.contains(&song_key(t))
                        && !(strict && last.as_ref() == Some(&artist))
                });
                if let Some(i) = hit {
                    found = Some(lanes[lane].remove(i));
                    break 'search;
                }
            }
        }
        let Some(t) = found else { break };
        used.insert(song_key(&t));
        *counts.entry(artist_key(&t)).or_default() += 1;
        out.push(t);
    }
    out
}

/// "Play mix" on the home page: every mix in turn.
pub fn blend(mixes: &[DailyMix], len: usize) -> Vec<ApiTrack> {
    let longest = mixes.iter().map(|m| m.tracks.len()).max().unwrap_or(0);
    (0..longest)
        .flat_map(|i| mixes.iter().filter_map(move |m| m.tracks.get(i)))
        .take(len)
        .cloned()
        .collect()
}

// ─── Radios ─────────────────────────────────────────────────────────────────

pub struct Radio {
    pub seed: ApiTrack,
    pub tracks: Vec<ApiTrack>,
}

pub fn fetch_radio(seed: &ApiTrack, limit: usize) -> Result<Vec<ApiTrack>, String> {
    let vid = match seed.id.strip_prefix("yt:") {
        Some(v) => v.to_string(),
        None => youtube::find_youtube_video_id(seed)?,
    };
    Ok(youtube::fetch_radio_tracks(&vid, limit)?.into_iter().map(|(_, t)| t).collect())
}

/// Blocking: one thread per seed. Seeds that fail are left out.
pub fn fetch_radios(seeds: Vec<ApiTrack>) -> Vec<Radio> {
    std::thread::scope(|scope| {
        let jobs: Vec<_> = seeds
            .into_iter()
            .map(|seed| {
                scope.spawn(move || fetch_radio(&seed, 40).ok().map(|tracks| Radio { seed, tracks }))
            })
            .collect();
        jobs.into_iter().filter_map(|j| j.join().ok().flatten()).collect()
    })
}

/// Continues a queue: a radio of its last song without anything already queued.
pub fn continue_queue(seed: &ApiTrack, queue: &[ApiTrack], log: &TasteLog) -> Vec<ApiTrack> {
    let mut have: HashSet<String> = queue.iter().map(song_key).collect();
    fetch_radio(seed, 30)
        .unwrap_or_default()
        .into_iter()
        .filter(|t| !is_filler(t) && !log.disliked(&song_key(t)) && have.insert(song_key(t)))
        .take(15)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(title: &str, artist: &str) -> ApiTrack {
        ApiTrack {
            id: format!("{artist}-{title}"),
            title: title.into(),
            artists: vec![artist.into()],
            album: None,
            duration_ms: 200_000,
            cover_url: None,
        }
    }

    fn library() -> (Vec<ApiTrack>, Vec<ApiTrack>, Vec<ApiTrack>) {
        let mut history = Vec::new();
        for i in 0..40 {
            history.push(t(&format!("h{}", i % 15), &format!("Artist{}", i % 6)));
        }
        let liked = (0..20).map(|i| t(&format!("l{i}"), &format!("Artist{}", i % 9))).collect();
        let playlists = (0..30).map(|i| t(&format!("p{i}"), &format!("Artist{}", i % 12))).collect();
        (history, liked, playlists)
    }

    fn taste(log: &TasteLog) -> Taste {
        let (history, liked, playlists) = library();
        Taste::new(&Sources { history: &history, liked: &liked, playlists: &playlists, month: &Month::default(), log })
    }

    fn radios(seeds: Vec<ApiTrack>) -> Vec<Radio> {
        seeds
            .into_iter()
            .enumerate()
            .map(|(s, seed)| Radio {
                tracks: (0..40).map(|i| t(&format!("r{s}-{i}"), &format!("New{s}-{}", i % 20))).collect(),
                seed,
            })
            .collect()
    }

    #[test]
    fn same_song_from_two_sources_is_one_song() {
        assert_eq!(song_key(&t("Dedans (feat. X)", "L2B")), song_key(&t("Dedans", "l2b")));
        assert_eq!(song_key(&t("Run - Radio Edit", "Rim'K")), song_key(&t("Run", "Rim’K")));
        assert_ne!(song_key(&t("(Intro)", "A")), song_key(&t("(Outro)", "A")));
        // A cut must never land inside a multi-byte character.
        song_key(&t("İSTANBUL — été (feat. É)", "É"));
    }

    #[test]
    fn mixes_are_varied_and_stable_for_the_day() {
        let log = TasteLog::default();
        let run = || {
            let taste = taste(&log);
            taste.build(radios(taste.seeds(7)), 7, Month::default())
        };
        let (a, b) = (run(), run());
        assert_eq!(a.mixes.len(), 5);
        assert_eq!(a.mixes.last().unwrap().title, "Discovery");
        let mut all = HashSet::new();
        for (m, same) in a.mixes.iter().zip(&b.mixes) {
            assert!(m.tracks.len() >= MIX_MIN);
            let ids = |m: &DailyMix| m.tracks.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
            assert_eq!(ids(m), ids(same));
            for w in m.tracks.windows(2) {
                assert_ne!(artist_key(&w[0]), artist_key(&w[1]));
            }
            for t in &m.tracks {
                assert!(all.insert(song_key(t)), "{} is in two mixes", t.id);
            }
        }
    }

    #[test]
    fn mixes_blend_known_songs_with_discoveries() {
        let log = TasteLog::default();
        let taste = taste(&log);
        let daily = taste.build(radios(taste.seeds(3)), 3, Month::default());
        let m = &daily.mixes[0];
        let known = m.tracks.iter().filter(|t| taste.knows(&song_key(t))).count();
        assert!(known >= 3 && known <= m.tracks.len() / 2, "{known} of {}", m.tracks.len());
        assert_eq!(artist_key(&m.tracks[0]), norm(&m.title));
        let discovery = daily.mixes.last().unwrap();
        assert!(discovery.tracks.iter().all(|t| !taste.artists.contains_key(&artist_key(t))));
    }

    #[test]
    fn skipped_songs_disappear() {
        let mut log = TasteLog::default();
        let bad = t("r0-0", "New0-0");
        for _ in 0..3 {
            log.note(&bad, true, now_secs());
        }
        let taste = taste(&log);
        let daily = taste.build(radios(taste.seeds(1)), 1, Month::default());
        assert!(daily.mixes.iter().all(|m| m.tracks.iter().all(|t| t.id != bad.id)));
        let picks = taste.quick_picks(&daily.fresh, &[], 1, 200);
        assert!(picks.iter().all(|p| p.track.id != bad.id));
    }

    #[test]
    fn quick_picks_mix_reasons_and_change_with_the_seed() {
        let log = TasteLog::default();
        let taste = taste(&log);
        let daily = taste.build(radios(taste.seeds(1)), 1, Month::default());
        let picks = taste.quick_picks(&daily.fresh, &[], 1, 12);
        assert_eq!(picks.len(), 12);
        let reasons: HashSet<&str> = picks.iter().map(|p| p.why.as_str()).collect();
        assert!(reasons.len() >= 3, "{reasons:?}");
        let (history, ..) = library();
        assert!(picks.iter().all(|p| p.track.id != history[0].id), "the last song played is never suggested");
        let ids = |p: &[Pick]| p.iter().map(|p| p.track.id.clone()).collect::<Vec<_>>();
        assert_ne!(ids(&picks), ids(&taste.quick_picks(&daily.fresh, &[], 2, 12)));
    }

    #[test]
    fn an_empty_library_gives_suggestions_only() {
        let log = TasteLog::default();
        let taste = Taste::new(&Sources { history: &[], liked: &[], playlists: &[], month: &Month::default(), log: &log });
        assert!(taste.seeds(1).is_empty() && taste.build_offline(1).is_empty());
        let s = [t("a", "A"), t("b", "B")];
        assert_eq!(taste.quick_picks(&[], &s, 1, 12).len(), 2);
    }
}
