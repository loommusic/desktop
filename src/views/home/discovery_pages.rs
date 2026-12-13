use super::*;

impl HomeView {
    // ─── Page 1: Full-Width Editorial Home Studio ───────────────────────────────

    pub(super) fn render_home_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self
            .user
            .display_name
            .clone()
            .unwrap_or_else(|| self.user.username.clone());
        let pad_x = self.page_pad_x();
        let content_w = self.content_width();
        let (card_cols, card_w) = self.responsive_card_size(176.0, 224.0, 18.0);
        let grid_cols = if content_w >= 1340.0 { 3usize } else { 2usize };

        // Combine smart recommendations + recent tracks for dense Quick Picks
        let mut quick_picks: Vec<ApiTrack> = Vec::new();
        for t in &self.recommendations {
            if !quick_picks.iter().any(|x| x.id == t.id) {
                quick_picks.push(t.clone());
            }
        }
        for t in &self.recent_tracks {
            if !quick_picks.iter().any(|x| x.id == t.id) {
                quick_picks.push(t.clone());
            }
        }
        let picks_count = grid_cols * 3;
        let picks_slice: Vec<ApiTrack> = quick_picks.iter().take(picks_count).cloned().collect();
        let picks_queue = quick_picks.clone();
        let recs_queue = self.recommendations.clone();
        let recent_queue = self.recent_tracks.clone();

        let top_artist = self
            .recent_tracks
            .first()
            .or_else(|| self.recommendations.first())
            .and_then(|t| t.artists.first())
            .cloned()
            .unwrap_or_else(|| "your favorite artists".to_string());
        let hero_covers: Vec<Option<String>> = self
            .recent_tracks
            .iter()
            .chain(self.recommendations.iter())
            .take(3)
            .map(|t| t.cover_url.clone())
            .collect();

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(34.0))
            // 1. Editorial Frosted Grain Hero Banner (Full-Width, Fluid, Alive)
            .child(
                div()
                    .relative()
                    .w_full()
                    .min_h(px(196.0))
                    .rounded(px(24.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .shadow(vec![make_shadow(0x111114, 0.05, 8.0, 26.0)])
                    // Soft textured grain editorial background (with matching 24px radius)
                    .child(
                        img("images/playlist-empty.jpg")
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(px(24.0))
                            .object_fit(ObjectFit::Cover),
                    )
                    // Clean adaptive studio veil so display typography pops sharply in Light & Dark mode
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(24.0))
                            .bg(if crate::theme::is_dark_mode() {
                                linear_gradient(
                                    105.0,
                                    linear_color_stop(color_alpha(0x14141CF2), 0.0),
                                    linear_color_stop(color_alpha(0x201A26D4), 1.0),
                                )
                            } else {
                                linear_gradient(
                                    105.0,
                                    linear_color_stop(color_alpha(0xFFFFFFF0), 0.0),
                                    linear_color_stop(color_alpha(0xFFF6F0CC), 1.0),
                                )
                            }),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .px(px(32.0))
                            .py(px(28.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(24.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                svg()
                                                    .path("icons/sparkles.svg")
                                                    .size(px(13.0))
                                                    .text_color(color(BRAND_PRIMARY)),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(color(BRAND_PRIMARY))
                                                    .child("PERSONAL MIX"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .items_baseline()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .font_family(FONT_DISPLAY)
                                                    .text_size(px(34.0))
                                                    .line_height(px(38.0))
                                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child("Welcome back,"),
                                            )
                                            .child(
                                                div()
                                                    .font_family(FONT_DISPLAY)
                                                    .text_size(px(34.0))
                                                    .line_height(px(38.0))
                                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                                    .text_color(color(BRAND_PRIMARY))
                                                    .child(name),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_SECONDARY))
                                            .child(format!(
                                                "Tuned around {top_artist} and your recent sessions."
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
                                                    "home-quick-play",
                                                    "Play Mix",
                                                    Some("icons/play.svg"),
                                                )
                                                .h(px(40.0))
                                                .px(px(20.0))
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    if let Some(first) = this
                                                        .recommendations
                                                        .first()
                                                        .or_else(|| this.recent_tracks.first())
                                                        .or_else(|| this.liked_tracks.first())
                                                        .cloned()
                                                    {
                                                        let q = if !this.recommendations.is_empty() {
                                                            this.recommendations.clone()
                                                        } else {
                                                            this.recent_tracks.clone()
                                                        };
                                                        this.play_track(first, Some(q), cx);
                                                    } else {
                                                        this.navigate(Page::Search, cx);
                                                    }
                                                })),
                                            )
                                            .child(
                                                self.render_secondary_btn(
                                                    "home-radio-btn",
                                                    "Start Radio",
                                                    Some("icons/radio.svg"),
                                                )
                                                .h(px(40.0))
                                                .px(px(16.0))
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    if let Some(seed) = this
                                                        .recent_tracks
                                                        .first()
                                                        .or_else(|| this.recommendations.first())
                                                        .cloned()
                                                    {
                                                        this.start_track_radio(seed, cx);
                                                    } else {
                                                        this.navigate(Page::Search, cx);
                                                    }
                                                })),
                                            )
                                            .child(
                                                self.render_secondary_btn(
                                                    "home-import-btn",
                                                    "Import Playlist",
                                                    Some("icons/import.svg"),
                                                )
                                                .h(px(40.0))
                                                .px(px(16.0))
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.navigate(Page::Import, cx);
                                                })),
                                            ),
                                    ),
                            )
                            // Right: Overlapping Tactile Vinyl Cover Fan (when covers available)
                            .when(!hero_covers.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .children(hero_covers.into_iter().enumerate().map(
                                            |(idx, cov)| {
                                                let sz = if idx == 0 { 118.0 } else { 96.0 };
                                                div()
                                                    .when(idx > 0, |e| e.ml(px(-26.0)))
                                                    .rounded(px(16.0))
                                                    .border_2()
                                                    .border_color(color(BG_WHITE))
                                                    .shadow(vec![make_shadow(
                                                        0x111114, 0.16, 8.0, 22.0,
                                                    )])
                                                    .child(self.render_cover(
                                                        cov.as_deref(),
                                                        sz,
                                                        14.0,
                                                    ))
                                            },
                                        )),
                                )
                            }),
                    ),
            )
            // 2. Multi-Column Quick Picks Grid (2 cols normal, 3 cols fullscreen — Right-Click Menu!)
            .when(!picks_slice.is_empty(), |d| {
                let per_col = (picks_slice.len() + grid_cols - 1) / grid_cols;
                d.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(self.render_section_heading("Quick", "picks"))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(color(TEXT_MUTED))
                                        .child("Right-click any song for Queue & Playlists"),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .gap(px(14.0))
                                .children((0..grid_cols).map(|col| {
                                    let start = col * per_col;
                                    let end = (start + per_col).min(picks_slice.len());
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.0))
                                        .children((start..end).map(|i| {
                                            self.render_compact_track_cell(
                                                "home-pick",
                                                i,
                                                picks_slice[i].clone(),
                                                picks_queue.clone(),
                                                cx,
                                            )
                                        }))
                                })),
                        ),
                )
            })
            // 3. Jump Back In — Full-Width Square Cards (Liked Songs + Real 2×2 Mosaic Playlists)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(self.render_section_heading("Jump", "back in"))
                            .child(
                                div()
                                    .id("home-open-lib")
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.navigate(Page::Library, cx);
                                    }))
                                    .child("Open Library →"),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(18.0))
                            // Liked Songs Card
                            .child(
                                div()
                                    .id("home-tile-liked")
                                    .w(px(card_w))
                                    .flex()
                                    .flex_col()
                                    .gap(px(9.0))
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.92))
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.navigate(Page::LikedSongs, cx);
                                    }))
                                    .child(
                                        div()
                                            .rounded(px(16.0))
                                            .shadow(vec![make_shadow(
                                                BRAND_PRIMARY,
                                                0.20,
                                                6.0,
                                                18.0,
                                            )])
                                            .child(self.render_liked_art(
                                                card_w,
                                                16.0,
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
                                                    .text_size(px(14.0))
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
                            // User Playlists with 2×2 4-Cover Mosaics!
                            .children(
                                self.playlists
                                    .iter()
                                    .take(card_cols.saturating_sub(1).max(3))
                                    .enumerate()
                                    .map(|(i, pl)| {
                                        let pid = pl.id.clone();
                                        let pname = pl.name.clone();
                                        let count = self.playlist_counts.get(&pl.id).copied();
                                        let sub = match count {
                                            Some(c) => format!(
                                                "{c} track{}",
                                                if c == 1 { "" } else { "s" }
                                            ),
                                            None => {
                                                if pl.is_public {
                                                    "Public playlist".to_string()
                                                } else {
                                                    "Private playlist".to_string()
                                                }
                                            }
                                        };
                                        div()
                                            .id(ElementId::Name(format!("home-pl-{i}").into()))
                                            .w(px(card_w))
                                            .flex()
                                            .flex_col()
                                            .gap(px(9.0))
                                            .cursor_pointer()
                                            .hover(|s| s.opacity(0.92))
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.open_playlist(pid.clone(), cx);
                                            }))
                                            .child(
                                                div()
                                                    .rounded(px(16.0))
                                                    .shadow(vec![make_shadow(
                                                        0x111114, 0.08, 5.0, 16.0,
                                                    )])
                                                    .child(self.render_playlist_art(
                                                        pl, card_w, 16.0,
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
                                                            .text_size(px(14.0))
                                                            .font_weight(
                                                                gpui::FontWeight::SEMIBOLD,
                                                            )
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
                                    }),
                            ),
                    ),
            )
            // 4. Recently Played — Responsive Visual Album Shelf
            .when(!self.recent_tracks.is_empty(), |d| {
                d.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(self.render_section_heading("Recently", "played"))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(18.0))
                                .children(
                                    self.recent_tracks
                                        .iter()
                                        .take(card_cols)
                                        .enumerate()
                                        .map(|(i, track)| {
                                            let t_play = track.clone();
                                            let t_rc = track.clone();
                                            let q = recent_queue.clone();
                                            let title = track.title.clone();
                                            let artist = track.artist_line();
                                            let cov = track.cover_url.clone();
                                            div()
                                                .id(ElementId::Name(
                                                    format!("home-rec-card-{i}").into(),
                                                ))
                                                .w(px(card_w))
                                                .flex()
                                                .flex_col()
                                                .gap(px(9.0))
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.92))
                                                .on_mouse_down(
                                                    MouseButton::Right,
                                                    cx.listener(
                                                        move |this,
                                                              ev: &MouseDownEvent,
                                                              _win,
                                                              cx| {
                                                            cx.stop_propagation();
                                                            this.open_track_menu(
                                                                t_rc.clone(),
                                                                ev.position,
                                                                None,
                                                                cx,
                                                            );
                                                        },
                                                    ),
                                                )
                                                .on_click(cx.listener(
                                                    move |this, _ev, _win, cx| {
                                                        this.play_track(
                                                            t_play.clone(),
                                                            Some(q.clone()),
                                                            cx,
                                                        );
                                                    },
                                                ))
                                                .child(
                                                    div()
                                                        .rounded(px(16.0))
                                                        .shadow(vec![make_shadow(
                                                            0x111114, 0.08, 5.0, 16.0,
                                                        )])
                                                        .child(self.render_cover(
                                                            cov.as_deref(),
                                                            card_w,
                                                            16.0,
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
                                                                .text_size(px(13.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child(title),
                                                        )
                                                        .child(
                                                            div()
                                                                .w_full()
                                                                .whitespace_nowrap()
                                                                .overflow_hidden()
                                                                .text_ellipsis()
                                                                .text_size(px(12.0))
                                                                .text_color(color(TEXT_MUTED))
                                                                .child(artist),
                                                        ),
                                                )
                                        }),
                                ),
                        ),
                )
            })
            // 5. Picked For You — Full-Width Discovery Row
            .when(self.recommendations.len() > 3, |d| {
                d.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(self.render_section_heading("Picked", "for you"))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(18.0))
                                .children(
                                    self.recommendations
                                        .iter()
                                        .take(card_cols)
                                        .enumerate()
                                        .map(|(i, track)| {
                                            let t_play = track.clone();
                                            let t_rc = track.clone();
                                            let q = recs_queue.clone();
                                            let title = track.title.clone();
                                            let artist = track.artist_line();
                                            let cov = track.cover_url.clone();
                                            div()
                                                .id(ElementId::Name(
                                                    format!("home-sug-{i}").into(),
                                                ))
                                                .w(px(card_w))
                                                .flex()
                                                .flex_col()
                                                .gap(px(9.0))
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.92))
                                                .on_mouse_down(
                                                    MouseButton::Right,
                                                    cx.listener(
                                                        move |this,
                                                              ev: &MouseDownEvent,
                                                              _win,
                                                              cx| {
                                                            cx.stop_propagation();
                                                            this.open_track_menu(
                                                                t_rc.clone(),
                                                                ev.position,
                                                                None,
                                                                cx,
                                                            );
                                                        },
                                                    ),
                                                )
                                                .on_click(cx.listener(
                                                    move |this, _ev, _win, cx| {
                                                        this.play_track(
                                                            t_play.clone(),
                                                            Some(q.clone()),
                                                            cx,
                                                        );
                                                    },
                                                ))
                                                .child(
                                                    div()
                                                        .rounded(px(16.0))
                                                        .shadow(vec![make_shadow(
                                                            0x111114, 0.08, 5.0, 16.0,
                                                        )])
                                                        .child(self.render_cover(
                                                            cov.as_deref(),
                                                            card_w,
                                                            16.0,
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
                                                                .text_size(px(13.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child(title),
                                                        )
                                                        .child(
                                                            div()
                                                                .w_full()
                                                                .whitespace_nowrap()
                                                                .overflow_hidden()
                                                                .text_ellipsis()
                                                                .text_size(px(12.0))
                                                                .text_color(color(TEXT_MUTED))
                                                                .child(artist),
                                                        ),
                                                )
                                        }),
                                ),
                        ),
                )
            })
    }

    // ─── Multi-Entity Discovery Card Helpers (Artists, Albums, Playlists) ───────

    pub(super) fn render_artist_card(
        &self,
        prefix: &str,
        idx: usize,
        artist: &crate::youtube::YtmArtistSummary,
        card_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let bid = artist.browse_id.clone();
        let name = artist.name.clone();
        let sub = if artist.subtitle.is_empty() {
            "Artist".to_string()
        } else {
            artist.subtitle.clone()
        };
        let avatar_size = (card_w - 32.0).max(96.0);

        div()
            .id(ElementId::Name(format!("{prefix}-art-{idx}").into()))
            .w(px(card_w))
            .p(px(14.0))
            .rounded(px(18.0))
            .bg(color(BG_ALABASTER))
            .border_1()
            .border_color(color(BORDER_SUBTLE))
            .hover(|s| {
                s.bg(color(BG_SUBTLE))
                    .border_color(color(BORDER_DEFAULT))
            })
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.open_artist(bid.clone(), cx);
            }))
            .child(
                div()
                    .rounded_full()
                    .shadow(vec![make_shadow(0x111114, 0.12, 6.0, 18.0)])
                    .child(self.render_cover(
                        artist.avatar_url.as_deref(),
                        avatar_size,
                        avatar_size / 2.0,
                    )),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .text_center()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(13.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child(name),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_center()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(11.5))
                            .text_color(color(TEXT_MUTED))
                            .child(sub),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_album_card(
        &self,
        prefix: &str,
        idx: usize,
        album: &crate::youtube::YtmAlbumSummary,
        card_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let bid = album.browse_id.clone();
        let title = album.title.clone();
        let sub = if album.subtitle.is_empty() {
            "Album".to_string()
        } else {
            album.subtitle.clone()
        };
        let img_size = (card_w - 24.0).max(110.0);

        div()
            .id(ElementId::Name(format!("{prefix}-alb-{idx}").into()))
            .w(px(card_w))
            .p(px(12.0))
            .rounded(px(18.0))
            .bg(color(BG_ALABASTER))
            .border_1()
            .border_color(color(BORDER_SUBTLE))
            .hover(|s| {
                s.bg(color(BG_SUBTLE))
                    .border_color(color(BORDER_DEFAULT))
            })
            .flex()
            .flex_col()
            .gap(px(10.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.open_album(bid.clone(), cx);
            }))
            .child(
                div()
                    .rounded(px(14.0))
                    .shadow(vec![make_shadow(0x111114, 0.10, 5.0, 14.0)])
                    .child(self.render_cover(album.cover_url.as_deref(), img_size, 14.0)),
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
                            .text_size(px(13.5))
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
                            .child(sub),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_ext_playlist_card(
        &self,
        prefix: &str,
        idx: usize,
        pl: &crate::youtube::YtmPlaylistSummary,
        card_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let bid = pl.browse_id.clone();
        let title = pl.title.clone();
        let sub = if pl.subtitle.is_empty() {
            "Playlist".to_string()
        } else {
            pl.subtitle.clone()
        };
        let img_size = (card_w - 24.0).max(110.0);

        div()
            .id(ElementId::Name(format!("{prefix}-xpl-{idx}").into()))
            .w(px(card_w))
            .p(px(12.0))
            .rounded(px(18.0))
            .bg(color(BG_ALABASTER))
            .border_1()
            .border_color(color(BORDER_SUBTLE))
            .hover(|s| {
                s.bg(color(BG_SUBTLE))
                    .border_color(color(BORDER_DEFAULT))
            })
            .flex()
            .flex_col()
            .gap(px(10.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.open_external_playlist(bid.clone(), cx);
            }))
            .child(
                div()
                    .rounded(px(14.0))
                    .shadow(vec![make_shadow(0x111114, 0.10, 5.0, 14.0)])
                    .child(self.render_cover(pl.cover_url.as_deref(), img_size, 14.0)),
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
                            .text_size(px(13.5))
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
                            .child(sub),
                    ),
            )
            .into_any_element()
    }

    // ─── Page 2: Clean International Multi-Entity Search Studio ─────────────────

    pub(super) fn render_search_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let (_cols, card_w) = self.responsive_card_size(164.0, 208.0, 16.0);
        let results_queue = self.search_results.clone();
        let has_any_results = !self.search_results.is_empty()
            || !self.search_bundle.artists.is_empty()
            || !self.search_bundle.albums.is_empty()
            || !self.search_bundle.playlists.is_empty();

        // Extract real artists the user actually listens to for quick 1-click catalog exploration
        let mut user_artists: Vec<String> = Vec::new();
        for t in self.recent_tracks.iter().chain(self.liked_tracks.iter()) {
            for a in &t.artists {
                if !a.is_empty() && !user_artists.iter().any(|x| x.eq_ignore_ascii_case(a)) {
                    user_artists.push(a.clone());
                    if user_artists.len() >= 8 {
                        break;
                    }
                }
            }
            if user_artists.len() >= 8 {
                break;
            }
        }

        let genres: [&str; 10] = [
            "Hip-Hop",
            "Pop",
            "Electronic",
            "R&B",
            "Indie",
            "Rock",
            "Jazz",
            "Classical",
            "Chill",
            "Focus",
        ];

        let search_tabs: [(SearchTab, &str); 5] = [
            (SearchTab::All, "All"),
            (SearchTab::Songs, "Songs"),
            (SearchTab::Artists, "Artists"),
            (SearchTab::Albums, "Albums"),
            (SearchTab::Playlists, "Playlists"),
        ];
        let tab_idx = self.search_tab.index();
        let tab_rev = self.search_tab_rev;

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            // Header + Elevated Full-Width Search Bar
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(self.render_section_heading("Explore &", "Search"))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _win, cx| {
                                if ev.keystroke.key == "enter" {
                                    this.run_search(cx);
                                }
                            }))
                            .child(div().flex_1().child(self.search_input.clone()))
                            .child(
                                self.render_primary_btn(
                                    "search-submit",
                                    if self.search_loading {
                                        "Searching..."
                                    } else {
                                        "Search"
                                    },
                                    Some("icons/search.svg"),
                                )
                                .h(px(44.0))
                                .px(px(22.0))
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.run_search(cx);
                                })),
                            ),
                    )
                    // Recent Search Chips
                    .when(!self.recent_searches.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_MUTED))
                                        .child("Recent:"),
                                )
                                .children(self.recent_searches.iter().enumerate().map(|(i, q)| {
                                    let q_run = q.clone();
                                    div()
                                        .id(ElementId::Name(format!("rec-q-{i}").into()))
                                        .h(px(28.0))
                                        .px(px(12.0))
                                        .rounded_full()
                                        .bg(color(BG_ALABASTER))
                                        .border_1()
                                        .border_color(color(BORDER_SUBTLE))
                                        .hover(|s| {
                                            s.bg(color(BRAND_TINT))
                                                .border_color(color(BRAND_PEACH))
                                        })
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                                            this.run_search_query(q_run.clone(), cx);
                                        }))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child(q.clone()),
                                        )
                                }))
                                .child(
                                    div()
                                        .id("rec-q-clear")
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(7.0))
                                        .hover(|s| s.bg(color(BG_SUBTLE)))
                                        .text_size(px(11.5))
                                        .text_color(color(TEXT_MUTED))
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                            this.recent_searches.clear();
                                            cx.notify();
                                        }))
                                        .child("Clear"),
                                ),
                        )
                    }),
            )
            .when_some(self.search_error.clone(), |d, err| {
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
            .child(if !has_any_results {
                // Clean, international empty search state (real user artists + pure genre pills)
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    .when(!self.last_query.is_empty() && !self.search_loading, |d| {
                        d.child(
                            div()
                                .p(px(18.0))
                                .rounded(px(14.0))
                                .bg(color(BG_ALABASTER))
                                .text_size(px(13.5))
                                .text_color(color(TEXT_MUTED))
                                .child(format!("No results found for \"{}\".", self.last_query)),
                        )
                    })
                    .when(!user_artists.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .font_family(FONT_DISPLAY)
                                        .text_size(px(18.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child("Your Artists"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .flex_wrap()
                                        .gap(px(10.0))
                                        .children(user_artists.into_iter().enumerate().map(
                                            |(i, artist)| {
                                                let q = artist.clone();
                                                div()
                                                    .id(ElementId::Name(
                                                        format!("srch-art-{i}").into(),
                                                    ))
                                                    .h(px(38.0))
                                                    .px(px(16.0))
                                                    .rounded_full()
                                                    .bg(color(BG_ALABASTER))
                                                    .border_1()
                                                    .border_color(color(BORDER_SUBTLE))
                                                    .hover(|s| {
                                                        s.bg(color(BRAND_TINT))
                                                            .border_color(color(BRAND_PEACH))
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _win, cx| {
                                                            this.run_search_query(q.clone(), cx);
                                                        },
                                                    ))
                                                    .child(
                                                        div()
                                                            .text_size(px(13.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child(artist),
                                                    )
                                            },
                                        )),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(18.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Genres"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap(px(10.0))
                                    .children(genres.into_iter().enumerate().map(|(i, genre)| {
                                        let q = genre.to_string();
                                        div()
                                            .id(ElementId::Name(format!("genre-pill-{i}").into()))
                                            .h(px(36.0))
                                            .px(px(16.0))
                                            .rounded_full()
                                            .bg(color(BG_SUBTLE))
                                            .hover(|s| s.bg(color(BG_HOVER)))
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.browse_genre(q.clone(), cx);
                                            }))
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child(genre),
                                            )
                                    })),
                            ),
                    )
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    // Genre Header Banner when browsing a curated musical genre
                    .when_some(self.active_genre.clone(), |d, genre| {
                        let g_queue = results_queue.clone();
                        d.child(
                            div()
                                .w_full()
                                .px(px(18.0))
                                .py(px(14.0))
                                .rounded(px(16.0))
                                .bg(color(BRAND_TINT))
                                .border_1()
                                .border_color(color(BRAND_PEACH))
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            svg()
                                                .path("icons/sparkles.svg")
                                                .size(px(16.0))
                                                .text_color(color(BRAND_PRIMARY)),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_DISPLAY)
                                                .text_size(px(18.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child(format!("Curated {genre}")),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            self.render_secondary_btn(
                                                "genre-shuffle-btn",
                                                "Shuffle",
                                                Some("icons/shuffle.svg"),
                                            )
                                            .h(px(34.0))
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.play_shuffled(g_queue.clone(), cx);
                                            })),
                                        )
                                        .child(
                                            self.render_secondary_btn(
                                                "genre-clear-btn",
                                                "Back",
                                                None,
                                            )
                                            .h(px(34.0))
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.active_genre = None;
                                                this.search_results.clear();
                                                this.search_bundle = YtmSearchBundle::default();
                                                cx.notify();
                                            })),
                                        ),
                                ),
                        )
                    })
                    // Spring-Sliding Multi-Entity Search Tab Bar (All / Songs / Artists / Albums / Playlists)
                    .when(self.active_genre.is_none(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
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
                                                .w(px(88.0))
                                                .h(px(30.0))
                                                .rounded(px(9.0))
                                                .bg(color(BG_WHITE))
                                                .shadow(vec![make_shadow(
                                                    0x111114, 0.08, 1.5, 5.0,
                                                )])
                                                .with_spring(
                                                    "search-tab-pill",
                                                    SpringAnimation::new(SpringConfig::new(
                                                        420.0, 30.0, 1.0,
                                                    ))
                                                    .to((tab_idx as f32) * 88.0),
                                                    |el, x| el.left(px(3.0 + x)),
                                                ),
                                        )
                                        .children(search_tabs.into_iter().map(|(tab, label)| {
                                            let active = self.search_tab == tab;
                                            div()
                                                .id(ElementId::Name(
                                                    format!("srch-tab-{label}").into(),
                                                ))
                                                .relative()
                                                .w(px(88.0))
                                                .h(px(30.0))
                                                .rounded(px(9.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .on_click(cx.listener(
                                                    move |this, _ev, _win, cx| {
                                                        if this.search_tab != tab {
                                                            this.search_tab = tab;
                                                            this.search_tab_rev = this
                                                                .search_tab_rev
                                                                .wrapping_add(1);
                                                            cx.notify();
                                                        }
                                                    },
                                                ))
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
                    })
                    // Active Search Tab Body (animated on tab switch)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(28.0))
                            .child(match self.search_tab {
                                SearchTab::All => {
                                    let top_opt = self.search_results.first().cloned();
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap(px(28.0))
                                        // 1. Split Top Result Hero + Top Songs
                                        .when_some(top_opt, |d, top| {
                                            let top_play = top.clone();
                                            let top_radio = top.clone();
                                            let top_rc = top.clone();
                                            let top_q = results_queue.clone();
                                            let top_cov = top.cover_url.clone();
                                            d.child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .gap(px(22.0))
                                                    .child(
                                                        div()
                                                            .w(px(340.0))
                                                            .flex_shrink_0()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(12.0))
                                                            .child(
                                                                div()
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(18.0))
                                                                    .font_weight(gpui::FontWeight::BOLD)
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Top Result"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("search-top-result-card")
                                                                    .flex_1()
                                                                    .p(px(22.0))
                                                                    .rounded(px(20.0))
                                                                    .bg(color(BG_ALABASTER))
                                                                    .border_1()
                                                                    .border_color(color(BORDER_SUBTLE))
                                                                    .hover(|s| {
                                                                        s.bg(color(BG_SUBTLE))
                                                                            .border_color(color(
                                                                                BORDER_DEFAULT,
                                                                            ))
                                                                    })
                                                                    .flex()
                                                                    .flex_col()
                                                                    .justify_between()
                                                                    .gap(px(14.0))
                                                                    .cursor_pointer()
                                                                    .on_mouse_down(
                                                                        MouseButton::Right,
                                                                        cx.listener(
                                                                            move |this,
                                                                                  ev: &MouseDownEvent,
                                                                                  _win,
                                                                                  cx| {
                                                                                cx.stop_propagation();
                                                                                this.open_track_menu(
                                                                                    top_rc.clone(),
                                                                                    ev.position,
                                                                                    None,
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        ),
                                                                    )
                                                                    .on_click(cx.listener({
                                                                        let is_genre = self.active_genre.is_some();
                                                                        move |this, _ev, _win, cx| {
                                                                            if is_genre {
                                                                                this.play_track(
                                                                                    top_play.clone(),
                                                                                    Some(top_q.clone()),
                                                                                    cx,
                                                                                );
                                                                            } else {
                                                                                this.play_track_with_similar_queue(
                                                                                    top_play.clone(),
                                                                                    cx,
                                                                                );
                                                                            }
                                                                        }
                                                                    }))
                                                                    .child(
                                                                        div()
                                                                            .rounded(px(16.0))
                                                                            .shadow(vec![make_shadow(
                                                                                0x111114, 0.14, 8.0,
                                                                                22.0,
                                                                            )])
                                                                            .w(px(108.0))
                                                                            .child(self.render_cover(
                                                                                top_cov.as_deref(),
                                                                                108.0,
                                                                                16.0,
                                                                            )),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .w_full()
                                                                            .flex()
                                                                            .flex_col()
                                                                            .gap(px(4.0))
                                                                            .child(
                                                                                div()
                                                                                    .w_full()
                                                                                    .whitespace_nowrap()
                                                                                    .overflow_hidden()
                                                                                    .text_ellipsis()
                                                                                    .font_family(
                                                                                        FONT_DISPLAY,
                                                                                    )
                                                                                    .text_size(px(22.0))
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::BOLD,
                                                                                    )
                                                                                    .text_color(color(
                                                                                        TEXT_PRIMARY,
                                                                                    ))
                                                                                    .child(
                                                                                        top.title.clone(),
                                                                                    ),
                                                                            )
                                                                            .child(
                                                                                self.render_artist_links(
                                                                                    "srch-top-res".into(),
                                                                                    &top.artists,
                                                                                    13.5,
                                                                                    color(TEXT_SECONDARY),
                                                                                    color(BRAND_PRIMARY),
                                                                                    cx,
                                                                                ),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .flex()
                                                                            .flex_row()
                                                                            .items_center()
                                                                            .gap(px(8.0))
                                                                            .child(
                                                                                self.render_primary_btn(
                                                                                    "search-top-play",
                                                                                    "Play",
                                                                                    Some("icons/play.svg"),
                                                                                )
                                                                                .h(px(36.0))
                                                                                .px(px(16.0))
                                                                                .on_click(cx.listener({
                                                                                    let t = top.clone();
                                                                                    let q = results_queue.clone();
                                                                                    let is_genre = self.active_genre.is_some();
                                                                                    move |this, _ev, _win, cx| {
                                                                                        cx.stop_propagation();
                                                                                        if is_genre {
                                                                                            this.play_track(
                                                                                                t.clone(),
                                                                                                Some(q.clone()),
                                                                                                cx,
                                                                                            );
                                                                                        } else {
                                                                                            this.play_track_with_similar_queue(
                                                                                                t.clone(),
                                                                                                cx,
                                                                                            );
                                                                                        }
                                                                                    }
                                                                                })),
                                                                            )
                                                                            .child(
                                                                                self.render_secondary_btn(
                                                                                    "search-top-radio",
                                                                                    "Radio",
                                                                                    Some("icons/radio.svg"),
                                                                                )
                                                                                .h(px(36.0))
                                                                                .px(px(14.0))
                                                                                .on_click(cx.listener(
                                                                                    move |this, _ev, _win, cx| {
                                                                                        cx.stop_propagation();
                                                                                        this.start_track_radio(
                                                                                            top_radio.clone(),
                                                                                            cx,
                                                                                        );
                                                                                    },
                                                                                )),
                                                                            ),
                                                                    ),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(12.0))
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_row()
                                                                    .items_center()
                                                                    .justify_between()
                                                                    .child(
                                                                        div()
                                                                            .font_family(FONT_DISPLAY)
                                                                            .text_size(px(18.0))
                                                                            .font_weight(
                                                                                gpui::FontWeight::BOLD,
                                                                            )
                                                                            .text_color(color(
                                                                                TEXT_PRIMARY,
                                                                            ))
                                                                            .child("Songs"),
                                                                    )
                                                                    .when(
                                                                        self.search_results.len() > 4
                                                                            && self
                                                                                .active_genre
                                                                                .is_none(),
                                                                        |d| {
                                                                            d.child(
                                                                                div()
                                                                                    .id("srch-all-songs-more")
                                                                                    .text_size(px(12.5))
                                                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                                    .text_color(color(BRAND_PRIMARY))
                                                                                    .cursor_pointer()
                                                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                                                        this.search_tab = SearchTab::Songs;
                                                                                        this.search_tab_rev = this.search_tab_rev.wrapping_add(1);
                                                                                        cx.notify();
                                                                                    }))
                                                                                    .child("See all"),
                                                                            )
                                                                        },
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_col()
                                                                    .gap(px(2.0))
                                                                    .children(
                                                                        self.search_results
                                                                            .iter()
                                                                            .take(4)
                                                                            .enumerate()
                                                                            .map(|(i, t)| {
                                                                                self.render_compact_track_cell(
                                                                                    "search-top",
                                                                                    i,
                                                                                    t.clone(),
                                                                                    if self.active_genre.is_some() {
                                                                                        results_queue.clone()
                                                                                    } else {
                                                                                        Vec::new()
                                                                                    },
                                                                                    cx,
                                                                                )
                                                                            }),
                                                                    ),
                                                            ),
                                                    ),
                                            )
                                        })
                                        // 2. Artists Section
                                        .when(!self.search_bundle.artists.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(12.0))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .justify_between()
                                                            .child(
                                                                div()
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(18.0))
                                                                    .font_weight(gpui::FontWeight::BOLD)
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Artists"),
                                                            )
                                                            .when(self.search_bundle.artists.len() > 6, |d| {
                                                                d.child(
                                                                    div()
                                                                        .id("srch-all-art-more")
                                                                        .text_size(px(12.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(color(BRAND_PRIMARY))
                                                                        .cursor_pointer()
                                                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                                                            this.search_tab = SearchTab::Artists;
                                                                            this.search_tab_rev = this.search_tab_rev.wrapping_add(1);
                                                                            cx.notify();
                                                                        }))
                                                                        .child("See all"),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .flex_wrap()
                                                            .gap(px(16.0))
                                                            .children(
                                                                self.search_bundle
                                                                    .artists
                                                                    .iter()
                                                                    .take(6)
                                                                    .enumerate()
                                                                    .map(|(i, a)| {
                                                                        self.render_artist_card(
                                                                            "srch-all",
                                                                            i,
                                                                            a,
                                                                            card_w,
                                                                            cx,
                                                                        )
                                                                    }),
                                                            ),
                                                    ),
                                            )
                                        })
                                        // 3. Albums Section
                                        .when(!self.search_bundle.albums.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(12.0))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .justify_between()
                                                            .child(
                                                                div()
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(18.0))
                                                                    .font_weight(gpui::FontWeight::BOLD)
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Albums"),
                                                            )
                                                            .when(self.search_bundle.albums.len() > 6, |d| {
                                                                d.child(
                                                                    div()
                                                                        .id("srch-all-alb-more")
                                                                        .text_size(px(12.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(color(BRAND_PRIMARY))
                                                                        .cursor_pointer()
                                                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                                                            this.search_tab = SearchTab::Albums;
                                                                            this.search_tab_rev = this.search_tab_rev.wrapping_add(1);
                                                                            cx.notify();
                                                                        }))
                                                                        .child("See all"),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .flex_wrap()
                                                            .gap(px(16.0))
                                                            .children(
                                                                self.search_bundle
                                                                    .albums
                                                                    .iter()
                                                                    .take(6)
                                                                    .enumerate()
                                                                    .map(|(i, al)| {
                                                                        self.render_album_card(
                                                                            "srch-all",
                                                                            i,
                                                                            al,
                                                                            card_w,
                                                                            cx,
                                                                        )
                                                                    }),
                                                            ),
                                                    ),
                                            )
                                        })
                                        // 4. Playlists Section
                                        .when(!self.search_bundle.playlists.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(12.0))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .justify_between()
                                                            .child(
                                                                div()
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(18.0))
                                                                    .font_weight(gpui::FontWeight::BOLD)
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Playlists"),
                                                            )
                                                            .when(self.search_bundle.playlists.len() > 6, |d| {
                                                                d.child(
                                                                    div()
                                                                        .id("srch-all-pl-more")
                                                                        .text_size(px(12.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(color(BRAND_PRIMARY))
                                                                        .cursor_pointer()
                                                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                                                            this.search_tab = SearchTab::Playlists;
                                                                            this.search_tab_rev = this.search_tab_rev.wrapping_add(1);
                                                                            cx.notify();
                                                                        }))
                                                                        .child("See all"),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .flex_wrap()
                                                            .gap(px(16.0))
                                                            .children(
                                                                self.search_bundle
                                                                    .playlists
                                                                    .iter()
                                                                    .take(6)
                                                                    .enumerate()
                                                                    .map(|(i, pl)| {
                                                                        self.render_ext_playlist_card(
                                                                            "srch-all",
                                                                            i,
                                                                            pl,
                                                                            card_w,
                                                                            cx,
                                                                        )
                                                                    }),
                                                            ),
                                                    ),
                                            )
                                        })
                                        // 5. Additional Matching Tracks (especially in Genre mode)
                                        .when(self.search_results.len() > 4, |d| {
                                            d.child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .font_family(FONT_DISPLAY)
                                                            .text_size(px(18.0))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child("More Songs"),
                                                    )
                                                    .child(
                                                        div().flex().flex_col().gap(px(2.0)).children(
                                                            self.search_results
                                                                .iter()
                                                                .skip(4)
                                                                .enumerate()
                                                                .map(|(i, t)| {
                                                                    self.render_track_row(
                                                                        "search",
                                                                        i + 4,
                                                                        t.clone(),
                                                                        if self.active_genre.is_some() {
                                                                            results_queue.clone()
                                                                        } else {
                                                                            Vec::new()
                                                                        },
                                                                        None,
                                                                        cx,
                                                                    )
                                                                }),
                                                        ),
                                                    ),
                                            )
                                        })
                                        .into_any_element()
                                }
                                SearchTab::Songs => {
                                    if self.search_results.is_empty() {
                                        div()
                                            .p(px(20.0))
                                            .rounded(px(14.0))
                                            .bg(color(BG_ALABASTER))
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("No songs found for this query.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .children(self.search_results.iter().enumerate().map(
                                                |(i, t)| {
                                                    self.render_track_row(
                                                        "search-songs",
                                                        i,
                                                        t.clone(),
                                                        if self.active_genre.is_some() {
                                                            results_queue.clone()
                                                        } else {
                                                            Vec::new()
                                                        },
                                                        None,
                                                        cx,
                                                    )
                                                },
                                            ))
                                            .into_any_element()
                                    }
                                }
                                SearchTab::Artists => {
                                    if self.search_bundle.artists.is_empty() {
                                        div()
                                            .p(px(20.0))
                                            .rounded(px(14.0))
                                            .bg(color(BG_ALABASTER))
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("No artists found for this query.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap(px(16.0))
                                            .children(
                                                self.search_bundle.artists.iter().enumerate().map(
                                                    |(i, a)| {
                                                        self.render_artist_card(
                                                            "srch-tab",
                                                            i,
                                                            a,
                                                            card_w,
                                                            cx,
                                                        )
                                                    },
                                                ),
                                            )
                                            .into_any_element()
                                    }
                                }
                                SearchTab::Albums => {
                                    if self.search_bundle.albums.is_empty() {
                                        div()
                                            .p(px(20.0))
                                            .rounded(px(14.0))
                                            .bg(color(BG_ALABASTER))
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("No albums found for this query.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap(px(16.0))
                                            .children(
                                                self.search_bundle.albums.iter().enumerate().map(
                                                    |(i, al)| {
                                                        self.render_album_card(
                                                            "srch-tab",
                                                            i,
                                                            al,
                                                            card_w,
                                                            cx,
                                                        )
                                                    },
                                                ),
                                            )
                                            .into_any_element()
                                    }
                                }
                                SearchTab::Playlists => {
                                    if self.search_bundle.playlists.is_empty() {
                                        div()
                                            .p(px(20.0))
                                            .rounded(px(14.0))
                                            .bg(color(BG_ALABASTER))
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("No playlists found for this query.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap(px(16.0))
                                            .children(
                                                self.search_bundle.playlists.iter().enumerate().map(
                                                    |(i, pl)| {
                                                        self.render_ext_playlist_card(
                                                            "srch-tab",
                                                            i,
                                                            pl,
                                                            card_w,
                                                            cx,
                                                        )
                                                    },
                                                ),
                                            )
                                            .into_any_element()
                                    }
                                }
                            })
                            .with_animation(
                                ElementId::Name(format!("srch-tab-body-{tab_rev}").into()),
                                Animation::new(Duration::from_millis(190)),
                                |el, delta| {
                                    let ease = 1.0 - (1.0 - delta).powi(3);
                                    el.opacity(ease).pt(px((1.0 - ease) * 8.0))
                                },
                            ),
                    )
                    .into_any_element()
            })
    }

    // ─── Page 2b: Dedicated Artist Page (Banner, Followers, Top Songs, Discography) ──

    pub(super) fn render_artist_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let (_cols, card_w) = self.responsive_card_size(164.0, 208.0, 16.0);

        if self.artist_loading {
            return div()
                .w_full()
                .px(px(pad_x))
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child("Loading Artist..."),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(color(TEXT_MUTED))
                        .child("Fetching discography, top songs, and stats"),
                )
                .into_any_element();
        }

        let Some(artist) = self.active_artist.clone() else {
            return div()
                .w_full()
                .px(px(pad_x))
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.0))
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child("Artist unavailable"),
                )
                .child(
                    self.render_secondary_btn("artist-err-back", "Go Back", None)
                        .h(px(36.0))
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.go_back(cx);
                        })),
                )
                .into_any_element();
        };

        let banner_img = artist
            .banner_url
            .as_deref()
            .and_then(|u| self.image_cache.get(u))
            .cloned();
        let top_queue: Vec<ApiTrack> = artist.top_songs.iter().map(|(_, t)| t.clone()).collect();
        let first_song = top_queue.first().cloned();
        let play_q = top_queue.clone();
        let shuf_q = top_queue.clone();

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(30.0))
            // 1. Cinematic Artist Hero Banner
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(276.0))
                    .rounded(px(22.0))
                    .overflow_hidden()
                    .bg(color(0x18181B))
                    .shadow(vec![make_shadow(0x111114, 0.16, 10.0, 28.0)])
                    // Background Banner Art (with matching 22px radius so corners stay crisp!)
                    .when_some(banner_img, |d, img_data| {
                        d.child(
                            img(img_data)
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(px(22.0))
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    // Smooth Seamless Dark Gradient Scrim with matching 22px radius
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(22.0))
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(color_alpha(0x0B0B0F2E), 0.0),
                                linear_color_stop(color_alpha(0x0B0B0FD8), 1.0),
                            )),
                    )
                    // Foreground Banner Content
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .p(px(28.0))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .px(px(10.0))
                                            .py(px(4.0))
                                            .rounded_full()
                                            .bg(color_alpha(0xFFFFFF22))
                                            .border_1()
                                            .border_color(color_alpha(0xFFFFFF30))
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(TEXT_ON_BRAND))
                                            .child("ARTIST"),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_end()
                                    .justify_between()
                                    .gap(px(16.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(240.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(10.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .whitespace_nowrap()
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .font_family(FONT_DISPLAY)
                                                    .text_size(px(44.0))
                                                    .line_height(px(48.0))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(color(TEXT_ON_BRAND))
                                                    .child(artist.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .flex_wrap()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .when_some(
                                                        artist.monthly_listeners.clone(),
                                                        |d, ml| {
                                                            d.child(
                                                                div()
                                                                    .px(px(12.0))
                                                                    .py(px(5.0))
                                                                    .rounded_full()
                                                                    .bg(color_alpha(0xFFFFFF22))
                                                                    .text_size(px(12.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::MEDIUM,
                                                                    )
                                                                    .text_color(color(
                                                                        TEXT_ON_BRAND,
                                                                    ))
                                                                    .child(ml),
                                                            )
                                                        },
                                                    )
                                                    .when_some(
                                                        artist.subscribers.clone(),
                                                        |d, subs| {
                                                            let label = if subs
                                                                .to_lowercase()
                                                                .contains("subscriber")
                                                                || subs
                                                                    .to_lowercase()
                                                                    .contains("follower")
                                                            {
                                                                subs
                                                            } else {
                                                                format!("{subs} followers")
                                                            };
                                                            d.child(
                                                                div()
                                                                    .px(px(12.0))
                                                                    .py(px(5.0))
                                                                    .rounded_full()
                                                                    .bg(color_alpha(0xFFFFFF18))
                                                                    .text_size(px(12.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::MEDIUM,
                                                                    )
                                                                    .text_color(color_alpha(
                                                                        0xFFFFFFDC,
                                                                    ))
                                                                    .child(label),
                                                            )
                                                        },
                                                    ),
                                            ),
                                    )
                                    .when(!top_queue.is_empty(), |d| {
                                        let first_p = first_song.clone();
                                        let first_r = first_song.clone();
                                        d.child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(10.0))
                                                .child(
                                                    self.render_primary_btn(
                                                        "artist-play-all",
                                                        "Play",
                                                        Some("icons/play.svg"),
                                                    )
                                                    .h(px(40.0))
                                                    .px(px(20.0))
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _win, cx| {
                                                            if let Some(t) = first_p.clone() {
                                                                this.play_track(
                                                                    t,
                                                                    Some(play_q.clone()),
                                                                    cx,
                                                                );
                                                            }
                                                        },
                                                    )),
                                                )
                                                .child(
                                                    div()
                                                        .id("artist-shuffle-btn")
                                                        .h(px(40.0))
                                                        .px(px(16.0))
                                                        .rounded(px(12.0))
                                                        .bg(color_alpha(0xFFFFFF22))
                                                        .border_1()
                                                        .border_color(color_alpha(0xFFFFFF38))
                                                        .hover(|s| s.bg(color_alpha(0xFFFFFF34)))
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(8.0))
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            move |this, _ev, _win, cx| {
                                                                this.play_shuffled(
                                                                    shuf_q.clone(),
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(
                                                            svg()
                                                                .path("icons/shuffle.svg")
                                                                .size(px(14.0))
                                                                .text_color(color(TEXT_ON_BRAND)),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(13.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_ON_BRAND))
                                                                .child("Shuffle"),
                                                        ),
                                                )
                                                .when_some(first_r, |d, seed| {
                                                    d.child(
                                                        div()
                                                            .id("artist-radio-btn")
                                                            .h(px(40.0))
                                                            .px(px(16.0))
                                                            .rounded(px(12.0))
                                                            .bg(color_alpha(0xFFFFFF22))
                                                            .border_1()
                                                            .border_color(color_alpha(0xFFFFFF38))
                                                            .hover(|s| {
                                                                s.bg(color_alpha(0xFFFFFF34))
                                                            })
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .gap(px(8.0))
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.start_track_radio(
                                                                        seed.clone(),
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                svg()
                                                                    .path("icons/radio.svg")
                                                                    .size(px(14.0))
                                                                    .text_color(color(
                                                                        TEXT_ON_BRAND,
                                                                    )),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(13.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(
                                                                        TEXT_ON_BRAND,
                                                                    ))
                                                                    .child("Radio"),
                                                            ),
                                                    )
                                                }),
                                        )
                                    }),
                            ),
                    ),
            )
            // 2. Top Songs
            .when(!top_queue.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Top Songs"),
                        )
                        .child(
                            div().flex().flex_col().gap(px(2.0)).children(
                                top_queue.iter().enumerate().map(|(i, t)| {
                                    self.render_track_row(
                                        "artist-top",
                                        i,
                                        t.clone(),
                                        top_queue.clone(),
                                        None,
                                        cx,
                                    )
                                }),
                            ),
                        ),
                )
            })
            // 3. Albums
            .when(!artist.albums.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Albums"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(16.0))
                                .children(artist.albums.iter().enumerate().map(|(i, al)| {
                                    self.render_album_card("artist-alb", i, al, card_w, cx)
                                })),
                        ),
                )
            })
            // 4. Singles & EPs
            .when(!artist.singles.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Singles & EPs"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(16.0))
                                .children(artist.singles.iter().enumerate().map(|(i, al)| {
                                    self.render_album_card("artist-sgl", i, al, card_w, cx)
                                })),
                        ),
                )
            })
            // 5. Featured Playlists
            .when(!artist.playlists.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Featured On"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(16.0))
                                .children(artist.playlists.iter().enumerate().map(|(i, pl)| {
                                    self.render_ext_playlist_card("artist-pl", i, pl, card_w, cx)
                                })),
                        ),
                )
            })
            // 6. Fans Might Also Like (Related Artists)
            .when(!artist.related_artists.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Fans Might Also Like"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(16.0))
                                .children(artist.related_artists.iter().enumerate().map(
                                    |(i, ra)| {
                                        self.render_artist_card("artist-rel", i, ra, card_w, cx)
                                    },
                                )),
                        ),
                )
            })
            // 7. About / Bio
            .when_some(artist.description.clone(), |d, bio| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("About"),
                        )
                        .child(
                            div()
                                .w_full()
                                .p(px(20.0))
                                .rounded(px(18.0))
                                .bg(color(BG_ALABASTER))
                                .border_1()
                                .border_color(color(BORDER_SUBTLE))
                                .text_size(px(13.5))
                                .line_height(px(21.0))
                                .text_color(color(TEXT_SECONDARY))
                                .child(bio),
                        ),
                )
            })
            .into_any_element()
    }

    // ─── Page 2c: Dedicated Album & External Playlist Page ──────────────────────

    pub(super) fn render_collection_page(&self, is_album: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let kind_label = if is_album { "ALBUM" } else { "PLAYLIST" };

        if self.collection_loading {
            return div()
                .w_full()
                .px(px(pad_x))
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child(if is_album {
                            "Loading Album..."
                        } else {
                            "Loading Playlist..."
                        }),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(color(TEXT_MUTED))
                        .child("Fetching full tracklist"),
                )
                .into_any_element();
        }

        let Some(col) = self.active_collection.clone() else {
            return div()
                .w_full()
                .px(px(pad_x))
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.0))
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child(if is_album {
                            "Album unavailable"
                        } else {
                            "Playlist unavailable"
                        }),
                )
                .child(
                    self.render_secondary_btn("col-err-back", "Go Back", None)
                        .h(px(36.0))
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.go_back(cx);
                        })),
                )
                .into_any_element();
        };

        let tracks: Vec<ApiTrack> = col.tracks.iter().map(|(_, t)| t.clone()).collect();
        let first_track = tracks.first().cloned();
        let play_q = tracks.clone();
        let shuf_q = tracks.clone();

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            // Header Card
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(26.0))
                    .child(
                        div()
                            .rounded(px(20.0))
                            .shadow(vec![make_shadow(0x111114, 0.16, 10.0, 26.0)])
                            .child(self.render_cover(col.cover_url.as_deref(), 184.0, 20.0)),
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
                                    .child(kind_label),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(34.0))
                                    .line_height(px(38.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child(col.title.clone()),
                            )
                            // Clickable Artist Pill + Metadata
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(10.0))
                                    .when_some(col.artist_name.clone(), |d, aname| {
                                        if let Some(abid) = col.artist_browse_id.clone() {
                                            d.child(
                                                div()
                                                    .id("col-artist-link")
                                                    .px(px(10.0))
                                                    .py(px(4.0))
                                                    .rounded_full()
                                                    .bg(color(BG_SUBTLE))
                                                    .hover(|s| s.bg(color(BRAND_TINT)))
                                                    .text_size(px(13.0))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _win, cx| {
                                                            this.open_artist(abid.clone(), cx);
                                                        },
                                                    ))
                                                    .child(aname),
                                            )
                                        } else {
                                            d.child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child(aname),
                                            )
                                        }
                                    })
                                    .when(!col.subtitle.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_size(px(13.0))
                                                .text_color(color(TEXT_SECONDARY))
                                                .child(col.subtitle.clone()),
                                        )
                                    })
                                    .when_some(col.second_subtitle.clone(), |d, s2| {
                                        d.child(
                                            div()
                                                .text_size(px(12.5))
                                                .text_color(color(TEXT_MUTED))
                                                .child(format!("•  {s2}")),
                                        )
                                    }),
                            )
                            // Action Row
                            .when(!tracks.is_empty(), |d| {
                                let first_p = first_track.clone();
                                let first_r = first_track.clone();
                                d.child(
                                    div()
                                        .pt(px(8.0))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            self.render_primary_btn(
                                                "col-play-all",
                                                "Play All",
                                                Some("icons/play.svg"),
                                            )
                                            .h(px(38.0))
                                            .px(px(18.0))
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                if let Some(t) = first_p.clone() {
                                                    this.play_track(t, Some(play_q.clone()), cx);
                                                }
                                            })),
                                        )
                                        .child(
                                            self.render_secondary_btn(
                                                "col-shuffle-all",
                                                "Shuffle",
                                                Some("icons/shuffle.svg"),
                                            )
                                            .h(px(38.0))
                                            .px(px(16.0))
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.play_shuffled(shuf_q.clone(), cx);
                                            })),
                                        )
                                        .when_some(first_r, |d, seed| {
                                            d.child(
                                                self.render_secondary_btn(
                                                    "col-radio-btn",
                                                    "Radio",
                                                    Some("icons/radio.svg"),
                                                )
                                                .h(px(38.0))
                                                .px(px(16.0))
                                                .on_click(cx.listener(
                                                    move |this, _ev, _win, cx| {
                                                        this.start_track_radio(seed.clone(), cx);
                                                    },
                                                )),
                                            )
                                        }),
                                )
                            }),
                    ),
            )
            // Tracklist
            .child(if tracks.is_empty() {
                div()
                    .p(px(24.0))
                    .rounded(px(16.0))
                    .bg(color(BG_ALABASTER))
                    .text_size(px(13.5))
                    .text_color(color(TEXT_MUTED))
                    .child("No playable tracks found in this collection.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(tracks.iter().enumerate().map(|(i, t)| {
                        self.render_track_row("col-trk", i, t.clone(), tracks.clone(), None, cx)
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }
}
