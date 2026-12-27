use super::*;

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
        let filter_idx = self.library_filter.index();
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
            // Header + Spring-Sliding Filter Bar + Grid/List + Shuffle + Actions
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(18.0))
                            .child(self.render_section_heading("Your", "Library"))
                            .child(
                                div()
                                    .relative()
                                    .h(px(36.0))
                                    .p(px(3.0))
                                    .rounded(px(12.0))
                                    .bg(color(BG_SUBTLE))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .child(
                                        div()
                                            .absolute()
                                            .top(px(3.0))
                                            .left(px(3.0))
                                            .w(px(94.0))
                                            .h(px(30.0))
                                            .rounded(px(9.0))
                                            .bg(color(BG_WHITE))
                                            .shadow(vec![make_shadow(0x111114, 0.08, 1.5, 5.0)])
                                            .with_spring(
                                                "lib-filter-pill",
                                                SpringAnimation::new(SpringConfig::new(
                                                    420.0, 30.0, 1.0,
                                                ))
                                                .to((filter_idx as f32) * 94.0),
                                                |el, x| el.left(px(3.0 + x)),
                                            ),
                                    )
                                    .children(filters.into_iter().map(|(f, label)| {
                                        let active = self.library_filter == f;
                                        div()
                                            .id(ElementId::Name(format!("lib-f-{label}").into()))
                                            .relative()
                                            .w(px(94.0))
                                            .h(px(30.0))
                                            .rounded(px(9.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                if this.library_filter != f {
                                                    this.library_filter = f;
                                                    this.library_anim_rev =
                                                        this.library_anim_rev.wrapping_add(1);
                                                    cx.notify();
                                                }
                                            }))
                                            .child(
                                                div()
                                                    .whitespace_nowrap()
                                                    .text_size(px(12.5))
                                                    .font_weight(if active {
                                                        gpui::FontWeight::SEMIBOLD
                                                    } else {
                                                        gpui::FontWeight::MEDIUM
                                                    })
                                                    .text_color(if active {
                                                        color(TEXT_PRIMARY)
                                                    } else {
                                                        color(TEXT_SECONDARY)
                                                    })
                                                    .child(label),
                                            )
                                    })),
                            ),
                    )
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
                                    .rounded(px(11.0))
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
                                    self.render_secondary_btn(
                                        "lib-shuffle-btn",
                                        "Shuffle",
                                        Some("icons/shuffle.svg"),
                                    )
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.play_shuffled(this.liked_tracks.clone(), cx);
                                    })),
                                )
                            })
                            .child(
                                self.render_secondary_btn(
                                    "lib-import-btn",
                                    "Import Playlist",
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
                                        "Create Playlist"
                                    },
                                    Some("icons/plus.svg"),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.show_new_playlist = !this.show_new_playlist;
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            // Inline New Playlist Bar (Pixel-Aligned!)
            .when(self.show_new_playlist, |d| {
                d.child(
                    div()
                        .p(px(14.0))
                        .rounded(px(16.0))
                        .bg(color(BG_ALABASTER))
                        .border_1()
                        .border_color(color(BORDER_SUBTLE))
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
                                        .rounded(px(18.0))
                                        .shadow(vec![make_shadow(BRAND_PRIMARY, 0.22, 6.0, 20.0)])
                                        .child(self.render_liked_art(
                                            card_w,
                                            18.0,
                                            card_w * 0.30,
                                        )),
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
                                        .rounded(px(18.0))
                                        .shadow(vec![make_shadow(0x111114, 0.09, 5.0, 16.0)])
                                        .child(self.render_playlist_art(pl, card_w, 18.0)),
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
                                .child(self.render_liked_art(46.0, 10.0, 18.0))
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

    // ─── Page 4: Liked Songs Dedicated Page (Full-Width Responsive!) ────────────

    pub(super) fn render_liked_songs_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let queue = self.liked_tracks.clone();
        div()
            .w_full()
            .px(px(pad_x))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(26.0))
                    .child(
                        div()
                            .rounded(px(22.0))
                            .shadow(vec![make_shadow(BRAND_PRIMARY, 0.26, 8.0, 26.0)])
                            .child(self.render_liked_art(172.0, 22.0, 56.0)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .child("COLLECTION"),
                            )
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(36.0))
                                    .line_height(px(40.0))
                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Liked Songs"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .text_color(color(TEXT_SECONDARY))
                                    .child(format!("{} saved tracks", self.liked_tracks.len())),
                            )
                            .child(
                                div()
                                    .pt(px(6.0))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        self.render_primary_btn(
                                            "liked-play-all",
                                            "Play All",
                                            Some("icons/play.svg"),
                                        )
                                        .h(px(40.0))
                                        .px(px(20.0))
                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                            if let Some(first) = this.liked_tracks.first().cloned()
                                            {
                                                this.shuffle = false;
                                                this.play_track(
                                                    first,
                                                    Some(this.liked_tracks.clone()),
                                                    cx,
                                                );
                                            }
                                        })),
                                    )
                                    .child(
                                        self.render_secondary_btn(
                                            "liked-shuffle-all",
                                            "Shuffle",
                                            Some("icons/shuffle.svg"),
                                        )
                                        .h(px(40.0))
                                        .px(px(16.0))
                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                            this.play_shuffled(this.liked_tracks.clone(), cx);
                                        })),
                                    ),
                            ),
                    ),
            )
            .child(if self.liked_tracks.is_empty() {
                div()
                    .p(px(28.0))
                    .rounded(px(16.0))
                    .bg(color(BG_ALABASTER))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .text_size(px(13.5))
                    .text_color(color(TEXT_MUTED))
                    .child("Right-click any track or tap the heart in the player to save it here.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(self.liked_tracks.iter().enumerate().map(|(i, t)| {
                        self.render_track_row("liked", i, t.clone(), queue.clone(), None, cx)
                    }))
                    .into_any_element()
            })
    }

    // ─── Page 5: Dedicated Playlist Page (2×2 Mosaic + Full-Width Responsive!) ──

    pub(super) fn render_playlist_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.playlist_loading {
            return div()
                .w_full()
                .py(px(80.0))
                .flex()
                .justify_center()
                .text_size(px(14.0))
                .text_color(color(TEXT_MUTED))
                .child("Loading playlist...")
                .into_any_element();
        }
        let Some(pl) = &self.active_playlist else {
            return div()
                .w_full()
                .py(px(80.0))
                .flex()
                .justify_center()
                .text_size(px(14.0))
                .text_color(color(TEXT_MUTED))
                .child("Playlist not found.")
                .into_any_element();
        };

        let pad_x = self.page_pad_x();
        let queue: Vec<ApiTrack> = self
            .active_playlist_items
            .iter()
            .map(|i| i.track.clone())
            .collect();
        let pid_del = pl.id.clone();

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(26.0))
                    .child(
                        div()
                            .rounded(px(22.0))
                            .shadow(vec![make_shadow(0x111114, 0.14, 8.0, 26.0)])
                            .child(self.render_playlist_art(pl, 172.0, 22.0)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(BRAND_PRIMARY))
                                            .child("PLAYLIST"),
                                    )
                                    .child(
                                        div()
                                            .id("pl-toggle-vis")
                                            .px(px(10.0))
                                            .py(px(2.0))
                                            .rounded_full()
                                            .bg(color(BG_SUBTLE))
                                            .hover(|s| s.bg(color(BG_HOVER)))
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_SECONDARY))
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.toggle_active_playlist_public(cx);
                                            }))
                                            .child(if pl.is_public { "Public" } else { "Private" }),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(34.0))
                                    .line_height(px(38.0))
                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child(pl.name.clone()),
                            )
                            .when_some(pl.description.clone().filter(|s| !s.is_empty()), |d, desc| {
                                d.child(
                                    div()
                                        .w_full()
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .text_size(px(13.5))
                                        .text_color(color(TEXT_SECONDARY))
                                        .child(desc),
                                )
                            })
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(color(TEXT_MUTED))
                                    .child(format!(
                                        "{} track{}",
                                        self.active_playlist_items.len(),
                                        if self.active_playlist_items.len() == 1 {
                                            ""
                                        } else {
                                            "s"
                                        }
                                    )),
                            )
                            .child(
                                div()
                                    .pt(px(6.0))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        self.render_primary_btn(
                                            "pl-play-all",
                                            "Play All",
                                            Some("icons/play.svg"),
                                        )
                                        .h(px(40.0))
                                        .px(px(20.0))
                                        .on_click(cx.listener({
                                            let q = queue.clone();
                                            move |this, _ev, _win, cx| {
                                                if let Some(first) = q.first().cloned() {
                                                    this.shuffle = false;
                                                    this.play_track(first, Some(q.clone()), cx);
                                                }
                                            }
                                        })),
                                    )
                                    .child(
                                        self.render_secondary_btn(
                                            "pl-shuffle-all",
                                            "Shuffle",
                                            Some("icons/shuffle.svg"),
                                        )
                                        .h(px(40.0))
                                        .px(px(16.0))
                                        .on_click(cx.listener({
                                            let q = queue.clone();
                                            move |this, _ev, _win, cx| {
                                                this.play_shuffled(q.clone(), cx);
                                            }
                                        })),
                                    )
                                    .child(
                                        self.render_secondary_btn(
                                            "pl-delete",
                                            "Delete",
                                            Some("icons/trash.svg"),
                                        )
                                        .h(px(40.0))
                                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                                            this.delete_active_playlist(pid_del.clone(), cx);
                                        })),
                                    ),
                            ),
                    ),
            )
            .child(if self.active_playlist_items.is_empty() {
                div()
                    .p(px(28.0))
                    .rounded(px(16.0))
                    .bg(color(BG_ALABASTER))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(13.5))
                            .text_color(color(TEXT_SECONDARY))
                            .child("This playlist is empty. Right-click any track to add it here."),
                    )
                    .child(
                        self.render_secondary_btn(
                            "pl-empty-search",
                            "Explore Search",
                            Some("icons/search.svg"),
                        )
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.navigate(Page::Search, cx);
                        })),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(self.active_playlist_items.iter().enumerate().map(|(i, item)| {
                        self.render_track_row(
                            "pl-item",
                            i,
                            item.track.clone(),
                            queue.clone(),
                            Some(item.id.clone()),
                            cx,
                        )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    // ─── Page 6: Import Playlist Dedicated Page ─────────────────────────────────

    pub(super) fn render_import_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .max_w(px(680.0))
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
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(color(BRAND_PRIMARY))
                            .child("PLAYLIST IMPORTER"),
                    )
                    .child(
                        div()
                            .text_size(px(26.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child("Import from anywhere"),
                    )
                    .child(
                        div()
                            .text_size(px(13.5))
                            .text_color(color(TEXT_SECONDARY))
                            .child("Paste a public link from Spotify, Deezer, YouTube, SoundCloud, Apple Music, or Liner."),
                    ),
            )
            .child(
                div()
                    .p(px(22.0))
                    .rounded(px(18.0))
                    .bg(color(BG_ALABASTER))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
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
