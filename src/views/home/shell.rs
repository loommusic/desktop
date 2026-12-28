use super::*;
use crate::art::{Tint, woven};
use crate::theme::{ACCENT_DISPLAY, BG_FRAME, current_accent_rgb, is_dark_mode};
use gpui::{PathBuilder, Rgba, canvas, point};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

pub(super) const RAIL_W: f32 = 76.0;
pub(super) const FRAME_PAD: f32 = 10.0;
const FRAME_BAR_H: f32 = 56.0;
/// Space the floating dock covers at the bottom of every page.
pub(super) const DOCK_CLEARANCE: f32 = 116.0;

pub(super) struct DailyMix {
    pub number: usize,
    pub artists: String,
    pub tracks: Vec<ApiTrack>,
}

struct Tip(&'static str);

impl Render for Tip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(8.0))
            .bg(color(TEXT_PRIMARY))
            .font_family(FONT_UI)
            .text_size(px(12.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(color(BG_WHITE))
            .child(self.0)
    }
}

/// Raised surface: white on the light frame, one step lighter than the panel in dark mode.
pub(super) fn raised() -> Rgba {
    if is_dark_mode() {
        color(BG_ALABASTER)
    } else {
        color(BG_WHITE)
    }
}

fn track_hash(tracks: &[ApiTrack], h: &mut impl Hasher) {
    for t in tracks {
        t.id.hash(h);
    }
}

/// Splits the listener's own pool into up to five mixes. An artist never spans two mixes and the
/// order inside a mix changes once a day.
fn build_daily_mixes(pool: Vec<ApiTrack>, day: u64) -> Vec<DailyMix> {
    const MIN_TRACKS: usize = 4;
    let mut groups: Vec<(String, Vec<ApiTrack>)> = Vec::new();
    let mut seen = HashSet::new();
    for t in pool {
        if !seen.insert(t.id.clone()) {
            continue;
        }
        let artist = t.artists.first().cloned().unwrap_or_else(|| "Unknown artist".into());
        match groups.iter_mut().find(|(a, _)| *a == artist) {
            Some((_, list)) => list.push(t),
            None => groups.push((artist, vec![t])),
        }
    }
    let count = (seen.len() / MIN_TRACKS).min(groups.len()).min(5);
    if count == 0 {
        return Vec::new();
    }
    groups.sort_by_key(|(_, list)| std::cmp::Reverse(list.len()));
    let mut bins: Vec<Vec<(String, Vec<ApiTrack>)>> = (0..count).map(|_| Vec::new()).collect();
    for g in groups {
        if let Some(bin) = bins
            .iter_mut()
            .min_by_key(|b| b.iter().map(|(_, l)| l.len()).sum::<usize>())
        {
            bin.push(g);
        }
    }
    bins.into_iter()
        .enumerate()
        .map(|(i, bin)| {
            let artists = bin
                .iter()
                .take(3)
                .map(|(a, _)| a.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let mut tracks: Vec<ApiTrack> = bin.into_iter().flat_map(|(_, l)| l).collect();
            let mut seed = (day as u32).wrapping_add(i as u32 * 7919) | 1;
            for k in (1..tracks.len()).rev() {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                tracks.swap(k, (seed >> 8) as usize % (k + 1));
            }
            DailyMix { number: i + 1, artists, tracks }
        })
        .collect()
}

impl HomeView {
    /// Mixes stay put while listening: history changes alone never reshuffle them.
    pub(super) fn daily_mixes(&self) -> Rc<Vec<DailyMix>> {
        let day = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() / 86_400)
            .unwrap_or(0);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        day.hash(&mut h);
        track_hash(&self.recommendations, &mut h);
        (self.recent_tracks.is_empty(), self.liked_tracks.is_empty()).hash(&mut h);
        let key = h.finish();
        if let Some((k, mixes)) = self.mix_cache.borrow().as_ref() {
            if *k == key {
                return mixes.clone();
            }
        }
        let pool = self
            .recommendations
            .iter()
            .chain(&self.recent_tracks)
            .chain(&self.liked_tracks)
            .cloned()
            .collect();
        let mixes = Rc::new(build_daily_mixes(pool, day));
        *self.mix_cache.borrow_mut() = Some((key, mixes.clone()));
        mixes
    }

    // ─── Icon Rail ──────────────────────────────────────────────────────────────

    fn rail_button(&self, id: &'static str, tip: &'static str, icon: &'static str, active: bool) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .w(px(48.0))
            .h(px(44.0))
            .flex_shrink_0()
            .rounded(px(12.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(active, |d| {
                d.bg(raised()).shadow(vec![make_shadow(0x111114, 0.07, 1.0, 4.0)])
            })
            .when(!active, |d| d.hover(|s| s.bg(color(BG_HOVER))))
            .tooltip(move |_win, cx| cx.new(|_| Tip(tip)).into())
            .child(svg().path(icon).size(px(20.0)).text_color(if active {
                color(BRAND_PRIMARY)
            } else {
                color(TEXT_PRIMARY)
            }))
    }

    pub(super) fn render_rail(&self, cx: &mut Context<Self>) -> gpui::Div {
        let nav: [(Page, &'static str, &'static str, &'static str); 4] = [
            (Page::Home, "Home", "icons/home.svg", "icons/home-outline.svg"),
            (Page::Search, "Search", "icons/search.svg", "icons/search.svg"),
            (Page::Library, "Library", "icons/library.svg", "icons/library-outline.svg"),
            (Page::Wrapped, "Wrapped", "icons/wrapped.svg", "icons/wrapped-outline.svg"),
        ];
        let active = self.visible_page().top_nav_index();
        let ring = |on: bool| {
            div().rounded(px(13.0)).p(px(2.0)).border_2().border_color(if on {
                color(BRAND_PRIMARY)
            } else {
                color_alpha(0x00000000)
            })
        };
        let visible = self.visible_page().clone();

        div()
            .w(px(RAIL_W))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .id("rail-logo")
                    .w_full()
                    .h(px(FRAME_BAR_H))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _ev, _win, cx| this.navigate(Page::Home, cx)))
                    .child(svg().path("icons/loom.svg").size(px(30.0)).text_color(color(BRAND_PRIMARY))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .pt(px(6.0))
                    .children(nav.into_iter().enumerate().map(|(i, (page, label, on, off))| {
                        let is_on = active == Some(i);
                        self.rail_button(label, label, if is_on { on } else { off }, is_on)
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                this.navigate(page.clone(), cx);
                            }))
                    })),
            )
            .child(div().w(px(28.0)).h(px(1.0)).my(px(13.0)).flex_shrink_0().bg(color(0xD0D0DA)))
            .child(
                div()
                    .id("rail-playlists")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                ring(visible == Page::LikedSongs)
                                    .id("rail-liked")
                                    .cursor_pointer()
                                    .tooltip(|_win, cx| cx.new(|_| Tip("Liked Songs")).into())
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.navigate(Page::LikedSongs, cx);
                                    }))
                                    .child(self.render_liked_art(48.0, 10.0)),
                            )
                            .children(self.playlists.iter().enumerate().map(|(i, pl)| {
                                let pid = pl.id.clone();
                                ring(matches!(&visible, Page::Playlist(id) if *id == pl.id))
                                    .id(ElementId::Name(format!("rail-pl-{i}").into()))
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.88))
                                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                                        this.open_playlist(pid.clone(), cx);
                                    }))
                                    .child(self.render_playlist_art(pl, 48.0, 10.0))
                            }))
                            .child(
                                div()
                                    .id("rail-new-playlist")
                                    .mt(px(4.0))
                                    .size(px(48.0))
                                    .rounded(px(10.0))
                                    .bg(color(BG_HOVER))
                                    .hover(|s| s.bg(color(0xE2E2EA)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .tooltip(|_win, cx| cx.new(|_| Tip("New playlist")).into())
                                    .on_click(cx.listener(|this, _ev, win, cx| {
                                        this.navigate(Page::Library, cx);
                                        this.show_new_playlist = true;
                                        this.new_playlist_input.update(cx, |i, cx| i.focus(win, cx));
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/plus.svg")
                                            .size(px(18.0))
                                            .text_color(color(TEXT_SECONDARY)),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .pt(px(8.0))
                    .pb(px(14.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        self.rail_button("rail-settings", "Settings", "icons/settings.svg", self.page == Page::Settings)
                            .on_click(cx.listener(|this, _ev, _win, cx| this.navigate(Page::Settings, cx))),
                    )
                    .child(
                        div()
                            .id("rail-avatar")
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.88))
                            .tooltip(|_win, cx| cx.new(|_| Tip("Your account")).into())
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.settings_section = SettingsSection::Account;
                                this.navigate(Page::Settings, cx);
                                cx.notify();
                            }))
                            .child(self.render_user_avatar(42.0)),
                    ),
            )
    }

    // ─── Frame Bar: history, search, window controls ────────────────────────────

    pub(super) fn render_frame_bar(&self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let can_back = self.nav_pos > 0;
        let can_fwd = self.nav_pos + 1 < self.nav_history.len();
        let focused = self.search_input.read(cx).is_focused(window);
        let arrow = |id: &'static str, icon: &'static str, on: bool| {
            div()
                .id(id)
                .size(px(34.0))
                .rounded(px(9.0))
                .flex()
                .items_center()
                .justify_center()
                .when(on, |d| d.cursor_pointer().hover(|s| s.bg(color(BG_HOVER))))
                .child(svg().path(icon).size(px(15.0)).text_color(if on {
                    color(TEXT_PRIMARY)
                } else {
                    color(0xC2C2CE)
                }))
        };
        let drag = || {
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
        };

        div()
            .h(px(FRAME_BAR_H))
            .w_full()
            .flex_shrink_0()
            .pr(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(4.0))
                    .child(
                        arrow("nav-back", "icons/chevron-left.svg", can_back)
                            .on_click(cx.listener(|this, _ev, _win, cx| this.go_back(cx))),
                    )
                    .child(
                        arrow("nav-fwd", "icons/chevron-right.svg", can_fwd)
                            .on_click(cx.listener(|this, _ev, _win, cx| this.go_forward(cx))),
                    ),
            )
            .child(drag())
            .child(
                div()
                    .id("frame-search")
                    .w(px(420.0))
                    .h(px(40.0))
                    .pl(px(14.0))
                    .pr(px(12.0))
                    .rounded(px(10.0))
                    .bg(raised())
                    .border_2()
                    .border_color(if focused {
                        color(BRAND_PRIMARY)
                    } else {
                        color_alpha(0x00000000)
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _win, cx| {
                        if ev.keystroke.key == "enter"
                            && !this.search_input.read(cx).value().trim().is_empty()
                        {
                            this.navigate(Page::Search, cx);
                            this.run_search(cx);
                        }
                    }))
                    .child(svg().path("icons/search.svg").size(px(16.0)).text_color(color(TEXT_SECONDARY)))
                    .child(div().flex_1().min_w_0().child(self.search_input.clone()))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.5))
                            .text_color(color(TEXT_MUTED))
                            .child(if self.search_loading { "Searching" } else { "Ctrl K" }),
                    ),
            )
            .child(drag())
            .child(self.window_chrome.clone())
    }

    /// GPUI clips to rectangles, so the panel's round corners are painted over its content.
    pub(super) fn render_panel_corners(&self) -> impl IntoElement + use<> {
        canvas(
            |_, _, _| (),
            |b, _, window, _| {
                let r = px(16.0);
                let k = 0.448; // 1 - circle constant
                let (l, t, rt, bt) = (b.left(), b.top(), b.right(), b.bottom());
                for (x, y, sx, sy) in [(l, t, 1.0, 1.0), (rt, t, -1.0, 1.0), (l, bt, 1.0, -1.0), (rt, bt, -1.0, -1.0)] {
                    let mut p = PathBuilder::fill();
                    p.move_to(point(x, y));
                    p.line_to(point(x + r * sx, y));
                    p.cubic_bezier_to(
                        point(x, y + r * sy),
                        point(x + r * (k * sx), y),
                        point(x, y + r * (k * sy)),
                    );
                    p.close();
                    if let Ok(path) = p.build() {
                        window.paint_path(path, color(BG_FRAME));
                    }
                }
            },
        )
        .absolute()
        .inset_0()
    }

    // ─── The Thread: progress as a wave that pulls taut on pause ────────────────

    pub(super) fn render_thread(&self, fraction: f32, moving: bool, amp: f32, thread: Rgba, rest: Option<Rgba>) -> gpui::Div {
        let phase = if moving { self.anim_time_s * 16.0 } else { 0.0 };
        div().w_full().h(px(amp.max(4.0) * 2.0 + 4.0)).child(
            canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    let (x0, w) = (f32::from(b.left()), f32::from(b.size.width));
                    let y = f32::from(b.top()) + f32::from(b.size.height) / 2.0;
                    let end = w * fraction.clamp(0.0, 1.0);
                    if let Some(rest) = rest {
                        let mut p = PathBuilder::stroke(px(2.0));
                        p.move_to(point(px(x0 + end), px(y)));
                        p.line_to(point(px(x0 + w), px(y)));
                        if let Ok(path) = p.build() {
                            window.paint_path(path, rest);
                        }
                    }
                    if end < 1.0 {
                        return;
                    }
                    let mut p = PathBuilder::stroke(px(3.0));
                    let mut x = 0.0_f32;
                    loop {
                        // Taut at both ends so the thread leaves its anchor and meets the knob.
                        let ease = (x / 14.0).min((end - x) / 14.0).clamp(0.0, 1.0);
                        let dy = ((x - phase) * std::f32::consts::TAU / 26.0).sin() * amp * ease;
                        let at = point(px(x0 + x), px(y + dy));
                        if x == 0.0 {
                            p.move_to(at);
                        } else {
                            p.line_to(at);
                        }
                        if x >= end {
                            break;
                        }
                        x = (x + 2.0).min(end);
                    }
                    if let Ok(path) = p.build() {
                        window.paint_path(path, thread);
                    }
                },
            )
            .size_full(),
        )
    }

    // ─── Pages ──────────────────────────────────────────────────────────────────

    /// Page under the settings window, or the current page.
    pub(super) fn visible_page(&self) -> &Page {
        if self.page != Page::Settings {
            return &self.page;
        }
        self.nav_history[..self.nav_pos.min(self.nav_history.len())]
            .iter()
            .rev()
            .find(|p| **p != Page::Settings)
            .unwrap_or(&Page::Home)
    }

    pub(super) fn close_settings(&mut self, cx: &mut Context<Self>) {
        if self.nav_pos > 0 && self.nav_history[self.nav_pos - 1] != Page::Settings {
            self.go_back(cx);
        } else {
            self.navigate(Page::Home, cx);
        }
    }

    pub(super) fn render_settings_modal(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let h = (self.viewport_h - 64.0).clamp(480.0, 660.0);
        let w = (self.viewport_w - 80.0).min(960.0);
        let rev = self.page_anim_rev;
        div()
            .id("settings-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(color_alpha(0x0E0E1380))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _ev, _win, cx| this.close_settings(cx)))
            .child(
                div()
                    .id("settings-window")
                    .relative()
                    .w(px(w))
                    .h(px(h))
                    .rounded(px(16.0))
                    .bg(color(BG_WHITE))
                    .shadow(vec![make_shadow(0x111114, 0.28, 24.0, 64.0)])
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(self.render_settings_page(cx))
                    .child(
                        div()
                            .id("settings-close")
                            .absolute()
                            .top(px(18.0))
                            .right(px(18.0))
                            .size(px(36.0))
                            .rounded(px(10.0))
                            .hover(|s| s.bg(color(BG_SUBTLE)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                cx.stop_propagation();
                                this.close_settings(cx);
                            }))
                            .child(svg().path("icons/x.svg").size(px(15.0)).text_color(color(TEXT_SECONDARY))),
                    ),
            )
            .with_animation(
                ElementId::Name(format!("settings-in-{rev}").into()),
                Animation::new(Duration::from_millis(180)),
                |el, d| el.opacity(1.0 - (1.0 - d).powi(3)),
            )
            .into_any_element()
    }

    // ─── Shared building blocks ─────────────────────────────────────────────────

    /// 40px square button holding a single icon.
    pub(super) fn render_icon_btn(&self, id: &'static str, icon: &'static str, tip: &'static str) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .size(px(40.0))
            .flex_shrink_0()
            .rounded(px(10.0))
            .bg(color(BG_SUBTLE))
            .hover(|s| s.bg(color(BG_HOVER)))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .tooltip(move |_win, cx| cx.new(|_| Tip(tip)).into())
            .child(svg().path(icon).size(px(17.0)).text_color(color(TEXT_PRIMARY)))
    }

    /// Text chip filter, ink when selected.
    pub(super) fn render_chip(&self, id: String, label: &str, active: bool) -> gpui::Stateful<gpui::Div> {
        div()
            .id(ElementId::Name(id.into()))
            .h(px(36.0))
            .px(px(14.0))
            .rounded(px(10.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .whitespace_nowrap()
            .text_size(px(13.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .when(active, |d| d.bg(color(TEXT_PRIMARY)).text_color(color(BG_WHITE)))
            .when(!active, |d| {
                d.text_color(color(TEXT_SECONDARY)).hover(|s| s.bg(color(BG_SUBTLE)))
            })
            .child(label.to_string())
    }

    /// Artwork with a title and one muted line, used by every shelf.
    pub(super) fn render_shelf_card(&self, id: String, art: impl IntoElement, title: String, sub: String, w: f32) -> gpui::Stateful<gpui::Div> {
        div()
            .id(ElementId::Name(id.into()))
            .w(px(w))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .cursor_pointer()
            .hover(|s| s.opacity(0.9))
            .child(art)
            .child(
                div()
                    .mt(px(10.0))
                    .w_full()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(color(TEXT_PRIMARY))
                    .child(title),
            )
            .child(
                div()
                    .mt(px(2.0))
                    .w_full()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(px(12.5))
                    .text_color(color(TEXT_MUTED))
                    .child(sub),
            )
    }

    pub(super) fn render_page_title(&self, lead: &str, accent: &str) -> gpui::Div {
        let part = |t: &str, c: u32| {
            div()
                .font_family(FONT_DISPLAY)
                .text_size(px(56.0))
                .line_height(px(60.0))
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .whitespace_nowrap()
                .text_color(color(c))
                .child(t.to_string())
        };
        div()
            .flex()
            .flex_row()
            .items_baseline()
            .gap(px(13.0))
            .child(part(lead, TEXT_PRIMARY))
            .when(!accent.is_empty(), |d| d.child(part(accent, ACCENT_DISPLAY)))
    }

    /// Woven band in cover colours, dissolving into the panel behind a playlist header.
    pub(super) fn render_woven_band(&self, stops: [u32; 4]) -> gpui::Div {
        let w = self.panel_width();
        // Resampled in steps, so resizing the window does not rebuild it for every pixel.
        let step = (w / 160.0).ceil() * 160.0;
        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(220.0))
            .overflow_hidden()
            .child(img(woven("band", step, 220.0, Tint::Thread(stops))).w(px(step)).h(px(220.0)).flex_shrink_0())
    }

    pub(super) fn cover_stops(&self, key: &str, urls: &[String]) -> [u32; 4] {
        let accent = [current_accent_rgb(); 4];
        let loaded: Vec<_> = urls.iter().filter_map(|u| self.image_cache.get(u)).take(4).collect();
        if loaded.is_empty() {
            return accent;
        }
        let key = format!("{key}:{}", loaded.len());
        if let Some(hit) = self.stops_cache.borrow().get(&key) {
            return *hit;
        }
        let bytes: Vec<Vec<u8>> = loaded.iter().map(|i| i.bytes().to_vec()).collect();
        let stops = crate::art::cover_stops(&bytes).unwrap_or(accent);
        self.stops_cache.borrow_mut().insert(key, stops);
        stops
    }
}
