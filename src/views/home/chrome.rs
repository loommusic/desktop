use super::shell::raised;
use super::*;
use crate::theme::accent_deep_rgb;
use crate::art::{Tint, woven};
use crate::theme::{ACCENT_DISPLAY, ACCENT_INK, ON_ACCENT, current_accent_rgb};

impl HomeView {
    // ─── Shared UI Primitives (ObjectFit::Cover Squares, Zero Wrapping, Domed Squircles) ─

    pub(super) fn render_cover(&self, cover_url: Option<&str>, size_px: f32, radius_px: f32) -> gpui::Div {
        let cached = cover_url.and_then(|u| self.image_cache.get(u)).cloned();
        div()
            .size(px(size_px))
            .flex_shrink_0()
            .rounded(px(radius_px))
            .overflow_hidden()
            .bg(color(BG_SUBTLE))
            .flex()
            .items_center()
            .justify_center()
            .child(if let Some(image) = cached {
                img(crate::art::cover(&image, size_px))
                    .size(px(size_px))
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(radius_px))
                    .into_any_element()
            } else {
                img(woven("weave", size_px, size_px, Tint::Over(current_accent_rgb())))
                    .size(px(size_px))
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(radius_px))
                    .into_any_element()
            })
    }

    /// Spotify-style 2×2 4-cover mosaic for playlists with ≥4 tracks, single cover for 1–3 tracks,
    /// and a plain woven tile for empty playlists.
    pub(super) fn render_playlist_art(
        &self,
        pl: &ApiPlaylist,
        size_px: f32,
        radius_px: f32,
    ) -> gpui::Div {
        if let Some(url) = pl.cover_url.as_deref() {
            if let Some(cached) = self.image_cache.get(url).cloned() {
                return div()
                    .size(px(size_px))
                    .flex_shrink_0()
                    .rounded(px(radius_px))
                    .overflow_hidden()
                    .child(
                        img(crate::art::cover(&cached, size_px))
                            .size(px(size_px))
                            .object_fit(ObjectFit::Cover)
                            .rounded(px(radius_px)),
                    );
            }
        }

        let tile_urls = self
            .playlist_covers
            .get(&pl.id)
            .cloned()
            .unwrap_or_default();

        if tile_urls.len() >= 4 {
            let half = size_px * 0.5;
            let cell = |idx: usize| {
                let u = &tile_urls[idx];
                let base = if let Some(im) = self.image_cache.get(u).cloned() {
                    img(crate::art::cover(&im, half)).size(px(half)).object_fit(ObjectFit::Cover)
                } else {
                    img(woven("weave", half, half, Tint::Over(current_accent_rgb())))
                        .size(px(half))
                        .object_fit(ObjectFit::Cover)
                };
                match idx {
                    0 => base.rounded_tl(px(radius_px)),
                    1 => base.rounded_tr(px(radius_px)),
                    2 => base.rounded_bl(px(radius_px)),
                    _ => base.rounded_br(px(radius_px)),
                }
                .into_any_element()
            };
            return div()
                .size(px(size_px))
                .flex_shrink_0()
                .rounded(px(radius_px))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .h(px(half))
                        .flex()
                        .flex_row()
                        .child(cell(0))
                        .child(cell(1)),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(half))
                        .flex()
                        .flex_row()
                        .child(cell(2))
                        .child(cell(3)),
                );
        }

        if let Some(first_url) = tile_urls.first() {
            return self.render_cover(Some(first_url.as_str()), size_px, radius_px);
        }

        div()
            .size(px(size_px))
            .flex_shrink_0()
            .rounded(px(radius_px))
            .overflow_hidden()
            .child(
                img(woven("weave", size_px, size_px, Tint::Over(current_accent_rgb())))
                    .size(px(size_px))
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(radius_px)),
            )
    }

    pub(super) fn render_liked_art(&self, size_px: f32, radius_px: f32) -> gpui::Div {
        div()
            .size(px(size_px))
            .flex_shrink_0()
            .child(
                img(woven("liked", size_px, size_px, Tint::Over(current_accent_rgb())))
                    .size(px(size_px))
                    .rounded(px(radius_px)),
            )
    }

    pub(super) fn render_cached_art(&self, size_px: f32, radius_px: f32) -> gpui::Div {
        div().size(px(size_px)).flex_shrink_0().child(
            img(woven("saved", size_px, size_px, Tint::Over(accent_deep_rgb())))
                .size(px(size_px))
                .rounded(px(radius_px)),
        )
    }

    pub(super) fn render_user_avatar(&self, size_px: f32) -> gpui::Div {
        let cached = self
            .user
            .avatar_url
            .as_deref()
            .and_then(|u| self.image_cache.get(u))
            .cloned();
        let initial = self
            .user
            .display_name
            .as_deref()
            .unwrap_or(&self.user.username)
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('L')
            .to_uppercase()
            .to_string();

        div()
            .size(px(size_px))
            .flex_shrink_0()
            .rounded_full()
            .overflow_hidden()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .when(cached.is_none(), |d| {
                // Darker cloth than the accent, so the initial stays readable.
                let cloth = crate::theme::darken(current_accent_rgb(), 0.42);
                d.child(
                    img(woven("weave", size_px, size_px, Tint::Over(cloth)))
                        .absolute()
                        .inset_0()
                        .size(px(size_px))
                        .rounded_full(),
                )
            })
            .child(if let Some(image) = cached {
                img(crate::art::cover(&image, size_px))
                    .size(px(size_px))
                    .object_fit(ObjectFit::Cover)
                    .rounded_full()
                    .into_any_element()
            } else {
                div()
                    .relative()
                    .font_family(FONT_DISPLAY)
                    .text_size(px(size_px * 0.54))
                    .line_height(px(size_px))
                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                    .text_color(color(TEXT_ON_BRAND))
                    .child(initial)
                    .into_any_element()
            })
    }

    pub(super) fn render_primary_btn(
        &self,
        id: &'static str,
        label: impl Into<gpui::SharedString>,
        icon_path: Option<&'static str>,
    ) -> gpui::Stateful<gpui::Div> {
        self.flat_btn(id, label.into(), icon_path, ON_ACCENT)
            .bg(color(BRAND_PRIMARY))
            .hover(|s| s.bg(color(BRAND_HOVER)))
    }

    fn flat_btn(
        &self,
        id: &'static str,
        label: gpui::SharedString,
        icon_path: Option<&'static str>,
        ink: u32,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .h(px(40.0))
            .px(px(16.0))
            .flex_shrink_0()
            .rounded(px(10.0))
            .active(|s| s.opacity(0.9))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .cursor_pointer()
            .when_some(icon_path, |d, icon| {
                d.child(svg().path(icon).size(px(15.0)).text_color(color(ink)))
            })
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(13.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(color(ink))
                    .child(label),
            )
    }

    pub(super) fn render_secondary_btn(
        &self,
        id: &'static str,
        label: impl Into<gpui::SharedString>,
        icon_path: Option<&'static str>,
    ) -> gpui::Stateful<gpui::Div> {
        self.flat_btn(id, label.into(), icon_path, TEXT_PRIMARY)
            .bg(color(BG_SUBTLE))
            .hover(|s| s.bg(color(BG_HOVER)))
    }

    // ─── Lyrics Top Bar (transparent, over the artwork) ─────────────────────────

    pub(super) fn render_lyrics_bar(&self, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .h(px(56.0))
            .w_full()
            .flex_shrink_0()
            .pl(px(14.0))
            .pr(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .id("lyrics-back-pill")
                    .h(px(38.0))
                    .px(px(14.0))
                    .rounded(px(10.0))
                    .bg(color_alpha(0xFFFFFF1F))
                    .hover(|s| s.bg(color_alpha(0xFFFFFF33)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _ev, win, cx| {
                        if win.is_fullscreen() {
                            win.toggle_fullscreen();
                        }
                        this.set_lyrics_open(false, cx);
                    }))
                    .child(
                        svg()
                            .path("icons/chevron-down.svg")
                            .size(px(14.0))
                            .text_color(color(TEXT_ON_BRAND)),
                    )
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(color(TEXT_ON_BRAND))
                            .child("Back"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(self.window_chrome.clone())
    }

    // ─── Crisp Uncluttered Track Row (Right-Click + Subtle ••• Context Menu!) ───

    pub(super) fn render_artist_links(
        &self,
        id_prefix: String,
        artists: &[String],
        text_size: f32,
        text_color: gpui::Rgba,
        hover_color: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        if artists.is_empty() {
            return div()
                .w_full()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(px(text_size))
                .text_color(text_color)
                .child("Unknown Artist")
                .into_any_element();
        }
        let mut row = div()
            .w_full()
            .overflow_hidden()
            .flex()
            .flex_row()
            .items_center()
            .whitespace_nowrap();
        for (i, artist_name) in artists.iter().enumerate() {
            if i > 0 {
                row = row.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(text_size))
                        .text_color(text_color)
                        .child(", "),
                );
            }
            let nav_name = artist_name.clone();
            row = row.child(
                div()
                    .id(ElementId::Name(format!("{id_prefix}-al-{i}").into()))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_size(px(text_size))
                    .text_color(text_color)
                    .hover(move |s| s.text_color(hover_color).underline())
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.open_artist_by_name(nav_name.clone(), cx);
                    }))
                    .child(artist_name.clone()),
            );
        }
        row.into_any_element()
    }

    pub(super) fn render_track_row(
        &self,
        id_prefix: &'static str,
        idx: usize,
        track: ApiTrack,
        queue: Vec<ApiTrack>,
        removable_item_id: Option<String>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let is_current = self
            .current_track
            .as_ref()
            .map(|c| c.id == track.id)
            .unwrap_or(false);
        let is_liked = self.liked_ids.contains(&track.id);
        let title = track.title.clone();
        let artists_vec = track.artists.clone();
        let album = track.album.clone().unwrap_or_default();
        let dur = if track.duration_ms > 0 {
            track.formatted_duration()
        } else {
            "—".to_string()
        };
        let cover_url = track.cover_url.clone();

        let mixed = self.mix_source_of(id_prefix).is_some_and(|s| self.mixing.settings.source(&s).on);
        let song_key = mixed.then(|| self.render_song_key(&track.id));
        let track_play = track.clone();
        let track_rclick = track.clone();
        let rem_rclick = removable_item_id.clone();
        let track_more = track;
        let rem_more = removable_item_id;
        let wide = self.panel_width() >= 900.0;

        div()
            .id(ElementId::Name(format!("{id_prefix}-{idx}").into()))
            .h(px(60.0))
            .w_full()
            .px(px(12.0))
            .rounded(px(10.0))
            .when(is_current, |d| {
                d.bg(if crate::theme::is_dark_mode() { color(BG_SUBTLE) } else { color(BG_WHITE) })
                    .shadow(vec![make_shadow(0x111114, 0.06, 1.0, 4.0)])
            })
            .when(!is_current, |d| d.hover(|s| s.bg(color(BG_HOVER))))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _win, cx| {
                    cx.stop_propagation();
                    this.open_track_menu(
                        track_rclick.clone(),
                        ev.position,
                        rem_rclick.clone(),
                        cx,
                    );
                }),
            )
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.close_context_menu(cx);
                // Long lists are looked up on click instead of being copied into each row.
                if let Some(list) = this.list_of(id_prefix) {
                    let source = this.mix_source_of(id_prefix);
                    this.play_from(source, track_play.clone(), list, cx);
                } else if queue.is_empty() {
                    this.play_track_with_similar_queue(track_play.clone(), cx);
                } else {
                    this.play_track(track_play.clone(), Some(queue.clone()), cx);
                }
            }))
            // Index or Playing Icon
            .child(
                div()
                    .w(px(24.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if is_current {
                        motion::playing_bars(self.anim_time_s, self.is_playing, 14.0, color(BRAND_PRIMARY))
                            .into_any_element()
                    } else {
                        div()
                            .text_size(px(12.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(color(TEXT_MUTED))
                            .child(format!("{}", idx + 1))
                            .into_any_element()
                    }),
            )
            // Square 1:1 Cover
            .child(self.render_cover(cover_url.as_deref(), 44.0, 8.0))
            // Title + Artist (Strictly Single Line Ellipsis)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if is_current {
                                color(ACCENT_INK)
                            } else {
                                color(TEXT_PRIMARY)
                            })
                            .child(title),
                    )
                    .child(self.render_artist_links(
                        format!("{id_prefix}-r-{idx}"),
                        &artists_vec,
                        12.5,
                        color(TEXT_SECONDARY),
                        color(ACCENT_INK),
                        cx,
                    )),
            )
            .children(song_key)
            // Album Column (wide viewports)
            .when(wide && !album.is_empty(), |d| {
                d.child(
                    div()
                        .w(px(220.0))
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(px(12.5))
                        .text_color(color(TEXT_MUTED))
                        .child(album),
                )
            })
            // Subtle Liked indicator only if liked (zero permanent icon clutter!)
            .when(is_liked, |d| {
                d.child(
                    svg()
                        .path("icons/heart.svg")
                        .size(px(13.0))
                        .text_color(color(BRAND_PRIMARY)),
                )
            })
            // Duration
            .child(
                div()
                    .w(px(44.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(12.5))
                    .text_color(color(TEXT_MUTED))
                    .child(dur),
            )
            // Subtle ••• button (opens same Right-Click Context Menu)
            .child(
                div()
                    .id(ElementId::Name(format!("{id_prefix}-more-{idx}").into()))
                    .size(px(30.0))
                    .flex_shrink_0()
                    .rounded(px(8.0))
                    .hover(|s| s.bg(color(BG_HOVER)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _win, cx| {
                            cx.stop_propagation();
                            this.open_track_menu(
                                track_more.clone(),
                                ev.position,
                                rem_more.clone(),
                                cx,
                            );
                        }),
                    )
                    .child(
                        svg()
                            .path("icons/dots-three.svg")
                            .size(px(15.0))
                            .text_color(color(TEXT_MUTED)),
                    ),
            )
    }

    /// Compact grid track cell for multi-column Home Quick Picks (clean, right-clickable!)
    pub(super) fn render_compact_track_cell(
        &self,
        id_prefix: &'static str,
        idx: usize,
        track: ApiTrack,
        queue: Vec<ApiTrack>,
        note: Option<String>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let is_current = self
            .current_track
            .as_ref()
            .map(|c| c.id == track.id)
            .unwrap_or(false);
        let title = track.title.clone();
        let artists_vec = track.artists.clone();
        let dur = if track.duration_ms > 0 {
            track.formatted_duration()
        } else {
            String::new()
        };
        let cover_url = track.cover_url.clone();
        let track_play = track.clone();
        let track_rc = track.clone();
        let track_more = track;

        div()
            .id(ElementId::Name(format!("{id_prefix}-{idx}").into()))
            .h(px(if note.is_some() { 74.0 } else { 62.0 }))
            .w_full()
            .px(px(10.0))
            .rounded(px(10.0))
            .when(is_current, |d| d.bg(color(BRAND_TINT)))
            .when(!is_current, |d| d.hover(|s| s.bg(color(BG_ALABASTER))))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _win, cx| {
                    cx.stop_propagation();
                    this.open_track_menu(track_rc.clone(), ev.position, None, cx);
                }),
            )
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.close_context_menu(cx);
                if queue.is_empty() {
                    this.play_track_with_similar_queue(track_play.clone(), cx);
                } else {
                    this.play_track(track_play.clone(), Some(queue.clone()), cx);
                }
            }))
            .child({
                let side = if note.is_some() { 54.0 } else { 46.0 };
                div().relative().child(self.render_cover(cover_url.as_deref(), side, 8.0)).when(is_current, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(8.0))
                            .bg(color_alpha(0x11111488))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(motion::playing_bars(self.anim_time_s, self.is_playing, 18.0, color(TEXT_ON_BRAND))),
                    )
                })
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if is_current {
                                color(ACCENT_INK)
                            } else {
                                color(TEXT_PRIMARY)
                            })
                            .child(title),
                    )
                    .child(self.render_artist_links(
                        format!("{id_prefix}-c-{idx}"),
                        &artists_vec,
                        12.5,
                        color(TEXT_SECONDARY),
                        color(ACCENT_INK),
                        cx,
                    ))
                    .when_some(note, |d, note| {
                        d.child(
                            div()
                                .w_full()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_size(px(11.5))
                                .text_color(color(TEXT_MUTED))
                                .child(note),
                        )
                    }),
            )
            .when(!dur.is_empty(), |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(12.5))
                        .text_color(color(TEXT_MUTED))
                        .child(dur),
                )
            })
            .child(
                div()
                    .id(ElementId::Name(format!("{id_prefix}-more-{idx}").into()))
                    .size(px(28.0))
                    .flex_shrink_0()
                    .rounded(px(8.0))
                    .hover(|s| s.bg(color(BG_HOVER)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _win, cx| {
                            cx.stop_propagation();
                            this.open_track_menu(track_more.clone(), ev.position, None, cx);
                        }),
                    )
                    .child(
                        svg()
                            .path("icons/dots-three.svg")
                            .size(px(14.5))
                            .text_color(color(TEXT_MUTED)),
                    ),
            )
    }

    /// Helper: fluid usable content width accounting for Queue drawer
    pub(super) fn content_width(&self) -> f32 {
        (self.panel_width() - if self.queue_open { 344.0 } else { 0.0 }).max(560.0)
    }

    /// Width of the rounded panel beside the rail.
    pub(super) fn panel_width(&self) -> f32 {
        self.viewport_w - shell::RAIL_W - shell::FRAME_PAD
    }

    /// Helper: fluid horizontal padding (never leaves giant empty white side gutters in fullscreen!)
    pub(super) fn page_pad_x(&self) -> f32 {
        (self.content_width() * 0.032).clamp(28.0, 48.0)
    }

    /// Helper: compute exact square card size to fill full width cleanly across N columns
    pub(super) fn responsive_card_size(&self, min_card: f32, max_card: f32, gap: f32) -> (usize, f32) {
        let usable = (self.content_width() - self.page_pad_x() * 2.0).max(400.0);
        let cols = ((usable + gap) / (min_card + gap)).floor().max(3.0) as usize;
        let card_w = ((usable - gap * (cols.saturating_sub(1) as f32)) / (cols as f32))
            .clamp(min_card, max_card);
        (cols, card_w.floor())
    }

    /// Editorial two-tone Bricolage Grotesque section heading
    pub(super) fn render_section_heading(&self, lead: &str, accent: &str) -> gpui::Div {
        div()
            .flex()
            .flex_row()
            .items_baseline()
            .gap(px(6.5))
            .child(
                div()
                    .font_family(FONT_DISPLAY)
                    .text_size(px(26.0))
                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                    .text_color(color(TEXT_PRIMARY))
                    .child(lead.to_string()),
            )
            .when(!accent.is_empty(), |d| {
                d.child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(26.0))
                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                        .text_color(color(ACCENT_DISPLAY))
                        .child(accent.to_string()),
                )
            })
    }

    // ─── Slide-In Queue Drawer (Up Next / File d'attente) ───────────────────────

    pub(super) fn render_queue_drawer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rev = self.queue_anim_rev;
        let cur_id = self.current_track.as_ref().map(|t| t.id.clone());
        let cur_idx = cur_id
            .as_ref()
            .and_then(|id| self.queue.iter().position(|t| &t.id == id));
        let upcoming: Vec<(usize, ApiTrack)> = if let Some(ci) = cur_idx {
            self.queue
                .iter()
                .enumerate()
                .skip(ci + 1)
                .map(|(i, t)| (i, t.clone()))
                .collect()
        } else {
            self.queue
                .iter()
                .enumerate()
                .map(|(i, t)| (i, t.clone()))
                .collect()
        };
        let full_q = self.queue.clone();

        div()
            .id("queue-drawer-panel")
            .w(px(344.0))
            .h_full()
            .flex_shrink_0()
            .bg(color(BG_WHITE))
            .border_l_1()
            .border_color(color(BORDER_SUBTLE))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(64.0))
                    .px(px(18.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(22.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Up next"),
                            )
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded_full()
                                    .bg(color(BG_SUBTLE))
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_MUTED))
                                    .child(format!("{}", upcoming.len())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .when(!upcoming.is_empty(), |d| {
                                d.child(
                                    div()
                                        .id("queue-clear-btn")
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(7.0))
                                        .hover(|s| s.bg(color(BG_SUBTLE)))
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(color(TEXT_SECONDARY))
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                            this.clear_upcoming_queue(cx);
                                        }))
                                        .child("Clear"),
                                )
                            })
                            .child(
                                div()
                                    .id("queue-close-btn")
                                    .size(px(28.0))
                                    .rounded(px(8.0))
                                    .hover(|s| s.bg(color(BG_SUBTLE)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.toggle_queue(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/x.svg")
                                            .size(px(13.0))
                                            .text_color(color(TEXT_SECONDARY)),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .id("queue-scroll-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .when_some(self.current_track.clone(), |d, cur| {
                        let cov = cur.cover_url.clone();
                        let title = cur.title.clone();
                        let artist = cur.artist_line();
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .px(px(4.0))
                                        .text_size(px(11.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_MUTED))
                                        .child("Now playing"),
                                )
                                .child(
                                    div()
                                        .p(px(10.0))
                                        .rounded(px(14.0))
                                        .bg(color(BRAND_TINT))
                                        .border_1()
                                        .border_color(color(BRAND_PEACH))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(11.0))
                                        .child(self.render_cover(cov.as_deref(), 44.0, 9.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .gap(px(2.0))
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .whitespace_nowrap()
                                                        .overflow_hidden()
                                                        .text_ellipsis()
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(crate::theme::ACCENT_INK))
                                                        .child(title),
                                                )
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .whitespace_nowrap()
                                                        .overflow_hidden()
                                                        .text_ellipsis()
                                                        .text_size(px(11.5))
                                                        .text_color(color(TEXT_SECONDARY))
                                                        .child(artist),
                                                ),
                                        ),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .px(px(4.0))
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_MUTED))
                                    .child("Next in queue"),
                            )
                            .child(if upcoming.is_empty() {
                                div()
                                    .p(px(20.0))
                                    .rounded(px(14.0))
                                    .bg(color(BG_ALABASTER))
                                    .text_size(px(12.5))
                                    .text_color(color(TEXT_MUTED))
                                    .child("Right-click any track and choose Play Next or Add to Queue.")
                                    .into_any_element()
                            } else {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .children(upcoming.into_iter().map(|(q_idx, t)| {
                                        let t_play = t.clone();
                                        let q_clone = full_q.clone();
                                        let cov = t.cover_url.clone();
                                        let title = t.title.clone();
                                        let artist = t.artist_line();
                                        div()
                                            .id(ElementId::Name(format!("q-item-{q_idx}").into()))
                                            .h(px(52.0))
                                            .px(px(8.0))
                                            .rounded(px(10.0))
                                            .hover(|s| s.bg(color(BG_ALABASTER)))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(10.0))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.play_track(
                                                    t_play.clone(),
                                                    Some(q_clone.clone()),
                                                    cx,
                                                );
                                            }))
                                            .child(self.render_cover(cov.as_deref(), 36.0, 8.0))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(1.0))
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .whitespace_nowrap()
                                                            .overflow_hidden()
                                                            .text_ellipsis()
                                                            .text_size(px(12.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child(title),
                                                    )
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .whitespace_nowrap()
                                                            .overflow_hidden()
                                                            .text_ellipsis()
                                                            .text_size(px(11.5))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child(artist),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id(ElementId::Name(
                                                        format!("q-rem-{q_idx}").into(),
                                                    ))
                                                    .size(px(24.0))
                                                    .flex_shrink_0()
                                                    .rounded(px(6.0))
                                                    .hover(|s| s.bg(color(BG_HOVER)))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _win, cx| {
                                                            cx.stop_propagation();
                                                            this.remove_from_queue(q_idx, cx);
                                                        },
                                                    ))
                                                    .child(
                                                        svg()
                                                            .path("icons/x.svg")
                                                            .size(px(11.0))
                                                            .text_color(color(TEXT_MUTED)),
                                                    ),
                                            )
                                    }))
                                    .into_any_element()
                            }),
                    ),
            )
            .with_animation(
                ElementId::Name(format!("queue-slide-{rev}").into()),
                Animation::new(Duration::from_millis(220)),
                |el, delta| {
                    let ease = 1.0 - (1.0 - delta).powi(3);
                    el.opacity(ease).ml(px((1.0 - ease) * 28.0))
                },
            )
    }

    // ─── Spring-Animated Right-Click Track Context Menu ─────────────────────────

    pub(super) fn render_context_menu(
        &self,
        menu: TrackContextMenu,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let track = menu.track;
        let is_liked = self.liked_ids.contains(&track.id);
        let t_radio = track.clone();
        let t_next = track.clone();
        let t_queue = track.clone();
        let t_like = track.clone();
        let t_copy = track.clone();
        let t_report = track.clone();
        let t_pl = track.clone();
        let rem_id = menu.removable_item_id;
        let show_pls = menu.show_playlists;
        let rev = menu.rev;

        let menu_row = |id: &'static str, icon: &'static str, label: &'static str, danger: bool| {
            div()
                .id(id)
                .h(px(36.0))
                .px(px(10.0))
                .rounded(px(9.0))
                .hover(move |s| {
                    s.bg(if danger {
                        color(0xFEE2E2)
                    } else {
                        color(BG_SUBTLE)
                    })
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .cursor_pointer()
                .child(svg().path(icon).size(px(15.0)).text_color(if danger {
                    color(DANGER)
                } else {
                    color(TEXT_SECONDARY)
                }))
                .child(
                    div()
                        .flex_1()
                        .whitespace_nowrap()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(if danger {
                            color(DANGER)
                        } else {
                            color(TEXT_PRIMARY)
                        })
                        .child(label),
                )
        };

        div()
            .id("ctx-menu-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _win, cx| {
                    this.close_context_menu(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _ev, _win, cx| {
                    this.close_context_menu(cx);
                }),
            )
            .child(
                div()
                    .id("ctx-menu-card")
                    .absolute()
                    .left(px(menu.x))
                    .top(px(menu.y))
                    .w(px(248.0))
                    .p(px(6.0))
                    .rounded(px(15.0))
                    .bg(color(0xFAFAFC))
                    .border_1()
                    .border_color(color(BORDER_DEFAULT))
                    .shadow(vec![
                        make_shadow(0x111114, 0.14, 10.0, 28.0),
                        make_shadow(0x111114, 0.05, 2.0, 6.0),
                    ])
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    // Mini Track Header inside Menu
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(7.0))
                            .mb(px(2.0))
                            .border_b_1()
                            .border_color(color(BORDER_SUBTLE))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(9.0))
                            .child(self.render_cover(track.cover_url.as_deref(), 32.0, 7.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .w_full()
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(12.5))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child(track.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(11.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child(track.artist_line()),
                                    ),
                            ),
                    )
                    // Go to Artist (when track has an artist)
                    .when_some(track.artists.first().cloned(), |d, primary_artist| {
                        d.child(
                            menu_row("ctx-artist", "icons/user.svg", "Go to Artist", false)
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.close_context_menu(cx);
                                    this.open_artist_by_name(primary_artist.clone(), cx);
                                })),
                        )
                    })
                    // Start Radio
                    .child(
                        menu_row("ctx-radio", "icons/radio.svg", "Start Radio", false).on_click(
                            cx.listener(move |this, _ev, _win, cx| {
                                this.close_context_menu(cx);
                                this.start_track_radio(t_radio.clone(), cx);
                            }),
                        ),
                    )
                    // Play Next
                    .child(
                        menu_row("ctx-play-next", "icons/play-next.svg", "Play Next", false)
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                this.close_context_menu(cx);
                                this.queue_play_next(t_next.clone(), cx);
                            })),
                    )
                    // Add to Queue
                    .child(
                        menu_row(
                            "ctx-add-queue",
                            "icons/list-plus.svg",
                            "Add to Queue",
                            false,
                        )
                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                            this.close_context_menu(cx);
                            this.queue_add_end(t_queue.clone(), cx);
                        })),
                    )
                    .child(div().h(px(1.0)).mx(px(8.0)).my(px(2.0)).bg(color(BORDER_SUBTLE)))
                    // Like / Unlike
                    .child(
                        menu_row(
                            "ctx-like",
                            if is_liked {
                                "icons/heart.svg"
                            } else {
                                "icons/heart-outline.svg"
                            },
                            if is_liked {
                                "Remove from Liked"
                            } else {
                                "Like Song"
                            },
                            false,
                        )
                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                            this.close_context_menu(cx);
                            this.toggle_like(t_like.clone(), cx);
                        })),
                    )
                    // Add to Playlist (expands real playlist chooser!)
                    .child(
                        menu_row("ctx-add-pl-toggle", "icons/plus.svg", "Add to Playlist", false)
                            .child(
                                svg()
                                    .path(if show_pls {
                                        "icons/chevron-down.svg"
                                    } else {
                                        "icons/chevron-right.svg"
                                    })
                                    .size(px(12.0))
                                    .text_color(color(TEXT_MUTED)),
                            )
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                if let Some(m) = &mut this.context_menu {
                                    m.show_playlists = !m.show_playlists;
                                }
                                cx.notify();
                            })),
                    )
                    .when(show_pls, |d| {
                        d.child(
                            div()
                                .mx(px(6.0))
                                .my(px(2.0))
                                .p(px(4.0))
                                .max_h(px(150.0))
                                .id("ctx-pl-list")
                                .overflow_y_scroll()
                                .rounded(px(10.0))
                                .bg(color(BG_SUBTLE))
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(if self.playlists.is_empty() {
                                    div()
                                        .px(px(8.0))
                                        .py(px(6.0))
                                        .text_size(px(12.0))
                                        .text_color(color(TEXT_MUTED))
                                        .child("No playlists yet")
                                        .into_any_element()
                                } else {
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(1.0))
                                        .children(self.playlists.iter().enumerate().map(
                                            |(pi, pl)| {
                                                let pid = pl.id.clone();
                                                let pname = pl.name.clone();
                                                let t_add = t_pl.clone();
                                                div()
                                                    .id(ElementId::Name(
                                                        format!("ctx-pl-pick-{pi}").into(),
                                                    ))
                                                    .h(px(30.0))
                                                    .px(px(8.0))
                                                    .rounded(px(7.0))
                                                    .hover(|s| s.bg(color(BG_WHITE)))
                                                    .flex()
                                                    .items_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _win, cx| {
                                                            this.close_context_menu(cx);
                                                            this.add_track_to_specific_playlist(
                                                                pid.clone(),
                                                                pname.clone(),
                                                                t_add.clone(),
                                                                cx,
                                                            );
                                                        },
                                                    ))
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .whitespace_nowrap()
                                                            .overflow_hidden()
                                                            .text_ellipsis()
                                                            .text_size(px(12.5))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child(pl.name.clone()),
                                                    )
                                            },
                                        ))
                                        .into_any_element()
                                }),
                        )
                    })
                    // Copy Track Info
                    .child(
                        menu_row("ctx-share", "icons/share.svg", "Copy Song Info", false)
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                let label =
                                    format!("{} — {}", t_copy.title, t_copy.artist_line());
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(label));
                                this.close_context_menu(cx);
                                this.show_toast("Copied track info to clipboard", false, cx);
                            })),
                    )
                    .when(audio_cache::contains(&t_report.id), |d| {
                        let id = t_report.id.clone();
                        d.child(menu_row("ctx-uncache", "icons/trash.svg", "Remove from Cached Songs", false).on_click(cx.listener(
                            move |this, _ev, _win, cx| {
                                this.close_context_menu(cx);
                                audio_cache::remove(&id);
                                this.sync_cached(cx);
                            },
                        )))
                    })
                    // Report Wrong Audio
                    .child(
                        menu_row("ctx-report", "icons/music-notes.svg", "Report Wrong Audio", true)
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                this.close_context_menu(cx);
                                this.report_wrong_audio(t_report.clone(), cx);
                            })),
                    )
                    // Remove from active playlist if applicable
                    .when_some(rem_id, |d, item_id| {
                        d.child(div().h(px(1.0)).mx(px(8.0)).my(px(2.0)).bg(color(BORDER_SUBTLE)))
                            .child(
                                menu_row(
                                    "ctx-rem-pl",
                                    "icons/trash.svg",
                                    "Remove from Playlist",
                                    true,
                                )
                                .on_click(cx.listener(
                                    move |this, _ev, _win, cx| {
                                        this.close_context_menu(cx);
                                        this.remove_item_from_active_playlist(item_id.clone(), cx);
                                    },
                                )),
                            )
                    })
                    .with_animation(
                        ElementId::Name(format!("ctx-pop-{rev}").into()),
                        Animation::new(Duration::from_millis(140)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease).mt(px((1.0 - ease) * -6.0))
                        },
                    ),
            )
    }

    // ─── Floating Studio Player Dock (Sleek, Refined, Tactile) ──────────────────

    pub(super) fn render_player_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let track = self.current_track.clone();
        let dur_ms = track.as_ref().map(|t| t.duration_ms.max(1)).unwrap_or(1);
        let progress = (self.position_ms as f32 / dur_ms as f32).clamp(0.0, 1.0);
        let vol_ratio = if self.muted { 0.0 } else { self.volume };
        let is_liked = track
            .as_ref()
            .map(|t| self.liked_ids.contains(&t.id))
            .unwrap_or(false);
        let seek_active = self.seek_hover || self.seeking;
        let vol_active = self.vol_hover || self.dragging_volume;
        let queue_open = self.queue_open;
        let remote_name = self.remote_target_device_name();
        let connect_open = self.connect_picker_open;
        let has_other_devices = self.connect_devices.len() > 1;
        let track_key = track.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        // A new track slides in from the side; the same one never moves.
        let swap = |id: &str| {
            (
                ElementId::Name(format!("{id}-{track_key}").into()),
                Animation::new(Duration::from_millis(340)),
            )
        };
        let (cover_id, cover_anim) = swap("dock-cover");
        let (meta_id, meta_anim) = swap("dock-meta");

        div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(6.0))
            // Spotify-Connect style active remote playback banner ("Listening on <Device>")
            .when_some(remote_name, |d, rname| {
                d.child(
                    div()
                        .id("player-remote-banner")
                        .w_full()
                        .h(px(28.0))
                        .px(px(14.0))
                        .rounded(px(10.0))
                        .bg(color(BRAND_PRIMARY))
                        .hover(|s| s.bg(color(BRAND_HOVER)))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.toggle_connect_picker(cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    svg()
                                        .path("icons/devices.svg")
                                        .size(px(13.5))
                                        .text_color(color(ON_ACCENT)),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(ON_ACCENT))
                                        .child(format!("Listening on {rname}")),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(color(ON_ACCENT))
                                .opacity(0.9)
                                .child("Switch device"),
                        ),
                )
            })
            .child(
                div()
                    .h(px(80.0))
                    .w_full()
                    .pl(px(12.0))
                    .pr(px(14.0))
                    .rounded(px(14.0))
                    .bg(raised())
                    .shadow(vec![
                        make_shadow(0x111114, 0.06, 1.0, 5.0),
                        make_shadow(0x111114, 0.15, 10.0, 32.0),
                    ])
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    // Left: Cover + Compact Meta + Tucked Heart (never awkwardly floating far away!)
                    .child(
                        div()
                            .w(px(258.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .id("player-cover-btn")
                                    .rounded(px(9.0))
                                    .cursor_pointer()
                                    .shadow(vec![make_shadow(0x111114, 0.12, 2.0, 8.0)])
                                    .hover(|s| s.opacity(0.92))
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        if this.current_track.is_some() {
                                            this.set_lyrics_open(true, cx);
                                        }
                                    }))
                                    .child(self.render_cover(
                                        track.as_ref().and_then(|t| t.cover_url.as_deref()),
                                        56.0,
                                        9.0,
                                    ))
                                    .with_animation(cover_id, cover_anim, |el, t| {
                                        let ease = 1.0 - (1.0 - t).powi(4);
                                        el.opacity(ease).top(px((1.0 - ease) * 16.0))
                                    }),
                            )
                            .child(
                                div()
                                    .max_w(px(150.0))
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .w_full()
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(14.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child(
                                                track
                                                    .as_ref()
                                                    .map(|t| t.title.clone())
                                                    .unwrap_or_else(|| "Nothing playing".into()),
                                            ),
                                    )
                                    .child(if let Some(t) = &track {
                                        self.render_artist_links(
                                            "player-bar".into(),
                                            &t.artists,
                                            12.0,
                                            color(TEXT_MUTED),
                                            color(ACCENT_INK),
                                            cx,
                                        )
                                    } else {
                                        div()
                                            .w_full()
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(12.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Choose a track")
                                            .into_any_element()
                                    })
                                    .with_animation(meta_id, meta_anim, |el, t| {
                                        let ease = 1.0 - (1.0 - t).powi(4);
                                        el.opacity(ease).left(px((1.0 - ease) * 14.0))
                                    }),
                            )
                            .when_some(track.clone(), |d, t_like| {
                                d.child(
                                    div()
                                        .id("player-like")
                                        .size(px(30.0))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .hover(|s| s.bg(color(0xEAEAF2)))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                                            this.toggle_like(t_like.clone(), cx);
                                        }))
                                        .child(if is_liked && self.like_pop.as_ref() == Some(&track_key) {
                                            motion::pop_icon(
                                                format!("like-{track_key}"),
                                                "icons/heart.svg",
                                                15.5,
                                                color(BRAND_PRIMARY),
                                            )
                                            .into_any_element()
                                        } else {
                                            svg()
                                                .path(if is_liked {
                                                    "icons/heart.svg"
                                                } else {
                                                    "icons/heart-outline.svg"
                                                })
                                                .size(px(15.5))
                                                .text_color(if is_liked {
                                                    color(BRAND_PRIMARY)
                                                } else {
                                                    color(TEXT_MUTED)
                                                })
                                                .into_any_element()
                                        }),
                                )
                            }),
                    )
                    // Center: Sleek Circular Transport Controls + Whisper-Thin Seek Bar
                    .child(
                        div()
                            .flex_1()
                            .max_w(px(620.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(14.0))
                                    .child(
                                        div()
                                            .id("player-shuffle")
                                            .size(px(28.0))
                                            .rounded_full()
                                            .hover(|s| s.bg(color(0xEAEAF2)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.shuffle = !this.shuffle;
                                                if let Some(tid) = this.remote_target_id.clone() {
                                                    this.send_connect_command(
                                                        &tid,
                                                        "shuffle",
                                                        serde_json::json!({ "enabled": this.shuffle }),
                                                    );
                                                } else {
                                                    this.broadcast_connect_state();
                                                }
                                                cx.notify();
                                            }))
                                            .child(
                                                svg()
                                                    .path("icons/shuffle.svg")
                                                    .size(px(14.5))
                                                    .text_color(if self.shuffle {
                                                        color(BRAND_PRIMARY)
                                                    } else {
                                                        color(TEXT_MUTED)
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("player-prev")
                                            .size(px(30.0))
                                            .rounded_full()
                                            .hover(|s| s.bg(color(0xEAEAF2)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.play_prev(cx);
                                            }))
                                            .child(
                                                svg()
                                                    .path("icons/prev.svg")
                                                    .size(px(16.0))
                                                    .text_color(color(TEXT_PRIMARY)),
                                            ),
                                    )
                                    // Refined Circular Loom Peach Play/Pause Orb
                                    .child(
                                        div()
                                            .id("player-play-pause")
                                            .size(px(40.0))
                                            .rounded_full()
                                            .bg(color(BRAND_PRIMARY))
                                            .hover(|s| s.bg(color(BRAND_HOVER)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.toggle_play_pause(cx);
                                            }))
                                            .child(if self.audio_loading {
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .gap(px(3.0))
                                                    .children((0..3).map(|i| {
                                                        div()
                                                            .size(px(5.0))
                                                            .rounded_full()
                                                            .bg(color(ON_ACCENT))
                                                            .with_animation(
                                                                ElementId::Name(format!("load-dot-{i}").into()),
                                                                Animation::new(Duration::from_millis(900)).repeat(),
                                                                move |el, t| {
                                                                    let wave = ((t - i as f32 * 0.16)
                                                                        * std::f32::consts::TAU)
                                                                        .sin();
                                                                    el.opacity(0.65 + 0.35 * wave).top(px(-2.5 * wave))
                                                                },
                                                            )
                                                    }))
                                                    .into_any_element()
                                            } else {
                                                motion::pop_icon(
                                                    format!("play-{}", self.is_playing),
                                                    if self.is_playing {
                                                        "icons/pause.svg"
                                                    } else {
                                                        "icons/play.svg"
                                                    },
                                                    16.0,
                                                    color(ON_ACCENT),
                                                )
                                                .into_any_element()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("player-next")
                                            .size(px(30.0))
                                            .rounded_full()
                                            .hover(|s| s.bg(color(0xEAEAF2)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.play_next(cx);
                                            }))
                                            .child(
                                                svg()
                                                    .path("icons/next.svg")
                                                    .size(px(16.0))
                                                    .text_color(color(TEXT_PRIMARY)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("player-repeat")
                                            .size(px(28.0))
                                            .rounded_full()
                                            .hover(|s| s.bg(color(0xEAEAF2)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.repeat = !this.repeat;
                                                if let Some(tid) = this.remote_target_id.clone() {
                                                    this.send_connect_command(
                                                        &tid,
                                                        "repeat",
                                                        serde_json::json!({ "enabled": this.repeat }),
                                                    );
                                                } else {
                                                    this.broadcast_connect_state();
                                                }
                                                cx.notify();
                                            }))
                                            .child(
                                                svg()
                                                    .path("icons/repeat.svg")
                                                    .size(px(14.5))
                                                    .text_color(if self.repeat {
                                                        color(BRAND_PRIMARY)
                                                    } else {
                                                        color(TEXT_MUTED)
                                                    }),
                                            ),
                                    ),
                            )
                            // Sleek Whisper-Thin Seek Track (Thumb appears cleanly on hover/drag!)
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .w(px(42.0))
.flex_shrink_0()
.whitespace_nowrap()
                                            .text_size(px(12.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child(api::format_ms(self.position_ms)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .on_children_prepainted({
                                                let entity = cx.entity().clone();
                                                move |bounds_list, _win, cx| {
                                                    if let Some(b) = bounds_list.first().copied() {
                                                        entity.update(cx, |this, _| {
                                                            this.seek_bounds = Some(b);
                                                        });
                                                    }
                                                }
                                            })
                                            .child(
                                                div()
                                                    .id("player-seek-track")
                                                    .h(px(16.0))
                                                    .w_full()
                                                    .flex()
                                                    .items_center()
                                                    .cursor_pointer()
                                                    .on_hover(cx.listener(
                                                        |this, hovered, _win, cx| {
                                                            if this.seek_hover != *hovered {
                                                                this.seek_hover = *hovered;
                                                                cx.notify();
                                                            }
                                                        },
                                                    ))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(
                                                            |this,
                                                             ev: &MouseDownEvent,
                                                             _win,
                                                             cx| {
                                                                this.seeking = true;
                                                                this.seek_from_mouse_x(
                                                                    ev.position.x,
                                                                    cx,
                                                                );
                                                            },
                                                        ),
                                                    )
                                                    .child(
                                                        div()
                                                            .relative()
                                                            .w_full()
                                                            .child(self.render_live_thread(
                                                                "dock-thread",
                                                                progress,
                                                                color(BRAND_PRIMARY),
                                                                color(0xE2E2EA),
                                                            ))
                                                            .child(
                                                                div()
                                                                    .absolute()
                                                                    .left(gpui::relative(progress))
                                                                    .rounded_full()
                                                                    .bg(raised())
                                                                    .border_3()
                                                                    .border_color(color(BRAND_PRIMARY))
                                                                    .with_spring("seek-knob", motion::lively(if seek_active { 15.0 } else { 12.0 }), |el, d| {
                                                                        el.size(px(d)).top(px(6.0 - d / 2.0)).ml(px(-d / 2.0))
                                                                    }),
                                                            ),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(px(42.0))
.flex_shrink_0()
.whitespace_nowrap()
                                            .flex()
                                            .justify_end()
                                            .text_size(px(12.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child(
                                                if track
                                                    .as_ref()
                                                    .map(|t| t.duration_ms > 0)
                                                    .unwrap_or(false)
                                                {
                                                    api::format_ms(dur_ms)
                                                } else {
                                                    "—".to_string()
                                                },
                                            ),
                                    ),
                            ),
                    )
                    // Right: Clean Icon-Only Studio Toolbar (Lyrics • Queue • Volume • Expand)
                    .child(
                        div()
                            .w(px(258.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .gap(px(1.0))
                            // Windows-Tray Style Up-Arrow next to Lyrics Mic (Audio FX & Future Studio Tools!)
                            .child({
                                let fx_on = self.has_active_fx();
                                let open = self.tray_open;
                                div()
                                    .id("player-tray-toggle")
                                    .relative()
                                    .size(px(30.0))
                                    .rounded(px(9.0))
                                    .bg(if open {
                                        color(BRAND_TINT)
                                    } else {
                                        color_alpha(0x00000000)
                                    })
                                    .hover(|s| {
                                        s.bg(if open {
                                            color(BRAND_TINT)
                                        } else {
                                            color(0xEAEAF2)
                                        })
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.toggle_tray(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/sliders.svg")
                                            .size(px(14.0))
                                            .text_color(if open || fx_on {
                                                color(BRAND_PRIMARY)
                                            } else {
                                                color(TEXT_SECONDARY)
                                            }),
                                    )
                                    .when(fx_on, |d| {
                                        d.child(
                                            div()
                                                .absolute()
                                                .top(px(4.0))
                                                .right(px(4.0))
                                                .size(px(6.0))
                                                .rounded_full()
                                                .bg(color(BRAND_PRIMARY)),
                                        )
                                    })
                            })
                            .child(
                                div()
                                    .id("player-lyrics-toggle")
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .hover(|s| s.bg(color(0xEAEAF2)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        if this.current_track.is_some() {
                                            this.set_lyrics_open(true, cx);
                                        }
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/lyrics.svg")
                                            .size(px(16.0))
                                            .text_color(color(TEXT_SECONDARY)),
                                    ),
                            )
                            .child(
                                div()
                                    .id("player-queue-toggle")
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .bg(if queue_open {
                                        color(BRAND_TINT)
                                    } else {
                                        color_alpha(0x00000000)
                                    })
                                    .hover(|s| {
                                        s.bg(if queue_open {
                                            color(BRAND_TINT)
                                        } else {
                                            color(0xEAEAF2)
                                        })
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.toggle_queue(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/queue.svg")
                                            .size(px(16.5))
                                            .text_color(if queue_open {
                                                color(BRAND_PRIMARY)
                                            } else {
                                                color(TEXT_SECONDARY)
                                            }),
                                    ),
                            )
                            // Loom Connect Device Picker Button (Spotify-Connect style!)
                            .child({
                                let is_remote = self.remote_target_id.is_some();
                                div()
                                    .id("player-connect-toggle")
                                    .relative()
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .bg(if connect_open || is_remote {
                                        color(BRAND_TINT)
                                    } else {
                                        color_alpha(0x00000000)
                                    })
                                    .hover(|s| {
                                        s.bg(if connect_open || is_remote {
                                            color(BRAND_TINT)
                                        } else {
                                            color(0xEAEAF2)
                                        })
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.toggle_connect_picker(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/devices.svg")
                                            .size(px(16.0))
                                            .text_color(if connect_open || is_remote {
                                                color(BRAND_PRIMARY)
                                            } else {
                                                color(TEXT_SECONDARY)
                                            }),
                                    )
                                    .when(is_remote || has_other_devices, |d| {
                                        d.child(
                                            div()
                                                .absolute()
                                                .top(px(4.0))
                                                .right(px(4.0))
                                                .size(px(6.0))
                                                .rounded_full()
                                                .bg(if is_remote {
                                                    color(BRAND_PRIMARY)
                                                } else {
                                                    color(SUCCESS)
                                                }),
                                        )
                                    })
                            })
                            .child(
                                div()
                                    .id("player-mute-btn")
                                    .on_scroll(cx.listener(|this, ev: &gpui::ScrollEvent, _win, cx| {
                                        this.volume_from_scroll(ev, cx);
                                    }))
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .hover(|s| s.bg(color(0xEAEAF2)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.toggle_mute(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path(if vol_ratio <= 0.005 {
                                                "icons/volume-mute.svg"
                                            } else {
                                                "icons/volume.svg"
                                            })
                                            .size(px(16.0))
                                            .text_color(color(TEXT_SECONDARY)),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(62.0))
                                    .mr(px(4.0))
                                    .on_children_prepainted({
                                        let entity = cx.entity().clone();
                                        move |bounds_list, _win, cx| {
                                            if let Some(b) = bounds_list.first().copied() {
                                                entity.update(cx, |this, _| {
                                                    this.volume_bounds = Some(b);
                                                });
                                            }
                                        }
                                    })
                                    .child(
                                        div()
                                            .id("player-vol-track")
                                            .on_scroll(cx.listener(|this, ev: &gpui::ScrollEvent, _win, cx| {
                                                this.volume_from_scroll(ev, cx);
                                            }))
                                            .h(px(28.0))
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .on_hover(cx.listener(|this, hovered, _win, cx| {
                                                if this.vol_hover != *hovered {
                                                    this.vol_hover = *hovered;
                                                    cx.notify();
                                                }
                                            }))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(
                                                    |this, ev: &MouseDownEvent, _win, cx| {
                                                        this.dragging_volume = true;
                                                        this.volume_from_mouse_x(
                                                            ev.position.x,
                                                            cx,
                                                        );
                                                    },
                                                ),
                                            )
                                            .child(
                                                        div()
                                                            .relative()
                                                            .w_full()
                                                            .rounded_full()
                                                            .bg(color(0xE2E2EA))
                                                            .child(
                                                                div()
                                                                    .h_full()
                                                                    .rounded_full()
                                                                    .bg(color(BRAND_PRIMARY))
                                                                    .with_spring("vol-fill", motion::tight(vol_ratio), |el, v| {
                                                                        el.w(gpui::relative(v.clamp(0.0, 1.0)))
                                                                    }),
                                                            )
                                                            .child(
                                                                div()
                                                                    .absolute()
                                                                    .inset_0()
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .rounded_full()
                                                                            .bg(color(BRAND_PRIMARY))
                                                                            .shadow(vec![make_shadow(BRAND_PRIMARY, 0.32, 1.0, 4.0)])
                                                                            .with_spring(
                                                                                "vol-knob",
                                                                                motion::lively(if vol_active { 11.0 } else { 0.0 }),
                                                                                |el, d| {
                                                                                    let d = d.max(0.0);
                                                                                    el.size(px(d)).top(px(2.5 - d / 2.0)).ml(px(-d / 2.0))
                                                                                },
                                                                            ),
                                                                    )
                                                                    .with_spring("vol-knob-at", motion::tight(vol_ratio), |el, v| {
                                                                        el.left(gpui::relative(v.clamp(0.0, 1.0)))
                                                                    }),
                                                            )
                                                            .with_spring(
                                                                "vol-height",
                                                                motion::lively(if vol_active { 5.0 } else { 3.5 }),
                                                                |el, h| el.h(px(h)),
                                                            ),
                                                    ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("player-expand-btn")
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .hover(|s| s.bg(color(0xEAEAF2)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, win, cx| {
                                        if !win.is_fullscreen() {
                                            win.toggle_fullscreen();
                                        }
                                        this.set_lyrics_open(true, cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/expand.svg")
                                            .size(px(15.5))
                                            .text_color(color(TEXT_SECONDARY)),
                                    ),
                            ),
                    ),
            )
    }

    pub(super) fn render_connect_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rev = self.connect_picker_rev;
        let my_id = self.my_connect_device_id().map(String::from);
        let my_name = self.my_connect_device_name();
        let active_id = self.remote_target_id.clone().or_else(|| my_id.clone());
        let other_devices: Vec<ApiConnectDevice> = self
            .connect_devices
            .iter()
            .filter(|d| my_id.as_deref() != Some(d.device_id.as_str()))
            .cloned()
            .collect();
        let this_is_active = self.remote_target_id.is_none();

        div()
            .id("connect-popover-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _win, cx| {
                    this.connect_picker_open = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("connect-popover-card")
                    .absolute()
                    .right(px(20.0))
                    .bottom(px(112.0))
                    .w(px(312.0))
                    .p(px(16.0))
                    .rounded(px(14.0))
                    .bg(color(BG_WHITE))
                    .border_1()
                    .border_color(color(BORDER_DEFAULT))
                    .shadow(vec![make_shadow(0x111114, 0.22, 12.0, 32.0)])
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    // Header
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        svg()
                                            .path("icons/devices.svg")
                                            .size(px(16.0))
                                            .text_color(color(BRAND_PRIMARY)),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_DISPLAY)
                                            .text_size(px(15.5))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Connect to a device"),
                                    ),
                            )
                            .child(
                                div()
                                    .size(px(8.0))
                                    .rounded_full()
                                    .bg(if self.connect_online {
                                        color(SUCCESS)
                                    } else {
                                        color(TEXT_MUTED)
                                    }),
                            ),
                    )
                    // Current Device (This PC)
                    .child({
                        let mid = my_id.clone().unwrap_or_default();
                        div()
                            .id("connect-pick-self")
                            .p(px(11.0))
                            .rounded(px(10.0))
                            .bg(if this_is_active {
                                color(BRAND_TINT)
                            } else {
                                color(BG_ALABASTER)
                            })
                            .border_1()
                            .border_color(if this_is_active {
                                color(BRAND_PRIMARY)
                            } else {
                                color(BORDER_SUBTLE)
                            })
                            .hover(|s| {
                                if this_is_active {
                                    s
                                } else {
                                    s.bg(color(BG_SUBTLE))
                                }
                            })
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                if !mid.is_empty() {
                                    this.select_connect_device(mid.clone(), cx);
                                }
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .size(px(34.0))
                                            .flex_shrink_0()
                                            .rounded(px(9.0))
                                            .bg(if this_is_active {
                                                color(BRAND_PRIMARY)
                                            } else {
                                                color(BG_SUBTLE)
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                svg()
                                                    .path("icons/devices.svg")
                                                    .size(px(16.0))
                                                    .text_color(if this_is_active {
                                                        color(TEXT_ON_BRAND)
                                                    } else {
                                                        color(TEXT_SECONDARY)
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.0))
                                            .child(
                                                div()
                                                    .whitespace_nowrap()
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .text_size(px(13.0))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(if this_is_active {
                                                        color(BRAND_PRIMARY)
                                                    } else {
                                                        color(TEXT_PRIMARY)
                                                    })
                                                    .child("This computer"),
                                            )
                                            .child(
                                                div()
                                                    .whitespace_nowrap()
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .text_size(px(11.0))
                                                    .text_color(color(TEXT_MUTED))
                                                    .child(my_name),
                                            ),
                                    ),
                            )
                            .when(this_is_active, |d| {
                                d.child(
                                    svg()
                                        .path("icons/check.svg")
                                        .size(px(14.0))
                                        .text_color(color(BRAND_PRIMARY)),
                                )
                            })
                    })
                    // Other Online Devices
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_MUTED))
                            .child("Select another device"),
                    )
                    .child(if other_devices.is_empty() {
                        div()
                            .p(px(12.0))
                            .rounded(px(12.0))
                            .bg(color(BG_ALABASTER))
                            .text_size(px(12.0))
                            .text_color(color(TEXT_MUTED))
                            .child("Open Loom on your phone or another PC to stream & control it from here.")
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .children(other_devices.into_iter().enumerate().map(|(i, dev)| {
                                let is_selected =
                                    active_id.as_deref() == Some(dev.device_id.as_str());
                                let dev_id = dev.device_id.clone();
                                div()
                                    .id(ElementId::Name(format!("connect-pick-{i}").into()))
                                    .p(px(10.0))
                                    .rounded(px(12.0))
                                    .bg(if is_selected {
                                        color(BRAND_TINT)
                                    } else {
                                        color(BG_ALABASTER)
                                    })
                                    .border_1()
                                    .border_color(if is_selected {
                                        color(BRAND_PRIMARY)
                                    } else {
                                        color(BORDER_SUBTLE)
                                    })
                                    .hover(|s| {
                                        if is_selected {
                                            s
                                        } else {
                                            s.bg(color(BG_SUBTLE))
                                        }
                                    })
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(10.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                                        this.select_connect_device(dev_id.clone(), cx);
                                    }))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(
                                                div()
                                                    .size(px(32.0))
                                                    .flex_shrink_0()
                                                    .rounded(px(9.0))
                                                    .bg(if is_selected {
                                                        color(BRAND_PRIMARY)
                                                    } else {
                                                        color(BG_SUBTLE)
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        svg()
                                                            .path("icons/devices.svg")
                                                            .size(px(15.0))
                                                            .text_color(if is_selected {
                                                                color(TEXT_ON_BRAND)
                                                            } else {
                                                                color(TEXT_SECONDARY)
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(1.0))
                                                    .child(
                                                        div()
                                                            .whitespace_nowrap()
                                                            .overflow_hidden()
                                                            .text_ellipsis()
                                                            .text_size(px(13.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(if is_selected {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color(TEXT_PRIMARY)
                                                            })
                                                            .child(dev.device_name),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.0))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child(dev.device_type),
                                                    ),
                                            ),
                                    )
                                    .when(is_selected, |d| {
                                        d.child(
                                            svg()
                                                .path("icons/check.svg")
                                                .size(px(14.0))
                                                .text_color(color(BRAND_PRIMARY)),
                                        )
                                    })
                            }))
                            .into_any_element()
                    })
                    .with_animation(
                        ElementId::Name(format!("connect-pop-{rev}").into()),
                        Animation::new(Duration::from_millis(160)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease).mb(px((1.0 - ease) * -8.0))
                        },
                    ),
            )
    }
}
