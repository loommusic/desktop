//! Quick picks, daily mixes and endless queue: state upkeep and the page of a mix.

use super::*;
use crate::art::{Tint, woven};
use crate::mixes::{self, DailyMix, Month, Sources, Taste};

/// Listening this long counts as a play, leaving earlier as a skip.
const PLAY_SECS: f32 = 30.0;
const PICKS: usize = 12;
const RETRY: Duration = Duration::from_secs(300);

pub(super) fn mix_art(number: usize) -> &'static str {
    ["mix1", "mix2", "mix3", "mix4", "mix5"][(number.max(1) - 1) % 5]
}

pub(super) fn mix_title(mix: &DailyMix) -> String {
    if mix.title == "Discovery" { mix.title.clone() } else { format!("{} mix", mix.title) }
}

impl HomeView {
    pub(super) fn refresh_picks(&mut self, cx: &mut Context<Self>) {
        let taste = Taste::new(&Sources {
            history: &self.play_history,
            liked: &self.liked_tracks,
            playlists: &self.playlist_tracks,
            month: &self.daily.month,
            log: &self.taste_log,
        });
        self.picks = taste.quick_picks(&self.daily.fresh, &self.recommendations, self.picks_seed, PICKS);
        self.picks_rev = self.picks_rev.wrapping_add(1);
        let mut covers: Vec<ApiTrack> = self.picks.iter().map(|p| p.track.clone()).collect();
        covers.extend(self.daily.fresh.iter().take(30).map(|f| f.track.clone()));
        self.preload_track_covers(&covers, cx);
        cx.notify();
    }

    pub(super) fn new_picks(&mut self, cx: &mut Context<Self>) {
        self.picks_seed = self.picks_seed.wrapping_add(1);
        self.refresh_picks(cx);
    }

    /// Builds today's mixes once a day. Yesterday's stay on screen until the new ones are ready.
    pub(super) fn refresh_daily(&mut self, cx: &mut Context<Self>) {
        let day = mixes::today();
        let fresh = self.daily.day == day && !self.daily.mixes.is_empty();
        let tried = self.mixes_tried.is_some_and(|t| t.elapsed() < RETRY);
        let empty = self.play_history.is_empty() && self.liked_tracks.is_empty() && self.playlist_tracks.is_empty();
        if fresh || tried || empty || self.mixes_loading {
            return;
        }
        self.mixes_loading = true;
        self.mixes_tried = Some(Instant::now());
        cx.notify();

        let user_id = self.user.id.clone();
        let token = self.token.clone();
        let log = self.taste_log.clone();
        let (history, liked, playlists) =
            (self.play_history.clone(), self.liked_tracks.clone(), self.playlist_tracks.clone());
        let task = cx.background_executor().spawn(async move {
            let month = api::fetch_wrapped(&token, "30d").map(Month::from).unwrap_or_default();
            let taste = Taste::new(&Sources {
                history: &history,
                liked: &liked,
                playlists: &playlists,
                month: &month,
                log: &log,
            });
            let daily = taste.build(mixes::fetch_radios(taste.seeds(day)), day, month);
            (daily, taste.build_offline(day))
        });
        cx.spawn(async move |this, cx| {
            let (daily, offline) = task.await;
            let _ = this.update(cx, |view, cx| {
                view.mixes_loading = false;
                if view.user.id != user_id {
                    return;
                }
                if !daily.mixes.is_empty() {
                    mixes::save_daily(&user_id, &daily);
                    view.daily = daily;
                    view.mixes_rev = view.mixes_rev.wrapping_add(1);
                    view.refresh_picks(cx);
                } else if view.daily.mixes.is_empty() {
                    // No radio reachable: not saved, so the next visit to Home tries again.
                    view.daily.mixes = offline;
                    view.mixes_rev = view.mixes_rev.wrapping_add(1);
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ─── What the listener really plays ─────────────────────────────────────────

    fn note_listen(&mut self, skipped: bool, cx: &mut Context<Self>) {
        let Some(track) = &self.current_track else { return };
        self.taste_log.note(track, skipped, mixes::now_secs());
        let (user_id, log) = (self.user.id.clone(), self.taste_log.clone());
        cx.background_executor().spawn(async move { mixes::save_log(&user_id, &log) }).detach();
    }

    /// Called on every tick with the time since the previous one.
    pub(super) fn count_listening(&mut self, secs: f32, cx: &mut Context<Self>) {
        if !self.is_playing || self.audio_loading || self.remote_target_id.is_some() {
            return;
        }
        self.listened_s += secs;
        let half = self.current_track.as_ref().map_or(0.0, |t| t.duration_ms as f32 / 2000.0);
        let enough = if half > 1.0 { half.min(PLAY_SECS) } else { PLAY_SECS };
        if !self.listen_noted && self.listened_s >= enough {
            self.listen_noted = true;
            self.note_listen(false, cx);
            self.extend_queue(cx);
        }
    }

    /// Called right before another track replaces the current one.
    pub(super) fn close_listening(&mut self, next_id: &str, cx: &mut Context<Self>) {
        let changed = self.current_track.as_ref().is_some_and(|t| t.id != next_id);
        if changed && !self.listen_noted && self.listened_s > 2.0 {
            self.note_listen(true, cx);
        }
        self.listened_s = 0.0;
        self.listen_noted = false;
    }

    /// Near the end of the queue, adds songs close to the last one so the music never loops.
    pub(super) fn extend_queue(&mut self, cx: &mut Context<Self>) {
        if self.queue_extending || self.shuffle || self.repeat || self.remote_target_id.is_some() {
            return;
        }
        let Some(cur) = &self.current_track else { return };
        let left = match self.queue.iter().position(|t| t.id == cur.id) {
            Some(i) => self.queue.len() - 1 - i,
            None => return,
        };
        let Some(seed) = self.queue.last().cloned().filter(|_| left <= 2) else { return };
        self.queue_extending = true;
        let (queue, log, seed_id) = (self.queue.clone(), self.taste_log.clone(), seed.id.clone());
        let task = cx
            .background_executor()
            .spawn(async move { mixes::continue_queue(&seed, &queue, &log) });
        cx.spawn(async move |this, cx| {
            let more = task.await;
            let _ = this.update(cx, |view, cx| {
                view.queue_extending = false;
                // Another queue may have started meanwhile.
                if more.is_empty() || view.queue.last().map(|t| &t.id) != Some(&seed_id) {
                    return;
                }
                view.preload_track_covers(&more, cx);
                view.queue.extend(more);
                view.broadcast_connect_state();
                cx.notify();
            });
        })
        .detach();
    }

    // ─── Mixes ──────────────────────────────────────────────────────────────────

    pub(super) fn open_mix(&mut self, number: usize, cx: &mut Context<Self>) {
        if let Some(m) = self.daily.mixes.iter().find(|m| m.number == number) {
            let tracks = m.tracks.clone();
            self.preload_track_covers(&tracks, cx);
        }
        self.navigate(Page::Mix(number), cx);
    }

    pub(super) fn play_mix(&mut self, number: usize, cx: &mut Context<Self>) {
        let Some(m) = self.daily.mixes.iter().find(|m| m.number == number) else { return };
        let tracks = m.tracks.clone();
        self.preload_track_covers(&tracks, cx);
        if let Some(first) = tracks.first().cloned() {
            self.shuffle = false;
            self.play_track(first, Some(tracks), cx);
        }
    }

    /// Main button of the home page: all of today's mixes, blended.
    pub(super) fn play_todays_mix(&mut self, cx: &mut Context<Self>) {
        let mut tracks = mixes::blend(&self.daily.mixes, 40);
        if tracks.is_empty() {
            tracks = self.picks.iter().map(|p| p.track.clone()).collect();
        }
        if tracks.is_empty() {
            tracks = self.recent_tracks.clone();
        }
        match tracks.first().cloned() {
            Some(first) => {
                self.preload_track_covers(&tracks, cx);
                self.shuffle = false;
                self.play_track(first, Some(tracks), cx);
            }
            None => self.navigate(Page::Search, cx),
        }
    }

    pub(super) fn render_mix_page(&self, number: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(mix) = self.daily.mixes.iter().find(|m| m.number == number) else {
            return div()
                .w_full()
                .py(px(120.0))
                .flex()
                .justify_center()
                .text_size(px(14.0))
                .text_color(color(TEXT_MUTED))
                .child("This mix has made way for a new one.")
                .into_any_element();
        };
        let stops = match (number.max(1) - 1) % 5 {
            0 => [0x914D35, 0xC78666, 0xC78666, 0x914D35],
            1 => [0x386C68, 0x67A79B, 0x67A79B, 0x386C68],
            2 => [0x8E5B3B, 0xD1A04D, 0xD1A04D, 0x8E5B3B],
            3 => [0x804064, 0xB97395, 0xB97395, 0x804064],
            _ => [0x4E5A8E, 0x8898CE, 0x8898CE, 0x4E5A8E],
        };
        let queue = mix.tracks.clone();
        let shuffled = queue.clone();
        let minutes = queue.iter().map(|t| t.duration_ms).sum::<u64>() / 60_000;
        let meta = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .text_size(px(14.0))
            .text_color(color(TEXT_SECONDARY))
            .child(mix.blurb.clone())
            .child(format!("{} tracks, {minutes} min. New every day.", queue.len()))
            .into_any_element();
        let actions = div()
            .flex()
            .flex_row()
            .gap(px(8.0))
            .child(
                self.render_primary_btn("mix-play-all", "Play mix", Some("icons/play.svg"))
                    .on_click(cx.listener(move |this, _ev, _win, cx| this.play_mix(number, cx))),
            )
            .child(
                self.render_icon_btn("mix-shuffle-all", "icons/shuffle.svg", "Shuffle").on_click(cx.listener(
                    move |this, _ev, _win, cx| {
                        this.play_shuffled(shuffled.clone(), cx);
                    },
                )),
            );
        let art = div().size(px(196.0)).child(
            img(woven(mix_art(number), 196.0, 196.0, Tint::None)).size(px(196.0)).rounded(px(12.0)),
        );
        let rows = queue.iter().cloned().map(|t| (t, None)).collect();
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(self.render_collection_header(art, stops, mix_title(mix), meta))
            .child(self.render_collection_body("mix", actions, rows, queue, "", cx))
            .into_any_element()
    }

    /// One line under the greeting.
    pub(super) fn home_subtitle(&self) -> String {
        let names: Vec<&str> =
            self.daily.mixes.iter().filter(|m| m.title != "Discovery").map(|m| m.title.as_str()).take(3).collect();
        match names.as_slice() {
            [] => match self.recent_tracks.first().and_then(|t| t.artists.first()) {
                Some(a) => format!("Tuned around {a} and your recent sessions."),
                None => "Search for a few songs you love and your mix takes shape here.".to_string(),
            },
            [a] => format!("Built today around {a}."),
            [a, b] => format!("Built today around {a} and {b}."),
            [a, b, c, ..] => format!("Built today around {a}, {b} and {c}."),
        }
    }
}
