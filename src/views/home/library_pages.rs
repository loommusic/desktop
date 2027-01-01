use super::*;
use crate::theme::accent_washed_rgb;
use crate::theme::{ACCENT_INK, current_accent_rgb};

impl HomeView {
    // ─── Page 3: Full-Width Library Gallery (2×2 Playlist Mosaics + Filters!) ───

    pub(super) fn render_library_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let (_cols, card_w) = self.responsive_card_size(176.0, 224.0, 20.0);
        let filters: [(LibraryFilter, &str); 4] = [
            (LibraryFilter::All, "All"),
            (LibraryFilter::Playlists, "Playlists"),
            (LibraryFilter::Liked, "Liked Songs"),
            (LibraryFilter::Recent, "Recent"),
        ];
        let lib_rev = self.library_anim_rev;
        let show_liked = matches!(self.library_filter, LibraryFilter::All | LibraryFilter::Liked);
        let show_playlists = matches!(
            self.library_filter,
            LibraryFilter::All | LibraryFilter::Playlists
        );
        let show_recent = matches!(self.library_filter, LibraryFilter::Recent);
        let recent_q = self.recent_tracks.clone();

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(14.0))
                    .child(self.render_page_title("Your", "library"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            // Grid / List Toggle (Spring Animated!)
                            .child(
                                div()
                                    .relative()
                                    .h(px(36.0))
                                    .p(px(3.0))
                                    .rounded(px(10.0))
                                    .bg(color(BG_SUBTLE))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .child(
                                        div()
                                            .absolute()
                                            .top(px(3.0))
                                            .left(px(3.0))
                                            .size(px(30.0))
                                            .rounded(px(8.0))
                                            .bg(color(BG_WHITE))
                                            .shadow(vec![make_shadow(0x111114, 0.07, 1.0, 4.0)])
                                            .with_spring(
                                                "lib-view-pill",
                                                SpringAnimation::new(SpringConfig::new(
                                                    440.0, 30.0, 1.0,
                                                ))
                                                .to(if self.library_grid_mode {
                                                    0.0
                                                } else {
                                                    30.0
                                                }),
                                                |el, x| el.left(px(3.0 + x)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("lib-mode-grid")
                                            .relative()
                                            .size(px(30.0))
                                            .rounded(px(8.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                if !this.library_grid_mode {
                                                    this.library_grid_mode = true;
                                                    this.library_anim_rev =
                                                        this.library_anim_rev.wrapping_add(1);
                                                    cx.notify();
                                                }
                                            }))
                                            .child(svg().path("icons/grid.svg").size(px(14.0)).text_color(
                                                if self.library_grid_mode {
                                                    color(TEXT_PRIMARY)
                                                } else {
                                                    color(TEXT_MUTED)
                                                },
                                            )),
                                    )
                                    .child(
                                        div()
                                            .id("lib-mode-list")
                                            .relative()
                                            .size(px(30.0))
                                            .rounded(px(8.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                if this.library_grid_mode {
                                                    this.library_grid_mode = false;
                                                    this.library_anim_rev =
                                                        this.library_anim_rev.wrapping_add(1);
                                                    cx.notify();
                                                }
                                            }))
                                            .child(svg().path("icons/list.svg").size(px(14.0)).text_color(
                                                if !self.library_grid_mode {
                                                    color(TEXT_PRIMARY)
                                                } else {
                                                    color(TEXT_MUTED)
                                                },
                                            )),
                                    ),
                            )
                            .when(!self.liked_tracks.is_empty(), |d| {
                                d.child(
                                    self.render_icon_btn("lib-shuffle-btn", "icons/shuffle.svg", "Shuffle liked songs")
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.play_shuffled(this.liked_tracks.clone(), cx);
                                    })),
                                )
                            })
                            .child(
                                self.render_secondary_btn(
                                    "lib-import-btn",
                                    "Import",
                                    Some("icons/import.svg"),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.navigate(Page::Import, cx);
                                })),
                            )
                            .child(
                                self.render_primary_btn(
                                    "lib-new-pl-btn",
                                    if self.show_new_playlist {
                                        "Cancel"
                                    } else {
                                        "New playlist"
                                    },
                                    Some(if self.show_new_playlist { "icons/x.svg" } else { "icons/plus.svg" }),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.show_new_playlist = !this.show_new_playlist;
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(div().flex().flex_row().gap(px(4.0)).children(filters.into_iter().map(|(f, label)| {
                self.render_chip(format!("lib-f-{label}"), label, self.library_filter == f)
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        if this.library_filter != f {
                            this.library_filter = f;
                            this.library_anim_rev = this.library_anim_rev.wrapping_add(1);
                            cx.notify();
                        }
                    }))
            })))
            .when(self.show_new_playlist, |d| {
                d.child(
                    div()
                        .p(px(14.0))
                        .rounded(px(16.0))
                        .bg(color(BG_ALABASTER))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _win, cx| {
                            if ev.keystroke.key == "enter" {
                                this.create_playlist(cx);
                            }
                        }))
                        .child(div().flex_1().child(self.new_playlist_input.clone()))
                        .child(
                            self.render_primary_btn(
                                "lib-create-pl-submit",
                                if self.creating_playlist {
                                    "Creating..."
                                } else {
                                    "Create"
                                },
                                None,
                            )
                            .h(px(44.0))
                            .px(px(20.0))
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.create_playlist(cx);
                            })),
                        ),
                )
            })
            // Body: Smoothly Animated Transition between All / Playlists / Liked / Recent & Grid / List!
            .child(
                div()
                    .w_full()
                    .child(if show_recent {
                if self.recent_tracks.is_empty() {
                    div()
                        .p(px(28.0))
                        .rounded(px(16.0))
                        .bg(color(BG_ALABASTER))
                        .text_size(px(13.5))
                        .text_color(color(TEXT_MUTED))
                        .child("No recent listening history yet.")
                        .into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .children(self.recent_tracks.iter().enumerate().map(|(i, t)| {
                            self.render_track_row(
                                "lib-recent",
                                i,
                                t.clone(),
                                recent_q.clone(),
                                None,
                                cx,
                            )
                        }))
                        .into_any_element()
                }
            } else if self.library_grid_mode && self.library_filter == LibraryFilter::All {
                self.render_library_overview(card_w, cx).into_any_element()
            } else if self.library_grid_mode {
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(20.0))
                    // Liked Songs 1:1 Square Tile
                    .when(show_liked, |d| {
                        d.child(
                            div()
                                .id("lib-card-liked")
                                .w(px(card_w))
                                .flex()
                                .flex_col()
                                .gap(px(10.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.92))
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.navigate(Page::LikedSongs, cx);
                                }))
                                .child(
                                    div()
                                        .rounded(px(12.0))
                                        .shadow(vec![make_shadow(BRAND_PRIMARY, 0.22, 6.0, 20.0)])
                                        .child(self.render_liked_art(card_w, 12.0)),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .w_full()
                                                .whitespace_nowrap()
                                                .overflow_hidden()
                                                .text_ellipsis()
                                                .text_size(px(14.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child("Liked Songs"),
                                        )
                                        .child(
                                            div()
                                                .whitespace_nowrap()
                                                .text_size(px(12.0))
                                                .text_color(color(TEXT_MUTED))
                                                .child(format!(
                                                    "{} track{}",
                                                    self.liked_tracks.len(),
                                                    if self.liked_tracks.len() == 1 {
                                                        ""
                                                    } else {
                                                        "s"
                                                    }
                                                )),
                                        ),
                                ),
                        )
                    })
                    // User Playlists 1:1 Square Tiles with 2×2 Mosaics & Grain Fallback
                    .when(show_playlists, |d| {
                        d.children(self.playlists.iter().enumerate().map(|(i, pl)| {
                            let pid = pl.id.clone();
                            let pname = pl.name.clone();
                            let vis = if pl.is_public { "Public" } else { "Private" };
                            let sub = match self.playlist_counts.get(&pl.id).copied() {
                                Some(c) => format!(
                                    "{c} track{} • {vis}",
                                    if c == 1 { "" } else { "s" }
                                ),
                                None => format!("Playlist • {vis}"),
                            };
                            div()
                                .id(ElementId::Name(format!("lib-pl-{i}").into()))
                                .w(px(card_w))
                                .flex()
                                .flex_col()
                                .gap(px(10.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.92))
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.open_playlist(pid.clone(), cx);
                                }))
                                .child(
                                    div()
                                        .rounded(px(12.0))
                                        .shadow(vec![make_shadow(0x111114, 0.09, 5.0, 16.0)])
                                        .child(self.render_playlist_art(pl, card_w, 12.0)),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .w_full()
                                                .whitespace_nowrap()
                                                .overflow_hidden()
                                                .text_ellipsis()
                                                .text_size(px(14.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child(pname),
                                        )
                                        .child(
                                            div()
                                                .whitespace_nowrap()
                                                .text_size(px(12.0))
                                                .text_color(color(TEXT_MUTED))
                                                .child(sub),
                                        ),
                                )
                        }))
                    })
                    .into_any_element()
            } else {
                // Clean List View Mode
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .when(show_liked, |d| {
                        d.child(
                            div()
                                .id("lib-list-liked")
                                .h(px(64.0))
                                .px(px(12.0))
                                .rounded(px(12.0))
                                .hover(|s| s.bg(color(BG_ALABASTER)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(14.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.navigate(Page::LikedSongs, cx);
                                }))
                                .child(self.render_liked_art(46.0, 8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child("Liked Songs"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(color(TEXT_MUTED))
                                        .child(format!("{} tracks", self.liked_tracks.len())),
                                ),
                        )
                    })
                    .when(self.library_filter == LibraryFilter::All, |d| {
                        d.child(
                            div()
                                .id("lib-list-cached")
                                .h(px(64.0))
                                .px(px(12.0))
                                .rounded(px(12.0))
                                .hover(|s| s.bg(color(BG_ALABASTER)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(14.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.navigate(Page::CachedSongs, cx);
                                }))
                                .child(self.render_cached_art(46.0, 8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child("Cached Songs"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(color(TEXT_MUTED))
                                        .child(format!("{} tracks", self.cached_tracks.len())),
                                ),
                        )
                    })
                    .when(show_playlists, |d| {
                        d.children(self.playlists.iter().enumerate().map(|(i, pl)| {
                            let pid = pl.id.clone();
                            let pname = pl.name.clone();
                            let count = self.playlist_counts.get(&pl.id).copied().unwrap_or(0);
                            div()
                                .id(ElementId::Name(format!("lib-list-pl-{i}").into()))
                                .h(px(64.0))
                                .px(px(12.0))
                                .rounded(px(12.0))
                                .hover(|s| s.bg(color(BG_ALABASTER)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(14.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.open_playlist(pid.clone(), cx);
                                }))
                                .child(self.render_playlist_art(pl, 46.0, 10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child(pname),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(color(TEXT_MUTED))
                                        .child(format!(
                                            "{count} track{}",
                                            if count == 1 { "" } else { "s" }
                                        )),
                                )
                        }))
                    })
                    .into_any_element()
            })
                    .with_animation(
                        ElementId::Name(format!("lib-body-{lib_rev}").into()),
                        Animation::new(Duration::from_millis(190)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease).pt(px((1.0 - ease) * 8.0))
                        },
                    ),
            )
    }

    /// Two large cards, the other playlists, then recent listening.
    fn render_library_overview(&self, card_w: f32, cx: &mut Context<Self>) -> gpui::Div {
        let art = 200.0;
        let count = |n: usize| format!("{n} track{}", if n == 1 { "" } else { "s" });
        let card = |id: &'static str, art_el: gpui::AnyElement, title: String, sub: String| {
            div()
                .id(id)
                .flex_1()
                .min_w_0()
                .h(px(art))
                .rounded(px(14.0))
                .flex()
                .flex_row()
                .cursor_pointer()
                .hover(|s| s.opacity(0.94))
                .child(art_el)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .p(px(22.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .w_full()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(28.0))
                                .line_height(px(32.0))
                                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child(title),
                        )
                        .child(
                            div()
                                .mt(px(4.0))
                                .text_size(px(13.5))
                                .line_height(px(19.0))
                                .text_color(color(TEXT_SECONDARY))
                                .child(sub),
                        ),
                )
        };
        let half = self.recent_tracks.len().min(10).div_ceil(2);

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(36.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(18.0))
                    .child(
                        card(
                            "lib-feature-liked",
                            self.render_liked_art(art, 14.0).into_any_element(),
                            "Liked Songs".into(),
                            if self.liked_tracks.is_empty() {
                                "Nothing here yet. Tap the heart on any track to keep it.".into()
                            } else {
                                count(self.liked_tracks.len())
                            },
                        )
                        .bg(color(BRAND_TINT))
                        .on_click(cx.listener(|this, _ev, _win, cx| this.navigate(Page::LikedSongs, cx))),
                    )
                    .child(
                        card(
                            "lib-feature-cached",
                            self.render_cached_art(art, 14.0).into_any_element(),
                            "Cached Songs".into(),
                            if self.cached_tracks.is_empty() {
                                "Songs you play are kept here and start at once.".into()
                            } else {
                                format!("{}, ready offline", count(self.cached_tracks.len()))
                            },
                        )
                        .bg(color(BG_ALABASTER))
                        .on_click(cx.listener(|this, _ev, _win, cx| this.navigate(Page::CachedSongs, cx))),
                    ),
            )
            .when(!self.playlists.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(self.render_section_heading("All", "playlists"))
                        .child(div().flex().flex_row().flex_wrap().gap(px(20.0)).children(
                            self.playlists.iter().enumerate().map(|(i, pl)| {
                                let pid = pl.id.clone();
                                let sub = match self.playlist_counts.get(&pl.id) {
                                    Some(c) => count(*c),
                                    None => "Playlist".into(),
                                };
                                self.render_shelf_card(
                                    format!("lib-all-pl-{i}"),
                                    self.render_playlist_art(pl, card_w, 12.0),
                                    pl.name.clone(),
                                    sub,
                                    card_w,
                                    shell::CardPlay::None,
                                    cx,
                                )
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.open_playlist(pid.clone(), cx);
                                }))
                            }),
                        )),
                )
            })
            .when(half > 0, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(self.render_section_heading("Recently", "played"))
                        .child(
                            div()
                                .p(px(8.0))
                                .rounded(px(14.0))
                                .bg(color(BG_ALABASTER))
                                .flex()
                                .flex_row()
                                .gap(px(8.0))
                                .children((0..2).map(|c| {
                                    div().flex_1().min_w_0().flex().flex_col().gap(px(2.0)).children(
                                        self.recent_tracks
                                            .iter()
                                            .take(10)
                                            .enumerate()
                                            .skip(c * half)
                                            .take(half)
                                            .map(|(i, t)| {
                                                self.render_compact_track_cell(
                                                    "lib-recent-cell",
                                                    i,
                                                    t.clone(),
                                                    self.recent_tracks.clone(),
                                                    None,
                                                    cx,
                                                )
                                            }),
                                    )
                                })),
                        ),
                )
            })
    }

    /// Header shared by playlists and liked songs: cover ringed in the panel colour over the band.
    pub(super) fn render_collection_header(&self, art: gpui::Div, stops: [u32; 4], title: String, meta: gpui::AnyElement) -> gpui::Div {
        div().relative().w_full().child(self.render_woven_band(stops)).child(
            div()
                .relative()
                .px(px(self.page_pad_x()))
                .pt(px(76.0))
                .flex()
                .flex_row()
                .items_end()
                .gap(px(22.0))
                .child(
                    div()
                        .flex_shrink_0()
                        .p(px(5.0))
                        .rounded(px(16.0))
                        .bg(color(BG_WHITE))
                        .shadow(vec![make_shadow(0x111114, 0.20, 12.0, 32.0)])
                        .child(art),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pb(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w_full()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(if title.chars().count() > 18 { 44.0 } else { 68.0 }))
                                .line_height(px(76.0))
                                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child(title),
                        )
                        .child(meta),
                ),
        )
    }

    /// Search field that filters the open playlist.
    fn render_playlist_filter(&self) -> gpui::Div {
        div()
            .w(px(240.0))
            .h(px(40.0))
            .px(px(12.0))
            .rounded(px(10.0))
            .bg(color(BG_SUBTLE))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(svg().path("icons/search.svg").size(px(15.0)).text_color(color(TEXT_MUTED)))
            .child(div().flex_1().min_w_0().child(self.playlist_search_input.clone()))
    }

    // ─── Page 4: Liked Songs Dedicated Page (Full-Width Responsive!) ────────────

    pub(super) fn render_liked_songs_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.liked_tracks.len();
        let rows = self.liked_tracks.iter().cloned().map(|t| (t, None)).collect();
        let actions = div()
            .flex()
            .flex_row()
            .gap(px(8.0))
            .child(
                self.render_primary_btn("liked-play-all", "Play all", Some("icons/play.svg"))
                    .on_click(cx.listener(|this, _ev, _win, cx| {
                        if let Some(first) = this.liked_tracks.first().cloned() {
                            this.shuffle = false;
                            this.play_from(Some("liked".into()), first, this.liked_tracks.clone(), cx);
                        }
                    })),
            )
            .child(
                self.render_icon_btn("liked-shuffle-all", "icons/shuffle.svg", "Shuffle")
                    .on_click(cx.listener(|this, _ev, _win, cx| {
                        this.play_shuffled(this.liked_tracks.clone(), cx);
                        this.mixing.source = Some("liked".into());
                    })),
            )
            .child(self.render_mix_toggle("liked".into())(cx))
            .when(n > 2, |d| d.child(self.render_sort_button("liked".into(), cx)));
        let moved = !self.mixing.settings.liked_order.is_empty();
        let meta = div()
            .flex()
            .flex_row()
            .text_size(px(14.0))
            .text_color(color(TEXT_SECONDARY))
            .child(format!("{n} saved track{}{}", if n == 1 { "" } else { "s" }, if moved { ", in your own order." } else { "" }))
            .when(moved, |d| {
                d.child(
                    div()
                        .id("liked-newest")
                        .ml(px(5.0))
                        .cursor_pointer()
                        .underline()
                        .hover(|s| s.text_color(color(ACCENT_INK)))
                        .on_click(cx.listener(|this, _ev, _win, cx| this.newest_liked_first(cx)))
                        .child("Newest first"),
                )
            })
            .into_any_element();
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(self.render_collection_header(
                self.render_liked_art(196.0, 12.0),
                [current_accent_rgb(); 4],
                "Liked Songs".into(),
                meta,
            ))
            .child(self.render_collection_body(
                "liked",
                actions,
                rows,
                "Right-click any track or tap the heart in the player to save it here.",
                cx,
            ))
    }

    pub(super) fn render_cached_songs_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.cached_tracks.len();
        let rows = self.cached_tracks.iter().cloned().map(|t| (t, None)).collect();
        let actions = div()
            .flex()
            .flex_row()
            .gap(px(8.0))
            .child(
                self.render_primary_btn("cached-play-all", "Play all", Some("icons/play.svg"))
                    .on_click(cx.listener(|this, _ev, _win, cx| {
                        if let Some(first) = this.cached_tracks.first().cloned() {
                            this.shuffle = false;
                            this.play_track(first, Some(this.cached_tracks.clone()), cx);
                        }
                    })),
            )
            .child(
                self.render_icon_btn("cached-shuffle-all", "icons/shuffle.svg", "Shuffle")
                    .on_click(cx.listener(|this, _ev, _win, cx| {
                        this.play_shuffled(this.cached_tracks.clone(), cx);
                    })),
            );
        let meta = div()
            .text_size(px(14.0))
            .text_color(color(TEXT_SECONDARY))
            .child(format!(
                "{n} track{} on this computer, {}. They start at once, even offline.",
                if n == 1 { "" } else { "s" },
                audio_cache::format_size(self.cached_bytes)
            ))
            .into_any_element();
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(self.render_collection_header(
                self.render_cached_art(196.0, 12.0),
                [accent_washed_rgb(); 4],
                "Cached Songs".into(),
                meta,
            ))
            .child(self.render_collection_body(
                "cached",
                actions,
                rows,
                "Songs you play are kept here, and start at once the next time.",
                cx,
            ))
    }

    /// Actions, filter field and the track list on its soft grey block.
    pub(super) fn render_collection_body(
        &self,
        id: &'static str,
        actions: gpui::Div,
        rows: Vec<(ApiTrack, Option<String>)>,
        empty: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let query = self.playlist_search_input.read(cx).value().trim().to_string();
        let needle = query.to_lowercase();
        let had_rows = !rows.is_empty();
        let shown: Vec<_> = rows
            .into_iter()
            .enumerate()
            .filter(|(_, (t, _))| {
                needle.is_empty()
                    || t.title.to_lowercase().contains(&needle)
                    || t.artists.iter().any(|a| a.to_lowercase().contains(&needle))
                    || t.album.as_deref().is_some_and(|a| a.to_lowercase().contains(&needle))
            })
            .collect();
        let owner = self.mix_source_of(id).filter(|_| had_rows);
        let source = owner.clone().filter(|s| self.mixing.settings.source(s).on);
        // Songs are moved among all the others, not among a few found ones.
        let movable = owner.as_ref().filter(|_| needle.is_empty());
        let (count, linked) = (shown.len(), source.is_some());
        let spot = movable.and_then(|_| self.drag_spot(cx));
        // Transitions only make sense between songs that do follow each other.
        let links = source.as_ref().filter(|_| needle.is_empty());
        let after: Vec<Option<ApiTrack>> = match links {
            Some(_) => shown.iter().skip(1).map(|(_, (t, _))| Some(t.clone())).chain([None]).collect(),
            None => vec![None; shown.len()],
        };
        div()
            .px(px(self.page_pad_x()))
            .pt(px(22.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(actions)
                    .when(had_rows, |d| d.child(self.render_playlist_filter())),
            )
            .when_some(source.as_ref(), |d, s| d.child(self.render_mix_strip(s, cx)))
            .children(owner.as_ref().and_then(|s| self.render_sort_strip(s, cx)))
            .child(if shown.is_empty() {
                div()
                    .p(px(28.0))
                    .rounded(px(14.0))
                    .bg(color(BG_ALABASTER))
                    .text_size(px(14.0))
                    .text_color(color(TEXT_SECONDARY))
                    .child(if had_rows {
                        format!("No track matches “{query}”.")
                    } else {
                        empty.to_string()
                    })
            } else {
                div()
                    .p(px(6.0))
                    .rounded(px(14.0))
                    .bg(color(BG_ALABASTER))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .when(movable.is_some(), |d| {
                        d.on_drag_move(cx.listener(move |this, ev, _win, cx| this.drag_over_list(ev, count, linked, cx)))
                            .on_drop(cx.listener(|this, song, _win, cx| this.drop_song(song, cx)))
                    })
                    .children(
                        shown
                            .into_iter()
                            .enumerate()
                            .zip(after)
                            .map(|((rank, (i, (t, item))), next)| {
                                let link = links
                                    .zip(next)
                                    .map(|(s, next)| self.render_mix_link(s, i, &t, &next, cx));
                                let dragged = movable.map(|s| self.dragged_song(s, i, &t));
                                let row = self
                                    .render_track_row(id, i, t, Vec::new(), item, cx)
                                    .when_some(dragged, |row, song| row.on_drag(song, Self::drag_card))
                                    .when(spot.is_some_and(|(from, _)| from == i), |row| row.opacity(0.35));
                                // Where the dragged song would land, unless it is where it was.
                                let line = spot.filter(|(from, to)| *to != *from && *to != from + 1).and_then(|(_, to)| {
                                    let line = div().absolute().left(px(8.0)).right(px(8.0)).h(px(3.0)).rounded_full().bg(color(BRAND_PRIMARY));
                                    match to {
                                        _ if to == i => Some(line.top(px(-2.5))),
                                        _ if to == count && i + 1 == count => Some(line.bottom(px(-2.5))),
                                        _ => None,
                                    }
                                });
                                let cell = div().relative().flex().flex_col().child(row).children(link).children(line);
                                motion::rise(format!("{id}-{i}"), rank, cell)
                            }),
                    )
            })
    }

    // ─── Page 5: Playlist ───────────────────────────────────────────────────────

    pub(super) fn render_playlist_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let notice = |t: &'static str| {
            div()
                .w_full()
                .py(px(120.0))
                .flex()
                .justify_center()
                .text_size(px(14.0))
                .text_color(color(TEXT_MUTED))
                .child(t)
                .into_any_element()
        };
        if self.playlist_loading {
            return notice("Loading playlist...");
        }
        let Some(pl) = &self.active_playlist else {
            return notice("Playlist not found.");
        };

        let queue: Vec<ApiTrack> = self.active_playlist_items.iter().map(|i| i.track.clone()).collect();
        let rows = self
            .active_playlist_items
            .iter()
            .map(|i| (i.track.clone(), Some(i.id.clone())))
            .collect();
        let n = queue.len();
        let urls = self.playlist_covers.get(&pl.id).cloned().unwrap_or_default();
        let (q_play, q_shuf, q_add, pid_del) = (queue.clone(), queue.clone(), queue, pl.id.clone());
        let (src_play, src_shuf) = (pl.id.clone(), pl.id.clone());

        let meta = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .when_some(pl.description.clone().filter(|s| !s.is_empty()), |d, desc| {
                d.child(
                    div()
                        .w_full()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(px(14.0))
                        .text_color(color(TEXT_SECONDARY))
                        .child(desc),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .text_size(px(14.0))
                    .text_color(color(TEXT_SECONDARY))
                    .child(
                        div()
                            .id("pl-toggle-vis")
                            .cursor_pointer()
                            .hover(|s| s.text_color(color(ACCENT_INK)).underline())
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.toggle_active_playlist_public(cx);
                            }))
                            .child(if pl.is_public { "Public playlist" } else { "Private playlist" }),
                    )
                    .child(format!(", {n} track{}", if n == 1 { "" } else { "s" })),
            )
            .into_any_element();

        let actions = div()
            .flex()
            .flex_row()
            .gap(px(8.0))
            .child(
                self.render_primary_btn("pl-play-all", "Play all", Some("icons/play.svg"))
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        if let Some(first) = q_play.first().cloned() {
                            this.shuffle = false;
                            this.play_from(Some(src_play.clone()), first, q_play.clone(), cx);
                        }
                    })),
            )
            .child(
                self.render_icon_btn("pl-shuffle-all", "icons/shuffle.svg", "Shuffle")
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        this.play_shuffled(q_shuf.clone(), cx);
                        this.mixing.source = Some(src_shuf.clone());
                    })),
            )
            .child(self.render_mix_toggle(pl.id.clone())(cx))
            .when(n > 2, |d| d.child(self.render_sort_button(pl.id.clone(), cx)))
            .child(
                self.render_icon_btn("pl-queue-all", "icons/list-plus.svg", "Add to queue")
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        if q_add.is_empty() {
                            return;
                        }
                        this.queue.extend(q_add.iter().cloned());
                        this.show_toast(format!("{} tracks added to the queue", q_add.len()), false, cx);
                    })),
            )
            .child(
                self.render_icon_btn("pl-delete", "icons/trash.svg", "Delete playlist")
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        this.delete_active_playlist(pid_del.clone(), cx);
                    })),
            );

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(self.render_collection_header(
                self.render_playlist_art(pl, 196.0, 12.0),
                self.cover_stops(&pl.id, &urls),
                pl.name.clone(),
                meta,
            ))
            .child(self.render_collection_body(
                "pl-item",
                actions,
                rows,
                "This playlist is empty. Right-click any track to add it here.",
                cx,
            ))
            .into_any_element()
    }

    // ─── Page 6: Import Playlist Dedicated Page ─────────────────────────────────

    pub(super) fn render_import_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .max_w(px(760.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(32.0))
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(self.render_page_title("Import from", "anywhere"))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .text_color(color(TEXT_SECONDARY))
                            .child("Paste a public link from Spotify, Deezer, YouTube, SoundCloud, Apple Music, or Liner."),
                    )
                    .child(
                        div()
                            .text_size(px(13.5))
                            .text_color(color(TEXT_SECONDARY))
                            .child("Spotify playlist over 100 tracks? Open it in Spotify, press Ctrl+A then Ctrl+C, and paste here."),
                    ),
            )
            .child(
                div()
                    .p(px(22.0))
                    .rounded(px(14.0))
                    .bg(color(BG_ALABASTER))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Playlist URL"),
                            )
                            .child(self.import_url_input.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Custom Name (optional)"),
                            )
                            .child(self.import_name_input.clone()),
                    )
                    .child(
                        div().pt(px(4.0)).child(
                            self.render_primary_btn(
                                "import-start-btn",
                                if self.import_loading {
                                    "Starting import..."
                                } else {
                                    "Import Playlist"
                                },
                                Some("icons/import.svg"),
                            )
                            .h(px(42.0))
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.start_import_playlist(cx);
                            })),
                        ),
                    ),
            )
            .when_some(self.import_error.clone(), |d, err| {
                d.child(
                    div()
                        .p(px(14.0))
                        .rounded(px(12.0))
                        .bg(color(0xFEF2F2))
                        .border_1()
                        .border_color(color(0xFECACA))
                        .text_size(px(13.0))
                        .text_color(color(DANGER))
                        .child(err),
                )
            })
            .when_some(self.import_job.clone(), |d, job| {
                let pct = if job.total_tracks > 0 {
                    ((job.matched_tracks + job.failed_tracks) as f32 / job.total_tracks as f32)
                        .clamp(0.0, 1.0)
                } else if job.status == "completed" {
                    1.0
                } else {
                    0.15
                };
                d.child(
                    div()
                        .p(px(18.0))
                        .rounded(px(16.0))
                        .bg(color(BG_WHITE))
                        .border_1()
                        .border_color(color(BORDER_DEFAULT))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child(format!("{} ({})", job.platform, job.status)),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(color(TEXT_SECONDARY))
                                        .child(format!(
                                            "{} / {} matched",
                                            job.matched_tracks, job.total_tracks
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .h(px(6.0))
                                .w_full()
                                .rounded_full()
                                .bg(color(BG_SUBTLE))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(pct))
                                        .rounded_full()
                                        .bg(color(BRAND_PRIMARY)),
                                ),
                        )
                        .when_some(job.error, |d2, err| {
                            d2.child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(color(DANGER))
                                    .child(err),
                            )
                        }),
                )
            })
    }
}
