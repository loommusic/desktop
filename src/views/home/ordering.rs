//! Order of a playlist: songs dragged to another place, and sorting so that each one mixes well
//! into the next.

use super::*;
use crate::mix_store;
use crate::theme::{ACCENT_INK, current_accent_rgb};
use crate::transitions::{self, Listed, Voices};

#[derive(Default)]
pub(super) struct Ordering {
    sorting: Option<Sorting>,
    rounds: u64,
    /// Order before the last sort, to go back to it.
    undo: Option<(String, Vec<String>)>,
    /// Orders on their way to the server, by playlist.
    saves: HashMap<String, Save>,
    drag: Option<Drag>,
}

struct Sorting {
    source: String,
    round: u64,
    /// Songs that had to be listened to first.
    heard: usize,
    to_hear: usize,
}

/// What the server has, and what it should have. Keys are those of the items.
struct Save {
    saved: Vec<String>,
    wanted: Vec<String>,
}

/// The song being dragged, and where it would land.
struct Drag {
    from: usize,
    count: usize,
    pointer: f32,
    /// Top of the first row, in the page, and distance from one row to the next.
    top: f32,
    pitch: f32,
}

impl Drag {
    /// Rows above the landing place.
    fn slot(&self, scroll: f32) -> usize {
        ((self.pointer - scroll - self.top) / self.pitch).round().clamp(0.0, self.count as f32) as usize
    }
}

#[derive(Clone)]
pub(super) struct DraggedSong {
    source: String,
    from: usize,
    title: String,
    artist: String,
    cover: Option<Arc<Image>>,
}

/// What follows the pointer.
struct DraggedCard {
    song: DraggedSong,
    at: gpui::Point<Pixels>,
}

impl Render for DraggedCard {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let (ground, ink) = crate::theme::toast_colors();
        let art = match &self.song.cover {
            Some(image) => img(crate::art::cover(image, 36.0)),
            None => img(woven("weave", 36.0, 36.0, Tint::Over(current_accent_rgb()))),
        };
        let line = |text: String, size: f32| {
            div().whitespace_nowrap().overflow_hidden().text_ellipsis().text_size(px(size)).child(text)
        };
        div().pl((self.at.x - px(24.0)).max(px(0.0))).pt((self.at.y - px(24.0)).max(px(0.0))).child(
            div()
                .w(px(250.0))
                .p(px(7.0))
                .rounded(px(12.0))
                .bg(ground)
                .text_color(ink)
                .font_family(FONT_UI)
                .shadow(vec![make_shadow(0x111114, 0.28, 10.0, 28.0)])
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(art.size(px(36.0)).flex_shrink_0().object_fit(ObjectFit::Cover).rounded(px(7.0)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(line(self.song.title.clone(), 13.5).font_weight(gpui::FontWeight::SEMIBOLD))
                        .child(line(self.song.artist.clone(), 12.0).opacity(0.75)),
                ),
        )
    }
}

impl HomeView {
    /// Songs of a list with what identifies each row.
    fn keyed_list(&self, source: &str) -> Vec<(String, ApiTrack)> {
        if source == "liked" {
            self.liked_tracks.iter().map(|t| (t.id.clone(), t.clone())).collect()
        } else if self.active_playlist.as_ref().is_some_and(|p| p.id == source) {
            self.active_playlist_items.iter().map(|i| (i.id.clone(), i.track.clone())).collect()
        } else {
            Vec::new()
        }
    }

    /// Puts a list that had the order `old` in the order `new`, on screen, in the queue and for good.
    fn set_order(&mut self, source: &str, old: Vec<String>, new: Vec<String>, cx: &mut Context<Self>) {
        let before: Vec<String> = self.keyed_list(source).into_iter().map(|(_, t)| t.id).collect();
        if source == "liked" {
            mix_store::arrange(&mut self.liked_tracks, &new, true, |t| &t.id);
            self.mixing.settings.liked_order = self.liked_tracks.iter().map(|t| t.id.clone()).collect();
            self.save_mixing(cx);
            self.save_home(cx);
        } else {
            let mut wanted = new;
            if self.active_playlist.as_ref().is_some_and(|p| p.id == source) {
                mix_store::arrange(&mut self.active_playlist_items, &wanted, false, |i| &i.id);
                wanted = self.active_playlist_items.iter().map(|i| i.id.clone()).collect();
            }
            if let Some(save) = self.ordering.saves.get_mut(source) {
                save.wanted = wanted;
            } else {
                self.ordering.saves.insert(source.to_string(), Save { saved: old, wanted });
                self.save_order(source.to_string(), cx);
            }
        }
        // What plays next follows the list, when it is the one being played as it was.
        let after = self.keyed_list(source);
        if !before.is_empty() && self.queue.iter().map(|t| &t.id).eq(before.iter()) {
            self.queue = after.into_iter().map(|(_, t)| t).collect();
        }
        self.mixing.recheck();
        cx.notify();
    }

    /// Brings the server to the wanted order, one change after the other.
    fn save_order(&mut self, playlist: String, cx: &mut Context<Self>) {
        let token = self.token.clone();
        cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |view, _| {
                    let save = view.ordering.saves.get(&playlist)?;
                    if save.saved == save.wanted {
                        view.ordering.saves.remove(&playlist);
                        return None;
                    }
                    Some((save.saved.clone(), save.wanted.clone()))
                });
                let Ok(Some((saved, wanted))) = next else { return };
                let (token, id, goal) = (token.clone(), playlist.clone(), wanted.clone());
                let result = cx.background_executor().spawn(async move { send_order(&token, &id, &saved, &goal) }).await;
                let _ = this.update(cx, |view, cx| {
                    let Some(save) = view.ordering.saves.get_mut(&playlist) else { return };
                    match result {
                        // Songs may have been taken out meanwhile.
                        Ok(()) => save.saved = wanted.into_iter().filter(|k| save.wanted.contains(k)).collect(),
                        Err(e) => {
                            view.ordering.saves.remove(&playlist);
                            view.show_toast(e, true, cx);
                            // Shows what the server really has.
                            if view.active_playlist.as_ref().is_some_and(|p| p.id == playlist) {
                                view.ordering.undo = None;
                                view.fetch_playlist_contents(playlist.clone(), cx);
                            }
                        }
                    }
                });
            }
        })
        .detach();
    }

    /// An order still on its way wins over what the server just answered.
    pub(super) fn keep_wanted_order(&self, playlist: &str, items: &mut Vec<ApiPlaylistItem>) {
        if let Some(save) = self.ordering.saves.get(playlist) {
            mix_store::arrange(items, &save.wanted, false, |i| &i.id);
        }
    }

    pub(super) fn forget_in_orders(&mut self, item: &str) {
        for save in self.ordering.saves.values_mut() {
            save.saved.retain(|k| k != item);
            save.wanted.retain(|k| k != item);
        }
    }

    /// Liked Songs as the server gives them: the last one liked first.
    pub(super) fn newest_liked_first(&mut self, cx: &mut Context<Self>) {
        self.mixing.settings.liked_order.clear();
        self.ordering.undo = None;
        self.save_mixing(cx);
        self.load_initial_data(cx);
    }

    // ─── Dragging ───────────────────────────────────────────────────────────────

    pub(super) fn dragged_song(&self, source: &str, from: usize, track: &ApiTrack) -> DraggedSong {
        DraggedSong {
            source: source.to_string(),
            from,
            title: track.title.clone(),
            artist: track.artist_line(),
            cover: track.cover_url.as_ref().and_then(|u| self.image_cache.get(u)).cloned(),
        }
    }

    pub(super) fn drag_card(
        song: &DraggedSong,
        at: gpui::Point<Pixels>,
        _window: &mut Window,
        cx: &mut gpui::App,
    ) -> Entity<impl Render + use<>> {
        let song = song.clone();
        cx.new(|_| DraggedCard { song, at })
    }

    /// Row being dragged, and number of rows above its landing place.
    pub(super) fn drag_spot(&self, cx: &gpui::App) -> Option<(usize, usize)> {
        let drag = self.ordering.drag.as_ref().filter(|_| cx.has_active_drag())?;
        Some((drag.from, drag.slot(self.page_scroll.offset().y.into())))
    }

    /// `linked` tells whether transitions are shown between the rows.
    pub(super) fn drag_over_list(
        &mut self,
        ev: &gpui::DragMoveEvent<DraggedSong>,
        count: usize,
        linked: bool,
        cx: &mut Context<Self>,
    ) {
        let from = ev.drag(cx).from;
        let scroll = f32::from(self.page_scroll.offset().y);
        // Six pixels around the rows, two between them, and no transition under the last one.
        let inside = f32::from(ev.bounds.size.height) - 12.0 + 2.0 + if linked { 24.0 } else { 0.0 };
        let started = self.ordering.drag.is_none();
        self.ordering.drag = Some(Drag {
            from,
            count,
            pointer: ev.event.position.y.into(),
            top: f32::from(ev.bounds.top()) + 6.0 - scroll,
            pitch: (inside / count.max(1) as f32).max(1.0),
        });
        if started {
            self.scroll_while_dragging(cx);
        }
        cx.notify();
    }

    /// Near the top or the bottom of the page, brings the rest of the list into view.
    fn scroll_while_dragging(&mut self, cx: &mut Context<Self>) {
        const EDGE: f32 = 70.0;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let going = this.update(cx, |view, cx| {
                    let Some(drag) = view.ordering.drag.as_ref().filter(|_| cx.has_active_drag()) else {
                        view.ordering.drag = None;
                        cx.notify();
                        return false;
                    };
                    let page = view.page_scroll.bounds();
                    let above = f32::from(page.top()) + EDGE - drag.pointer;
                    let below = drag.pointer - (f32::from(page.bottom()) - shell::DOCK_CLEARANCE - EDGE * 0.5);
                    let speed = (above.max(0.0) - below.max(0.0)).clamp(-EDGE, EDGE) * 0.22;
                    if speed != 0.0 {
                        let mut at = view.page_scroll.offset();
                        at.y = (at.y + px(speed)).clamp(-view.page_scroll.max_offset().y, px(0.0));
                        view.page_scroll.set_offset(at);
                        cx.notify();
                    }
                    true
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    pub(super) fn drop_song(&mut self, song: &DraggedSong, cx: &mut Context<Self>) {
        let Some(drag) = self.ordering.drag.take() else { return };
        let slot = drag.slot(self.page_scroll.offset().y.into());
        let to = if slot > song.from { slot - 1 } else { slot };
        let old: Vec<String> = self.keyed_list(&song.source).into_iter().map(|(k, _)| k).collect();
        if to != song.from && song.from < old.len() && to < old.len() {
            let mut new = old.clone();
            let one = new.remove(song.from);
            new.insert(to, one);
            self.ordering.undo = None;
            self.set_order(&song.source, old, new, cx);
        }
        cx.notify();
    }

    // ─── Sorting ────────────────────────────────────────────────────────────────

    /// Listens to the songs Loom does not know yet, then puts each one before the one it mixes best into.
    fn sort_for_mixing(&mut self, source: String, cx: &mut Context<Self>) {
        let list = self.keyed_list(&source);
        if list.len() < 3 {
            return self.show_toast("Sorting takes at least three songs.", false, cx);
        }
        self.ordering.rounds += 1;
        let round = self.ordering.rounds;
        self.ordering.undo = None;
        self.ordering.sorting = Some(Sorting { source: source.clone(), round, heard: 0, to_hear: 0 });
        // One listener at a time.
        self.mixing.stop_hearing();
        cx.notify();
        let token = self.token.clone();
        let choice = self.mixing.settings.source(&source).choice;
        cx.spawn(async move |this, cx| {
            let knows = |t: &ApiTrack| mix_store::known(&t.id).is_some_and(|s| s.analysis.ears == transitions::EARS);
            let all: Vec<ApiTrack> = list.iter().map(|(_, t)| t.clone()).collect();
            let missing = cx
                .background_executor()
                .spawn(async move {
                    let mut seen = HashSet::new();
                    all.into_iter().filter(|t| !knows(t) && seen.insert(t.id.clone())).collect::<Vec<_>>()
                })
                .await;
            // True as long as nobody stopped this sort.
            let step = |cx: &mut gpui::AsyncApp, change: &dyn Fn(&mut Sorting)| {
                this.update(cx, |view, cx| {
                    let going = view.ordering.sorting.as_mut().filter(|s| s.round == round);
                    cx.notify();
                    going.map(change).is_some()
                })
                .unwrap_or(false)
            };
            if !step(cx, &|s| s.to_hear = missing.len()) {
                return;
            }
            for two in missing.chunks(2) {
                let tasks: Vec<_> = two
                    .iter()
                    .map(|track| {
                        let (token, track) = (token.clone(), track.clone());
                        cx.background_executor().spawn(async move { mixing::hear_track(&token, &track) })
                    })
                    .collect();
                for task in tasks {
                    task.await;
                    if !step(cx, &|s| s.heard += 1) {
                        return;
                    }
                }
            }
            let old: Vec<String> = list.iter().map(|(k, _)| k.clone()).collect();
            let (new, unknown) = cx
                .background_executor()
                .spawn(async move {
                    let (known, rest): (Vec<_>, Vec<_>) =
                        list.into_iter().map(|(k, t)| (k, mix_store::known(&t.id), t)).partition(|s| s.1.is_some());
                    let songs: Vec<Listed> = known
                        .iter()
                        .filter_map(|(_, song, t)| {
                            let song = song.as_ref()?;
                            Some(Listed {
                                song: &song.analysis,
                                voices: Voices {
                                    out_ends: song.last_line().map(|l| l.at),
                                    in_starts: song.first_line().map(|l| l.at),
                                },
                                artist: t.artists.first().map_or("", |a| a.as_str()),
                            })
                        })
                        .collect();
                    let order = transitions::mix_order(&songs, choice);
                    let keys = order.into_iter().map(|i| known[i].0.clone()).chain(rest.iter().map(|s| s.0.clone()));
                    (keys.collect::<Vec<_>>(), rest.len())
                })
                .await;
            if !step(cx, &|_| ()) {
                return;
            }
            let _ = this.update(cx, |view, cx| {
                view.ordering.sorting = None;
                if old.len() - unknown < 3 {
                    return view.show_toast("Loom could not listen to these songs. Try again in a moment.", true, cx);
                }
                if unknown > 0 {
                    let songs = if unknown == 1 { "1 song".into() } else { format!("{unknown} songs") };
                    view.show_toast(format!("{songs} could not be read and went to the end."), false, cx);
                }
                view.ordering.undo = Some((source.clone(), old.clone()));
                view.set_order(&source, old, new, cx);
            });
        })
        .detach();
    }

    fn stop_sorting(&mut self, cx: &mut Context<Self>) {
        self.ordering.sorting = None;
        cx.notify();
    }

    pub(super) fn render_sort_button(&self, source: String, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let busy = self.ordering.sorting.is_some();
        div()
            .id("mix-sort")
            .h(px(40.0))
            .px(px(14.0))
            .flex_shrink_0()
            .rounded(px(10.0))
            .bg(color(BG_SUBTLE))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .when(busy, |d| d.opacity(0.5))
            .when(!busy, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(color(BG_HOVER)))
                    .on_click(cx.listener(move |this, _ev, _win, cx| this.sort_for_mixing(source.clone(), cx)))
            })
            .child(svg().path("icons/sort.svg").size(px(17.0)).text_color(color(TEXT_PRIMARY)))
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(13.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(color(TEXT_PRIMARY))
                    .child("Sort for mixing"),
            )
    }

    /// How the sort is going, then a way back.
    pub(super) fn render_sort_strip(&self, source: &str, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let strip = |text: String| {
            div()
                .pl(px(18.0))
                .pr(px(10.0))
                .py(px(10.0))
                .rounded(px(14.0))
                .bg(color(BG_ALABASTER))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .child(div().flex_1().min_w_0().text_size(px(13.0)).text_color(color(TEXT_SECONDARY)).child(text))
        };
        let chip = |id: &str, label: &str| self.render_chip(id.into(), label, false).h(px(32.0)).px(px(12.0));
        if let Some(s) = self.ordering.sorting.as_ref().filter(|s| s.source == source) {
            let waiting = s.heard < s.to_hear;
            let text = if waiting {
                format!("Listening to your songs to find what goes together, {} of {}", s.heard + 1, s.to_hear)
            } else {
                "Finding the best order…".into()
            };
            let done = s.heard as f32 / s.to_hear.max(1) as f32;
            return Some(
                strip(text)
                    .when(waiting, |d| {
                        d.child(
                            div().w(px(160.0)).h(px(6.0)).rounded_full().bg(color(BG_HOVER)).child(
                                div().h_full().w(gpui::relative(done.max(0.04))).rounded_full().bg(color(BRAND_PRIMARY)),
                            ),
                        )
                    })
                    .child(chip("sort-stop", "Stop").on_click(cx.listener(|this, _ev, _win, cx| this.stop_sorting(cx)))),
            );
        }
        self.ordering.undo.as_ref().filter(|u| u.0 == source)?;
        Some(
            strip("Sorted: each song is followed by one it mixes well into.".into()).child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(2.0))
                    .child(chip("sort-undo", "Undo").text_color(color(ACCENT_INK)).on_click(cx.listener(|this, _ev, _win, cx| {
                        let Some((source, back)) = this.ordering.undo.take() else { return };
                        let now = this.keyed_list(&source).into_iter().map(|(k, _)| k).collect();
                        this.set_order(&source, now, back, cx);
                    })))
                    .child(chip("sort-keep", "Keep").on_click(cx.listener(|this, _ev, _win, cx| {
                        this.ordering.undo = None;
                        cx.notify();
                    }))),
            ),
        )
    }
}

fn send_order(token: &str, playlist: &str, saved: &[String], wanted: &[String]) -> Result<(), String> {
    let steps = mix_store::moves(saved, wanted);
    if steps.len() > 2 && api::order_playlist(token, playlist, wanted)? {
        return Ok(());
    }
    for (i, (from, to)) in steps.into_iter().enumerate() {
        // The server takes two requests per second.
        if i > 1 {
            std::thread::sleep(Duration::from_millis(900));
        }
        api::move_in_playlist(token, playlist, from, to)?;
    }
    Ok(())
}
