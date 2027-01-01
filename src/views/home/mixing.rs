use super::*;
use crate::audio::{self, Deck, NextMix};
use crate::mix_store::{self, Line, Song};
use crate::theme::{ACCENT_INK, ON_ACCENT};
use crate::transitions::{self, Analysis, Bass, Choice, Effect, Plan, RATE, Style, Volume};
use gpui::{PathBuilder, Rgba, point};

/// The passage waiting at the end of the current song.
pub(super) struct ReadyMix {
    next: ApiTrack,
    video_id: String,
    artists: Vec<String>,
}

#[derive(Default)]
pub(super) struct Mixing {
    pub(super) settings: mix_store::Settings,
    /// Where the queue comes from: "liked", or the id of a playlist.
    pub(super) source: Option<String>,
    /// What the passage being prepared or waiting was made for.
    wanted: Option<(String, String, Choice)>,
    ready: Option<ReadyMix>,
    missed: bool,
    entered: u64,
    checked: Option<Instant>,
    /// Source whose songs are being listened to, for their tempo and key.
    hearing: Option<String>,
    pub(super) editor: Option<Editor>,
}

#[derive(Clone)]
pub(super) struct Editor {
    source: String,
    a: ApiTrack,
    b: ApiTrack,
    error: Option<String>,
    rev: u64,
    part: Part,
}

/// What a transition is made of, each with its own line over the two songs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Volume,
    Bass,
    Effect,
    Length,
}

impl Part {
    const ALL: [Part; 4] = [Part::Volume, Part::Bass, Part::Effect, Part::Length];

    fn label(self) -> &'static str {
        match self {
            Part::Volume => "Volume",
            Part::Bass => "EQ",
            Part::Effect => "Effects",
            Part::Length => "Length",
        }
    }

    fn ink(self) -> Rgba {
        let (light, dark) = match self {
            Part::Volume => (0x1F7FB8, 0x5FB9EA),
            Part::Bass => (0xA87400, 0xF2C230),
            Part::Effect => (0xA63FC4, 0xDB94F0),
            Part::Length => return color(TEXT_SECONDARY),
        };
        gpui::rgb(if crate::theme::is_dark_mode() { dark } else { light })
    }
}

/// Keys that go well together have neighbouring colours.
fn key_badge(a: &Analysis) -> gpui::Div {
    div()
        .px(px(7.0))
        .py(px(1.0))
        .rounded(px(6.0))
        .bg(gpui::hsla((a.key as f32 - 1.0) / 12.0, 0.72, if a.major { 0.80 } else { 0.72 }, 1.0))
        .text_color(gpui::rgb(0x17171B))
        .text_size(px(12.0))
        .font_weight(gpui::FontWeight::BOLD)
        .child(a.camelot())
}

/// First and last line really sung, with their time in the audio.
fn sung_lines(lyrics: &ApiLyrics) -> (Option<Line>, Option<Line>) {
    let timed = lyrics.synced_lines.iter().filter(|l| l.start_ms > 0).count();
    if lyrics.sync_type == "none" || timed < 2 || timed * 2 < lyrics.synced_lines.len() {
        return (None, None);
    }
    let sung = || {
        lyrics.synced_lines.iter().filter(|l| {
            !l.is_instrumental && !l.text.trim().is_empty() && !HomeView::is_lyrics_credit_line(&l.text)
        })
    };
    let secs = |ms: u64| ((ms as i64 - lyrics.offset_ms).max(0)) as f64 / 1000.0;
    let first = sung().min_by_key(|l| l.start_ms).map(|l| Line { at: secs(l.start_ms), text: l.text.trim().into() });
    let last = sung().max_by_key(|l| l.start_ms).map(|l| {
        let end = l.end_ms.filter(|e| *e > l.start_ms).unwrap_or(l.start_ms + 4_000).min(l.start_ms + 12_000);
        Line { at: secs(end), text: l.text.trim().into() }
    });
    (first, last)
}

fn hear(token: &str, track: &ApiTrack, bytes: &[u8]) -> Result<Arc<Song>, String> {
    mix_store::hear(&track.id, bytes, || {
        if track.id.starts_with("yt:") {
            return Some((None, None));
        }
        api::fetch_lyrics(token, &track.id).ok().map(|l| sung_lines(&l))
    })
}

type Prepared = (NextMix, String, Vec<String>);

/// Everything heavy about a transition. Runs off the UI thread.
fn prepare(
    token: &str,
    (a, vid_a): (&ApiTrack, Option<String>),
    (b, vid_b): (&ApiTrack, Option<String>),
    quality: &str,
    choice: Choice,
) -> Result<Option<Prepared>, String> {
    let (la, lb) = (
        audio_cache::load(token, a, vid_a, quality)?,
        audio_cache::load(token, b, vid_b, quality)?,
    );
    if la.partial || lb.partial {
        return Ok(None);
    }
    let (ha, hb) = std::thread::scope(|s| {
        let ha = s.spawn(|| hear(token, a, &la.bytes));
        let hb = hear(token, b, &lb.bytes);
        (ha.join().unwrap_or_else(|_| Err("Could not read this song.".into())), hb)
    });
    let (ha, hb) = (ha?, hb?);
    let Some(mut plan) = transitions::plan(&ha.analysis, &hb.analysis, mix_store::voices(&ha, &hb), choice) else {
        return Ok(None);
    };
    let pa = audio::decode_part(la.bytes, plan.out, plan.len as usize)?;
    let pb = audio::decode_part(lb.bytes.clone(), 0, plan.b_frames(0))?;
    transitions::tighten(&pa, &pb, &mut plan);
    let passage = transitions::render(&pa, &pb, &plan, 0);
    let mut deck = Deck::open(lb.bytes.clone())?;
    deck.seek(passage.resume)?;
    Ok(Some((NextMix { out: plan.out, passage, deck, bytes: lb.bytes }, lb.video_id, lb.artists)))
}

/// Listens to a song, downloading it when needed. Nothing happens when it cannot be read.
pub(super) fn hear_track(token: &str, track: &ApiTrack) {
    if let Ok(loaded) = audio_cache::load(token, track, None, "high") {
        if !loaded.partial {
            let _ = hear(token, track, &loaded.bytes);
        }
    }
}

impl Mixing {
    /// What comes next may have changed.
    pub(super) fn recheck(&mut self) {
        self.checked = None;
    }

    pub(super) fn stop_hearing(&mut self) {
        self.hearing = None;
    }
}

impl HomeView {
    /// Source of a list shown on screen, from the id of its rows.
    pub(super) fn mix_source_of(&self, list: &str) -> Option<String> {
        match list {
            "liked" => Some("liked".into()),
            "pl-item" => self.active_playlist.as_ref().map(|p| p.id.clone()),
            _ => None,
        }
    }

    /// Songs behind the rows of a whole-page list.
    pub(super) fn list_of(&self, list: &str) -> Option<Vec<ApiTrack>> {
        match list {
            "liked" => Some(self.liked_tracks.clone()),
            "mix" => match self.visible_page() {
                Page::Mix(n) => self.daily.mixes.iter().find(|m| m.number == *n).map(|m| m.tracks.clone()),
                _ => None,
            },
            "cached" => Some(self.cached_tracks.clone()),
            "pl-item" => Some(self.active_playlist_items.iter().map(|i| i.track.clone()).collect()),
            _ => None,
        }
    }

    /// Plays a list and remembers where it comes from, so that it can be mixed.
    pub(super) fn play_from(&mut self, source: Option<String>, track: ApiTrack, queue: Vec<ApiTrack>, cx: &mut Context<Self>) {
        self.play_track(track, Some(queue), cx);
        self.mixing.source = source;
    }

    /// Another song was asked for: whatever was prepared is for nothing.
    pub(super) fn mixing_reset(&mut self) {
        self.mixing.wanted = None;
        self.mixing.ready = None;
        self.mixing.missed = false;
        self.mixing.entered = self.audio.entered();
    }

    fn wanted_mix(&mut self) -> Option<(ApiTrack, ApiTrack, Choice)> {
        if self.repeat || self.sleep_end_of_track || self.audio_loading || self.remote_target_id.is_some() || !self.audio.has_track() {
            return None;
        }
        let source = self.mixing.source.clone().filter(|s| self.mixing.settings.source(s).on)?;
        let cur = self.current_track.clone()?;
        let next = self.next_track().filter(|n| n.id != cur.id)?;
        let choice = self.mixing.settings.choice(&source, &cur.id, &next.id);
        (choice.style != Style::Off).then_some((cur, next, choice))
    }

    /// Called at each tick: keeps the passage to the next song ready, and follows it when it comes.
    pub(super) fn step_mix(&mut self, cx: &mut Context<Self>) {
        let entered = self.audio.entered();
        if entered != self.mixing.entered {
            self.mixing.entered = entered;
            if let Some(ready) = self.mixing.ready.take() {
                self.follow_mix(ready, cx);
            }
            return;
        }
        if self.audio.take_lost() {
            self.mixing.missed = true;
            self.mixing.ready = None;
        }
        if self.mixing.checked.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
            return;
        }
        self.mixing.checked = Some(Instant::now());

        let wanted = self.wanted_mix();
        let key = wanted.as_ref().map(|(a, b, c)| (a.id.clone(), b.id.clone(), *c));
        if key == self.mixing.wanted {
            // The passage was lost to a change of audio device or came too late: worth another try
            // only if there is time left.
            let left = self.current_track.as_ref().map_or(0, |t| t.duration_ms).saturating_sub(self.position_ms);
            if !(self.mixing.missed && left > 60_000) {
                return;
            }
        }
        if self.mixing.wanted.is_some() {
            self.audio.cancel_next();
        }
        self.mixing.missed = false;
        self.mixing.ready = None;
        self.mixing.wanted = key.clone();
        let Some((a, b, choice)) = wanted else { return };
        let (vid_a, vid_b) = (self.known_video(&a.id), self.known_video(&b.id));
        let (token, quality, next) = (self.token.clone(), self.settings_audio_quality.clone(), b.clone());
        let req_id = self.play_request_id;
        let task = cx.background_executor().spawn(async move {
            prepare(&token, (&a, vid_a), (&b, vid_b), &quality, choice)
        });
        cx.spawn(async move |this, cx| {
            let made = task.await;
            let _ = this.update(cx, |view, cx| {
                if view.mixing.wanted != key || view.play_request_id != req_id {
                    return;
                }
                // Without a passage the next song simply follows, as in any playlist.
                if let Ok(Some((mix, video_id, artists))) = made {
                    view.mixing.ready = Some(ReadyMix { next, video_id, artists });
                    view.audio.set_next(mix);
                }
                view.sync_cached(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The next song is the one being heard now: the app turns to it without touching the sound.
    fn follow_mix(&mut self, ready: ReadyMix, cx: &mut Context<Self>) {
        self.mixing.wanted = None;
        let track = self.turn_to(ready.next, cx);
        self.audio_loading = false;
        if !ready.video_id.is_empty() {
            self.video_id_cache.insert(track.id.clone(), ready.video_id);
        }
        if ready.artists.len() > 1 {
            self.resolved_artists_cache.insert(track.id.clone(), ready.artists);
        }
        self.position_ms = self.audio.position_ms();
        self.display_pos_ms = self.position_ms as f64;
        audio_cache::mark_playing(&track.id);
        self.track_started(track, cx);
        self.extend_queue(cx);
        cx.notify();
    }

    pub(super) fn save_mixing(&mut self, cx: &mut Context<Self>) {
        // Looked at again on the next tick.
        self.mixing.checked = None;
        let (id, settings) = (self.user.id.clone(), self.mixing.settings.clone());
        cx.background_executor().spawn(async move { crate::mixes::save_mixing(&id, &settings) }).detach();
        cx.notify();
    }

    fn toggle_mix(&mut self, source: &str, cx: &mut Context<Self>) {
        let mut s = self.mixing.settings.source(source);
        s.on = !s.on;
        self.mixing.settings.set_source(source, s);
        // The list may be playing already, started before mixing was turned on.
        if s.on && self.mixing.source.is_none() {
            let ids: HashSet<String> = self.mix_list(source).into_iter().map(|t| t.id).collect();
            if !self.queue.is_empty() && self.queue.iter().take(50).all(|t| ids.contains(&t.id)) {
                self.mixing.source = Some(source.to_string());
            }
        }
        self.save_mixing(cx);
        if s.on {
            self.hear_source(source.to_string(), cx);
        }
    }

    fn mix_list(&self, source: &str) -> Vec<ApiTrack> {
        if source == "liked" {
            self.liked_tracks.clone()
        } else if self.active_playlist.as_ref().is_some_and(|p| p.id == source) {
            self.active_playlist_items.iter().map(|i| i.track.clone()).collect()
        } else {
            Vec::new()
        }
    }

    /// Finds tempo and key of the songs of a mixed list that are on this computer, one at a time.
    pub(super) fn hear_source(&mut self, source: String, cx: &mut Context<Self>) {
        if !self.mixing.settings.source(&source).on || self.mixing.hearing.as_ref() == Some(&source) {
            return;
        }
        let list = self.mix_list(&source);
        if list.is_empty() {
            return;
        }
        self.mixing.hearing = Some(source.clone());
        let token = self.token.clone();
        cx.spawn(async move |this, cx| {
            for track in list {
                let going = this.read_with(cx, |v, _| v.mixing.hearing.as_ref() == Some(&source));
                if !going.unwrap_or(false) {
                    return;
                }
                let token = token.clone();
                let new = cx
                    .background_executor()
                    .spawn(async move {
                        if mix_store::known(&track.id).is_some_and(|s| s.analysis.ears == transitions::EARS) {
                            return false;
                        }
                        audio_cache::contains(&track.id)
                            && audio_cache::load(&token, &track, None, "high")
                                .is_ok_and(|l| hear(&token, &track, &l.bytes).is_ok())
                    })
                    .await;
                if new {
                    let _ = this.update(cx, |_, cx| cx.notify());
                    cx.background_executor().timer(Duration::from_millis(300)).await;
                }
            }
            let _ = this.update(cx, |v, _| {
                if v.mixing.hearing.as_ref() == Some(&source) {
                    v.mixing.hearing = None;
                }
            });
        })
        .detach();
    }

    // ─── On the page of a list ──────────────────────────────────────────────────

    pub(super) fn render_mix_toggle(&self, source: String) -> impl Fn(&mut Context<Self>) -> gpui::Stateful<gpui::Div> + use<> {
        let on = self.mixing.settings.source(&source).on;
        move |cx| {
            let source = source.clone();
            let ink = if on { color(ON_ACCENT) } else { color(TEXT_PRIMARY) };
            div()
                .id("mix-toggle")
                .h(px(40.0))
                .px(px(14.0))
                .flex_shrink_0()
                .rounded(px(10.0))
                .bg(if on { color(BRAND_PRIMARY) } else { color(BG_SUBTLE) })
                .hover(|s| s.bg(if on { color(BRAND_HOVER) } else { color(BG_HOVER) }))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _ev, _win, cx| this.toggle_mix(&source, cx)))
                .child(svg().path("icons/mix.svg").size(px(17.0)).text_color(ink))
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(13.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(ink)
                        .child(if on { "Mixed" } else { "Mix" }),
                )
        }
    }

    /// Style used for the whole list, under the actions.
    pub(super) fn render_mix_strip(&self, source: &str, cx: &mut Context<Self>) -> gpui::Div {
        let now = self.mixing.settings.source(source).choice;
        div()
            .pl(px(18.0))
            .pr(px(10.0))
            .py(px(10.0))
            .rounded(px(14.0))
            .bg(color(BRAND_TINT))
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(260.0))
                    .text_size(px(13.0))
                    .line_height(px(19.0))
                    .text_color(color(TEXT_SECONDARY))
                    .child(if now.style == Style::Auto {
                        "Songs flow into each other on the beat, away from the lyrics."
                    } else {
                        now.style.note()
                    }),
            )
            .child(div().flex().flex_row().flex_wrap().gap(px(2.0)).children(
                Style::ALL.into_iter().filter(|s| *s != Style::Off).map(|style| {
                    let source = source.to_string();
                    self.render_chip(format!("mix-style-{style:?}"), style.label(), now.style == style)
                        .h(px(32.0))
                        .px(px(12.0))
                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                            let mut s = this.mixing.settings.source(&source);
                            s.choice = Choice { style, bars: s.choice.bars, ..Choice::default() };
                            this.mixing.settings.set_source(&source, s);
                            this.save_mixing(cx);
                        }))
                }),
            ))
    }

    /// Tempo and key, in the row of a song.
    pub(super) fn render_song_key(&self, id: &str) -> gpui::Div {
        let cell = div().w(px(92.0)).flex_shrink_0().flex().flex_row().items_center().gap(px(8.0)).text_size(px(12.5));
        let Some(song) = mix_store::known(id) else { return cell };
        cell.child(key_badge(&song.analysis))
        .child(div().text_color(color(TEXT_MUTED)).child(format!("{:.0} BPM", song.analysis.bpm)))
    }

    /// Between two rows: how the first song goes into the second.
    pub(super) fn render_mix_link(&self, source: &str, i: usize, a: &ApiTrack, b: &ApiTrack, cx: &mut Context<Self>) -> gpui::AnyElement {
        let settings = &self.mixing.settings;
        let choice = settings.choice(source, &a.id, &b.id);
        let own = settings.own_choice(source, &a.id, &b.id).is_some();
        let plan = mix_store::known(&a.id)
            .zip(mix_store::known(&b.id))
            .and_then(|(x, y)| transitions::plan(&x.analysis, &y.analysis, mix_store::voices(&x, &y), choice));
        let label = match &plan {
            Some(p) => format!("{}, {}", if choice.by_hand() { "Custom" } else { p.style.label() }, bars(p.bars)),
            None if choice.style == Style::Off => "No transition".into(),
            None => choice.style.label().to_string(),
        };
        let live = self.current_track.as_ref().is_some_and(|t| t.id == a.id)
            && self.mixing.ready.as_ref().is_some_and(|r| r.next.id == b.id);
        let ink = if own || live { color(ACCENT_INK) } else { color(TEXT_MUTED) };
        let (source, a, b) = (source.to_string(), a.clone(), b.clone());
        div()
            .h(px(24.0))
            .pl(px(54.0))
            .flex()
            .items_center()
            .child(
                div()
                    .id(ElementId::Name(format!("mix-link-{i}").into()))
                    .h(px(24.0))
                    .px(px(8.0))
                    .rounded(px(7.0))
                    .hover(|s| s.bg(color(BG_HOVER)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        this.open_mix_editor(source.clone(), a.clone(), b.clone(), cx);
                    }))
                    .child(svg().path("icons/mix.svg").size(px(13.0)).text_color(ink))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(12.0))
                            .font_weight(if own || live { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::MEDIUM })
                            .text_color(ink)
                            .child(label),
                    ),
            )
            .into_any_element()
    }

    // ─── Transition editor ──────────────────────────────────────────────────────

    fn open_mix_editor(&mut self, source: String, a: ApiTrack, b: ApiTrack, cx: &mut Context<Self>) {
        let rev = self.mixing.editor.as_ref().map_or(1, |e| e.rev + 1);
        for url in [&a.cover_url, &b.cover_url].into_iter().flatten() {
            self.ensure_image_loaded(url, false, cx);
        }
        self.mixing.editor = Some(Editor { source, a: a.clone(), b: b.clone(), error: None, rev, part: Part::Volume });
        cx.notify();
        let (token, quality) = (self.token.clone(), self.settings_audio_quality.clone());
        let vids = (self.known_video(&a.id), self.known_video(&b.id));
        let task = cx.background_executor().spawn(async move {
            for (track, vid) in [(a, vids.0), (b, vids.1)] {
                if mix_store::known(&track.id).is_some_and(|s| s.complete()) {
                    continue;
                }
                let loaded = audio_cache::load(&token, &track, vid, &quality)?;
                if loaded.partial {
                    return Err(format!("Only a part of “{}” is available.", track.title));
                }
                hear(&token, &track, &loaded.bytes)?;
            }
            Ok::<_, String>(())
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                if let (Err(e), Some(ed)) = (res, &mut view.mixing.editor) {
                    ed.error = Some(e);
                }
                view.sync_cached(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn set_pair_choice(&mut self, choice: Option<Choice>, cx: &mut Context<Self>) {
        let Some(ed) = &self.mixing.editor else { return };
        self.mixing.settings.set_choice(&ed.source, &ed.a.id, &ed.b.id, choice);
        self.save_mixing(cx);
    }

    /// Plays the list a few seconds before the transition.
    fn hear_transition(&mut self, out_s: f64, cx: &mut Context<Self>) {
        let Some(ed) = self.mixing.editor.clone() else { return };
        self.shuffle = false;
        self.pending_seek_after_load_ms = Some(((out_s - 7.0).max(0.0) * 1000.0) as u64);
        let queue = self.mix_list(&ed.source);
        self.play_from(Some(ed.source), ed.a, queue, cx);
    }

    pub(super) fn render_mix_editor(&self, ed: Editor, cx: &mut Context<Self>) -> gpui::AnyElement {
        let choice = self.mixing.settings.choice(&ed.source, &ed.a.id, &ed.b.id);
        let own = self.mixing.settings.own_choice(&ed.source, &ed.a.id, &ed.b.id).is_some();
        let songs = mix_store::known(&ed.a.id).zip(mix_store::known(&ed.b.id));
        let plan = songs
            .as_ref()
            .and_then(|(a, b)| transitions::plan(&a.analysis, &b.analysis, mix_store::voices(a, b), choice));
        let w = (self.viewport_w - 64.0).min(760.0);
        let inner = w - 56.0;
        let out_s = plan.as_ref().map(|p| p.out as f64 / RATE as f64);

        let head = |t: &ApiTrack, song: Option<&Arc<Song>>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(self.render_cover(t.cover_url.as_deref(), 52.0, 10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(one_line(t.title.clone(), 15.0, color(TEXT_PRIMARY)).font_weight(gpui::FontWeight::SEMIBOLD))
                        .child(one_line(
                            match song {
                                Some(s) => format!("{}, {:.0} BPM", t.artist_line(), s.analysis.bpm),
                                None => t.artist_line(),
                            },
                            12.5,
                            color(TEXT_SECONDARY),
                        )),
                )
                .children(song.map(|s| key_badge(&s.analysis).flex_shrink_0()))
        };

        let stage = match (&songs, &plan) {
            (Some((a, b)), Some(p)) => render_stage(a, b, p, inner, ed.part).into_any_element(),
            (Some(_), None) => notice(if choice.style == Style::Off {
                "These two songs just follow each other.".into()
            } else {
                "One of these songs is too short to be mixed.".into()
            }),
            (None, _) => notice(ed.error.clone().unwrap_or_else(|| "Listening to both songs…".into())),
        };

        let note = match &plan {
            _ if choice.by_hand() => "Your own transition.".to_string(),
            Some(p) if choice.style == Style::Auto => format!("Loom picked {}. {}", p.style.label(), p.style.note()),
            _ => choice.style.note().to_string(),
        };

        div()
            .id("mix-editor-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(color_alpha(0x0E0E1380))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _ev, _win, cx| this.close_mix_editor(cx)))
            .child(
                div()
                    .id("mix-editor")
                    .w(px(w))
                    .p(px(28.0))
                    .rounded(px(18.0))
                    .bg(color(BG_WHITE))
                    .shadow(vec![make_shadow(0x111114, 0.28, 24.0, 64.0)])
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(26.0))
                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Transition"),
                            )
                            .child(
                                div()
                                    .id("mix-editor-close")
                                    .size(px(36.0))
                                    .rounded(px(10.0))
                                    .hover(|s| s.bg(color(BG_SUBTLE)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| this.close_mix_editor(cx)))
                                    .child(svg().path("icons/x.svg").size(px(15.0)).text_color(color(TEXT_SECONDARY))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(18.0))
                            .child(head(&ed.a, songs.as_ref().map(|s| &s.0)))
                            .child(svg().path("icons/mix.svg").size(px(20.0)).flex_shrink_0().text_color(color(ACCENT_INK)))
                            .child(head(&ed.b, songs.as_ref().map(|s| &s.1))),
                    )
                    .child(stage)
                    .child(div().flex().flex_row().gap(px(4.0)).children(Style::ALL.into_iter().map(|style| {
                        let on = choice.style == style && !choice.by_hand();
                        self.render_chip(format!("mix-ed-{style:?}"), style.label(), on).on_click(cx.listener(
                            move |this, _ev, _win, cx| {
                                this.set_pair_choice(Some(Choice { style, bars: choice.bars, ..Choice::default() }), cx);
                            },
                        ))
                    })))
                    .children(plan.as_ref().map(|p| self.render_mix_parts(ed.part, choice, p, cx)))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .when_some(out_s, |d, out| {
                                d.child(
                                    self.render_primary_btn("mix-hear", "Hear it", Some("icons/play.svg")).on_click(
                                        cx.listener(move |this, _ev, _win, cx| this.hear_transition(out, cx)),
                                    ),
                                )
                            })
                            .when(own, |d| {
                                d.child(self.render_secondary_btn("mix-reset", "Same as the playlist", None).on_click(
                                    cx.listener(|this, _ev, _win, cx| this.set_pair_choice(None, cx)),
                                ))
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .pl(px(8.0))
                                    .text_size(px(13.0))
                                    .line_height(px(18.0))
                                    .text_color(color(TEXT_SECONDARY))
                                    .child(note),
                            ),
                    ),
            )
            .with_animation(
                ElementId::Name(format!("mix-editor-in-{}", ed.rev).into()),
                Animation::new(Duration::from_millis(180)),
                |el, d| el.opacity(1.0 - (1.0 - d).powi(3)),
            )
            .into_any_element()
    }

    /// Volume, EQ, effects and length side by side, then the options of the chosen one.
    fn render_mix_parts(&self, part: Part, choice: Choice, p: &Plan, cx: &mut Context<Self>) -> gpui::Div {
        let now = |part: Part| match part {
            Part::Volume => p.mix.volume.label().to_string(),
            Part::Bass => p.mix.bass.label().to_string(),
            Part::Effect => p.mix.effect.label().to_string(),
            Part::Length if choice.bars == 0 => format!("Auto, {}", bars(p.bars)),
            Part::Length => bars(p.bars),
        };
        // Once one part is picked by hand, the others stay as they are heard now.
        let style = p.style;
        let keep = Choice { volume: Some(p.mix.volume), bass: Some(p.mix.bass), effect: Some(p.mix.effect), style, ..choice };
        let options: Vec<(String, bool, Choice)> = match part {
            Part::Volume => Volume::ALL
                .into_iter()
                .map(|v| (v.label().into(), p.mix.volume == v, Choice { volume: Some(v), ..keep }))
                .collect(),
            Part::Bass => Bass::ALL
                .into_iter()
                .map(|v| (v.label().into(), p.mix.bass == v, Choice { bass: Some(v), ..keep }))
                .collect(),
            Part::Effect => Effect::ALL
                .into_iter()
                .map(|v| (v.label().into(), p.mix.effect == v, Choice { effect: Some(v), ..keep }))
                .collect(),
            Part::Length => [0, 2, 4, 8, 16]
                .into_iter()
                .map(|n| (if n == 0 { "Auto".into() } else { bars(n) }, choice.bars == n, Choice { bars: n, ..choice }))
                .collect(),
        };
        div()
            .rounded(px(14.0))
            .bg(color(BG_ALABASTER))
            .p(px(6.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(div().flex().flex_row().gap(px(4.0)).children(Part::ALL.into_iter().map(|one| {
                div()
                    .id(ElementId::Name(format!("mix-part-{one:?}").into()))
                    .flex_1()
                    .px(px(12.0))
                    .py(px(7.0))
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .when(one == part, |d| d.bg(color(BG_SUBTLE)))
                    .hover(|s| s.bg(color(BG_SUBTLE)))
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        if let Some(ed) = &mut this.mixing.editor {
                            ed.part = one;
                        }
                        cx.notify();
                    }))
                    .child(
                        div().text_size(px(12.0)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(one.ink()).child(one.label()),
                    )
                    .child(one_line(now(one), 14.0, color(TEXT_PRIMARY)).font_weight(gpui::FontWeight::SEMIBOLD))
            })))
            .child(div().flex().flex_row().gap(px(4.0)).children(options.into_iter().map(|(label, on, next)| {
                self.render_chip(format!("mix-opt-{part:?}-{label}"), &label, on)
                    .on_click(cx.listener(move |this, _ev, _win, cx| this.set_pair_choice(Some(next), cx)))
            })))
    }

    pub(super) fn close_mix_editor(&mut self, cx: &mut Context<Self>) {
        self.mixing.editor = None;
        cx.notify();
    }
}

fn bars(n: u32) -> String {
    format!("{n} bars")
}

fn one_line(text: String, size: f32, ink: gpui::Rgba) -> gpui::Div {
    div().w_full().whitespace_nowrap().overflow_hidden().text_ellipsis().text_size(px(size)).text_color(ink).child(text)
}

fn notice(text: String) -> gpui::AnyElement {
    div()
        .h(px(STAGE_H))
        .w_full()
        .rounded(px(14.0))
        .bg(color(BG_ALABASTER))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.5))
        .text_color(color(TEXT_SECONDARY))
        .child(text)
        .into_any_element()
}

const STAGE_H: f32 = 232.0;
const LANE_H: f32 = 78.0;

/// Both songs on the same timeline: the first on top, the second below, the passage lit up with
/// its bar lines, what happens to each song drawn over it, and the lines sung on each side.
fn render_stage(a: &Arc<Song>, b: &Arc<Song>, p: &Plan, w: f32, part: Part) -> gpui::Div {
    let len = p.len as f64 / RATE as f64;
    let out = p.out as f64 / RATE as f64;
    let around = (len * 0.4).clamp(4.0, 10.0);
    let (from, span) = (-around, len + around * 2.0);
    let x = move |t: f64| ((t - from) / span) as f32 * w;
    // Time in the second song for a time in the passage.
    let (b_in, ratio) = (p.b_in, p.ratio);
    let in_b = move |t: f64| if t < len { b_in + t * ratio } else { b_in + len * ratio + t - len };
    let (mix, beats) = (p.mix, p.beats());
    let end_a = a.analysis.frames as f64 / RATE as f64;
    let (dot_a, dot_b) = (color(BRAND_PRIMARY), color(TEXT_PRIMARY));

    let lane = move |song: &Song, which: usize, time: Box<dyn Fn(f64) -> f64>| {
        let wave = song.analysis.detail.clone();
        let (ink, lines) = (color(TEXT_PRIMARY), [Part::Volume, Part::Bass, Part::Effect].map(|one| (one, one.ink())));
        gpui::canvas(
            |_, _, _| (),
            move |area, _, window, _| {
                let (left, top) = (f32::from(area.left()), f32::from(area.top()));
                let (wide, tall) = (f32::from(area.size.width), f32::from(area.size.height));
                let n = (wide / 1.5) as usize;
                let when = |i: f64| from + i * span / n as f64;
                let place = |t: f64| (time(t).max(0.0) * transitions::DETAIL_RATE) as usize;
                let levels: Vec<f32> = (0..n)
                    .map(|i| {
                        if time(when(i as f64)) < 0.0 {
                            return 0.0;
                        }
                        let (p, q) = (place(when(i as f64)), place(when(i as f64 + 1.0)));
                        (p..=q.max(p)).filter_map(|k| wave.get(k)).max().map_or(0.0, |v| *v as f32 / 255.0)
                    })
                    .collect();
                // A quiet ending still deserves to be seen.
                let most = levels.iter().copied().fold(0.25, f32::max);
                // One solid shape, brighter inside the passage.
                let mut stretch = |range: std::ops::Range<usize>, strength: f32| {
                    if range.len() < 2 {
                        return;
                    }
                    let spot = |i: usize, side: f32| {
                        let h = (levels[i] / most * (tall / 2.0 - 3.0)).max(0.75);
                        point(px(left + i as f32 * wide / n as f32), px(top + tall / 2.0 + side * h))
                    };
                    let mut path = PathBuilder::fill();
                    path.move_to(spot(range.start, -1.0));
                    range.clone().skip(1).for_each(|i| path.line_to(spot(i, -1.0)));
                    range.clone().rev().for_each(|i| path.line_to(spot(i, 1.0)));
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, gpui::Hsla::from(ink).opacity(strength));
                    }
                };
                let at = |t: f64| (((t - from) / span * n as f64) as usize).min(n - 1);
                let (i, j) = (at(0.0), at(len));
                stretch(0..i + 1, 0.16);
                stretch(i..j + 1, 0.36);
                stretch(j..n, 0.16);

                // Volume, bass and effect, from nothing at the bottom to everything at the top.
                let (x0, x1) = (x(0.0), x(len));
                for (k, (one, ink)) in lines.into_iter().enumerate() {
                    let bold = one == part;
                    // Lines that say the same thing stay apart.
                    let (high, low) = (3.0 + k as f32 * 3.0, tall - 3.0 - k as f32 * 3.0);
                    let mut path = PathBuilder::stroke(px(if bold { 2.5 } else { 1.5 }));
                    let steps = (x1 - x0).max(1.0) as usize;
                    for i in 0..=steps {
                        let t = i as f64 / steps as f64;
                        let s = mix.shape(t, beats);
                        let v = match one {
                            Part::Volume => s.volume,
                            Part::Bass => s.bass,
                            _ => s.effect,
                        }[which];
                        let to = point(px(left + x0 + i as f32), px(top + low + (high - low) * v));
                        if i == 0 { path.move_to(to) } else { path.line_to(to) }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, gpui::Hsla::from(ink).opacity(if bold { 1.0 } else { 0.75 }));
                    }
                }
            },
        )
        .w_full()
        .h(px(LANE_H))
    };

    // A line of the lyrics, tied to the moment it ends or starts.
    let lyric = |song: &Song, line: Option<&Line>, at: f64, right: bool| {
        let shown = line.filter(|_| (from..from + span).contains(&at));
        let text = match (line, shown) {
            (Some(l), Some(_)) => format!("“{}”", l.text),
            (Some(_), None) => "No singing near the transition".to_string(),
            (None, _) if song.sung.is_none() => "The lyrics could not be loaded".to_string(),
            (None, _) => "No timed lyrics for this song".to_string(),
        };
        let spot = shown.map_or(if right { 0.0 } else { w }, |_| x(at));
        // On the side of the moment where the song is sung, as long as there is room for it there.
        let before = if shown.is_none() { !right } else if right { w - spot < 180.0 } else { spot > 180.0 };
        let wide = match (shown, before) {
            (None, _) => w - 24.0,
            (_, true) => spot - 24.0,
            _ => w - spot - 24.0,
        }
        .clamp(0.0, 320.0);
        div()
            .relative()
            .h(px(20.0))
            .w_full()
            .child(
                one_line(text, 12.5, if shown.is_some() { color(TEXT_PRIMARY) } else { color(TEXT_MUTED) })
                    .absolute()
                    .top_0()
                    .w(px(wide))
                    .when(before, |d| d.left(px(spot - 12.0 - wide)).text_right())
                    .when(!before, |d| d.left(px(spot + 12.0))),
            )
            .when(shown.is_some(), |d| {
                d.child(div().absolute().left(px(spot - 3.5)).top(px(6.5)).size(px(7.0)).rounded_full().bg(if right { dot_b } else { dot_a }))
            })
    };
    let last = a.last_line();
    let first = b.first_line();
    let first_at = first.map_or(0.0, |l| (l.at - b_in) / ratio);
    let bar = p.beat * 4.0 / RATE as f64;
    let rules = (1..).map(|k| k as f64 * bar).take_while(|t| *t < len - bar * 0.3).collect::<Vec<_>>();

    div()
        .relative()
        .h(px(STAGE_H))
        .w_full()
        .rounded(px(14.0))
        .overflow_hidden()
        .bg(color(BG_ALABASTER))
        .child(div().absolute().top_0().bottom_0().left(px(x(0.0))).w(px(x(len) - x(0.0))).bg(color(BRAND_TINT)))
        .children(rules.into_iter().map(|t| {
            div().absolute().top_0().bottom_0().left(px(x(t))).w(px(1.0)).bg(gpui::Hsla::from(color(TEXT_PRIMARY)).opacity(0.09))
        }))
        .child(
            div()
                .absolute()
                .inset_0()
                .py(px(10.0))
                .flex()
                .flex_col()
                .justify_between()
                .child(lyric(a, last, last.map_or(0.0, |l| l.at - out), false))
                .child(lane(a, 0, Box::new(move |t| if out + t < end_a { out + t } else { -1.0 })))
                .child(lane(b, 1, Box::new(in_b)))
                .child(lyric(b, first, first_at, true)),
        )
}
