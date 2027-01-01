//! What Loom knows about mixed playlists: which ones are on, the transitions chosen by hand, and
//! what it heard in each song.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use serde::{Deserialize, Serialize};

use crate::api;
use crate::transitions::{self, Analysis, Choice, Frame, Voices};

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Source {
    pub on: bool,
    /// For every pair without a choice of its own.
    #[serde(default)]
    pub choice: Choice,
}

/// Kept per account on this computer.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    /// "liked", or the id of a playlist.
    #[serde(default)]
    sources: HashMap<String, Source>,
    #[serde(default)]
    pairs: HashMap<String, Choice>,
    /// Order chosen for Liked Songs, by track id: the server only knows when each was liked.
    #[serde(default)]
    pub liked_order: Vec<String>,
}

/// Puts `items` in the order of `keys`. Those that are not in it come first when `new_first`, or
/// last, as they were.
pub fn arrange<T>(items: &mut Vec<T>, keys: &[String], new_first: bool, key: impl Fn(&T) -> &str) {
    if keys.is_empty() {
        return;
    }
    let spots: HashMap<&str, usize> = keys.iter().enumerate().map(|(i, k)| (k.as_str(), i + 1)).collect();
    let new = if new_first { 0 } else { usize::MAX };
    items.sort_by_key(|i| spots.get(key(i)).copied().unwrap_or(new));
}

/// The fewest moves (from, to) that turn one order into the other. Both hold the same keys.
pub fn moves(from: &[String], to: &[String]) -> Vec<(usize, usize)> {
    let spots: HashMap<&String, usize> = to.iter().enumerate().map(|(i, k)| (k, i)).collect();
    let now: Vec<usize> = from.iter().filter_map(|k| spots.get(k).copied()).collect();
    // The longest run already in the right order stays where it is.
    let mut best: Vec<(usize, Option<usize>)> = Vec::with_capacity(now.len());
    for i in 0..now.len() {
        let before = (0..i).filter(|j| now[*j] < now[i]).max_by_key(|j| best[*j].0);
        best.push((before.map_or(1, |j| best[j].0 + 1), before));
    }
    let mut stays = vec![false; to.len()];
    let mut at = (0..now.len()).max_by_key(|i| best[*i].0);
    while let Some(i) = at {
        stays[now[i]] = true;
        at = best[i].1;
    }
    let mut now = now;
    let mut out = Vec::new();
    for song in (0..to.len()).filter(|s| !stays[*s]) {
        let Some(a) = now.iter().position(|s| *s == song) else { continue };
        now.remove(a);
        let b = song.checked_sub(1).and_then(|p| now.iter().position(|s| *s == p)).map_or(0, |p| p + 1);
        now.insert(b, song);
        out.push((a, b));
    }
    out
}

fn pair(source: &str, a: &str, b: &str) -> String {
    format!("{source}\n{a}\n{b}")
}

impl Settings {
    pub fn source(&self, source: &str) -> Source {
        self.sources.get(source).copied().unwrap_or_default()
    }

    pub fn set_source(&mut self, source: &str, value: Source) {
        self.sources.insert(source.to_string(), value);
    }

    pub fn own_choice(&self, source: &str, a: &str, b: &str) -> Option<Choice> {
        self.pairs.get(&pair(source, a, b)).copied()
    }

    pub fn choice(&self, source: &str, a: &str, b: &str) -> Choice {
        self.own_choice(source, a, b).unwrap_or(self.source(source).choice)
    }

    pub fn set_choice(&mut self, source: &str, a: &str, b: &str, choice: Option<Choice>) {
        let key = pair(source, a, b);
        match choice {
            Some(c) => self.pairs.insert(key, c),
            None => self.pairs.remove(&key),
        };
    }
}

/// A line of the lyrics next to a transition.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    /// Seconds: where the first line starts, where the last one ends.
    pub at: f64,
    pub text: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Song {
    pub analysis: Analysis,
    /// Size of the audio file it was heard in. Another version is heard again.
    size: usize,
    /// None until the lyrics have been asked for.
    pub sung: Option<(Option<Line>, Option<Line>)>,
}

impl Song {
    pub fn first_line(&self) -> Option<&Line> {
        self.sung.as_ref()?.0.as_ref()
    }

    /// False for a song heard by an older version, or whose lyrics are still to be asked for.
    pub fn complete(&self) -> bool {
        self.sung.is_some() && self.analysis.ears == transitions::EARS
    }

    pub fn last_line(&self) -> Option<&Line> {
        self.sung.as_ref()?.1.as_ref()
    }
}

pub fn voices(a: &Song, b: &Song) -> Voices {
    Voices { out_ends: a.last_line().map(|l| l.at), in_starts: b.first_line().map(|l| l.at) }
}

/// None for a song looked for and not found, so that its file is not looked for at each frame.
static SONGS: LazyLock<Mutex<HashMap<String, Option<Arc<Song>>>>> = LazyLock::new(Default::default);

fn path(id: &str) -> Option<PathBuf> {
    Some(api::data_dir()?.join("heard").join(format!("{:016x}.json", api::stable_hash(id))))
}

fn keep(id: &str, song: Song) -> Arc<Song> {
    if let (Some(path), Ok(json)) = (path(id), serde_json::to_string(&song)) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }
    let song = Arc::new(song);
    SONGS.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), Some(Arc::clone(&song)));
    song
}

/// What is already known of a song. Reads a small file the first time.
pub fn known(id: &str) -> Option<Arc<Song>> {
    let mut songs = SONGS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(song) = songs.get(id) {
        return song.clone();
    }
    let song = path(id)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Song>(&s).ok())
        .map(Arc::new);
    songs.insert(id.to_string(), song.clone());
    song
}

/// Listens to a whole song unless it is known already. `sung` is only called when needed.
pub fn hear(
    id: &str,
    bytes: &[u8],
    sung: impl FnOnce() -> Option<(Option<Line>, Option<Line>)>,
) -> Result<Arc<Song>, String> {
    let before = known(id).filter(|s| s.size == bytes.len());
    if let Some(song) = before.as_ref().filter(|s| s.complete()) {
        return Ok(Arc::clone(song));
    }
    let analysis = match before.as_ref().filter(|s| s.analysis.ears == transitions::EARS) {
        Some(song) => song.analysis.clone(),
        None => {
            let pcm: Vec<Frame> = crate::audio::decode(bytes.to_vec())?;
            transitions::analyze(&pcm)
        }
    };
    Ok(keep(id, Song { analysis, size: bytes.len(), sung: before.and_then(|s| s.sung.clone()).or_else(sung) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transitions::Style;

    #[test]
    fn orders_are_reached_with_few_moves() {
        let keys = |s: &str| s.chars().map(String::from).collect::<Vec<_>>();
        for (from, to, most) in [("abcdef", "bcdefa", 1), ("abcdef", "fabcde", 1), ("abcdef", "acbdfe", 2), ("abcdef", "fedcba", 5), ("ab", "ab", 0)] {
            let (mut now, to) = (keys(from), keys(to));
            let steps = moves(&now, &to);
            assert_eq!(steps.len(), most);
            for (a, b) in steps {
                let one = now.remove(a);
                now.insert(b, one);
            }
            assert_eq!(now, to);
        }
        let mut list = keys("xabc");
        arrange(&mut list, &keys("cba"), true, |k| k);
        assert_eq!(list, keys("xcba"));
        arrange(&mut list, &keys("abc"), false, |k| k);
        assert_eq!(list, keys("abcx"));
    }

    #[test]
    fn a_pair_keeps_its_own_choice_over_the_playlist() {
        let mut s = Settings::default();
        assert!(!s.source("liked").on);
        let blend = Choice { style: Style::Blend, ..Default::default() };
        let echo = Choice { style: Style::Echo, bars: 2, ..Default::default() };
        s.set_source("liked", Source { on: true, choice: blend });
        s.set_choice("liked", "a", "b", Some(echo));
        assert_eq!((s.choice("liked", "a", "b"), s.choice("liked", "b", "a")), (echo, blend));
        assert_eq!(s.choice("other", "a", "b"), Choice::default());
        let mut s: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        s.set_choice("liked", "a", "b", None);
        assert_eq!(s.choice("liked", "a", "b"), blend);
    }
}
