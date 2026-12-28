use super::*;
use crate::art::{Tint, woven};
use crate::theme::{ACCENT_DISPLAY, ACCENT_INK, current_accent_rgb};
use std::rc::Rc;

impl HomeView {
    // ─── Page 1: Full-Width Editorial Home Studio ───────────────────────────────

    pub(super) fn render_home_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self
            .user
            .display_name
            .as_deref()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(&self.user.username)
            .split_whitespace()
            .next()
            .unwrap_or("Loom")
            .to_string();
        let pad_x = self.page_pad_x();
        let usable = self.content_width() - pad_x * 2.0;
        let cols = if usable >= 1180.0 { 3usize } else { 2usize };
        let mix_w = ((usable - 14.0 * 4.0) / 5.0).clamp(132.0, 240.0).floor();

        let mixes = &self.daily.mixes;
        let picks: Vec<ApiTrack> = self.picks.iter().map(|p| p.track.clone()).collect();
        let shown = picks.len().min(cols * 4);
        let per_col = shown.div_ceil(cols).max(1);
        // Discoveries that are not already among the quick picks above.
        let mut more: Vec<ApiTrack> = self
            .daily
            .fresh
            .iter()
            .map(|f| &f.track)
            .filter(|t| !picks.iter().any(|p| p.id == t.id))
            .take(16)
            .cloned()
            .collect();
        if more.is_empty() {
            more = self.recommendations.clone();
        }
        let subtitle = self.home_subtitle();
        let (mixes_rev, picks_rev) = (self.mixes_rev, self.picks_rev);
        let title = |t: String, c: u32| {
            div()
                .font_family(FONT_DISPLAY)
                .text_size(px(88.0))
                .line_height(px(82.0))
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .whitespace_nowrap()
                .text_color(color(c))
                .child(t)
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(362.0))
                    .overflow_hidden()
                    .child(
                        img(woven("hero", 945.0, 360.0, Tint::Thread([current_accent_rgb(); 4])))
                            .absolute()
                            .top_0()
                            .right_0()
                            .w(px(945.0))
                            .h(px(360.0))
                            .with_animation(
                                "hero-in",
                                Animation::new(Duration::from_millis(900)),
                                |el, t| {
                                    let ease = 1.0 - (1.0 - t).powi(4);
                                    el.opacity(ease).right(px((ease - 1.0) * 90.0))
                                },
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .px(px(pad_x))
                            .pt(px(64.0))
                            .flex()
                            .flex_col()
                            .items_start()
                            .child(motion::rise("hero-1", 0, title("Your mix,".into(), TEXT_PRIMARY)))
                            .child(motion::rise("hero-2", 2, title(name, ACCENT_DISPLAY)))
                            .child(motion::rise(
                                "hero-3",
                                4,
                                div()
                                    .mt(px(14.0))
                                    .max_w(px(330.0))
                                    .text_size(px(15.0))
                                    .line_height(px(21.0))
                                    .text_color(color(TEXT_SECONDARY))
                                    .child(subtitle),
                            ))
                            .child(motion::rise(
                                "hero-4",
                                6,
                                div()
                                    .mt(px(16.0))
                                    .flex()
                                    .flex_row()
                                    .gap(px(8.0))
                                    .child(
                                        self.render_primary_btn("home-quick-play", "Play mix", Some("icons/play.svg"))
                                            .on_click(cx.listener(|this, _ev, _win, cx| this.play_todays_mix(cx))),
                                    )
                                    .child(
                                        self.render_icon_btn("home-radio-btn", "icons/radio.svg", "Start radio")
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                let seed = this
                                                    .recent_tracks
                                                    .first()
                                                    .or_else(|| this.recommendations.first())
                                                    .cloned();
                                                match seed {
                                                    Some(seed) => this.start_track_radio(seed, cx),
                                                    None => this.navigate(Page::Search, cx),
                                                }
                                            })),
                                    )
                                    .child(
                                        self.render_icon_btn("home-studio-btn", "icons/sliders.svg", "Studio")
                                            .on_click(cx.listener(|this, _ev, _win, cx| this.toggle_tray(cx))),
                                    ),
                            )),
                    ),
            )
            .when(!mixes.is_empty() || self.mixes_loading, |d| {
                d.child(
                    div()
                        .px(px(pad_x))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(self.render_section_heading("Daily", "mixes"))
                        .child(if mixes.is_empty() {
                            div().flex().flex_row().gap(px(14.0)).children((0..5).map(|i| {
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(motion::placeholder(format!("mix-wait-{i}"), i, mix_w, mix_w, 10.0))
                                    .child(div().mt(px(13.0)).child(motion::placeholder(
                                        format!("mix-wait-t-{i}"),
                                        i,
                                        mix_w * 0.62,
                                        13.0,
                                        5.0,
                                    )))
                                    .child(div().mt(px(7.0)).child(motion::placeholder(
                                        format!("mix-wait-s-{i}"),
                                        i,
                                        mix_w * 0.85,
                                        11.0,
                                        5.0,
                                    )))
                            }))
                        } else {
                            div().flex().flex_row().gap(px(14.0)).children(mixes.iter().enumerate().map(|(i, m)| {
                                let number = m.number;
                                motion::rise(
                                    format!("mix-{mixes_rev}-{number}"),
                                    3 + i * 2,
                                    self.render_shelf_card(
                                        format!("home-mix-{number}"),
                                        img(woven(mixes_view::mix_art(number), mix_w, mix_w, Tint::None))
                                            .size(px(mix_w))
                                            .rounded(px(10.0)),
                                        mixes_view::mix_title(m),
                                        m.blurb.clone(),
                                        mix_w,
                                        shell::CardPlay::Button(Rc::new(move |this, cx| this.play_mix(number, cx))),
                                        cx,
                                    )
                                    .on_click(cx.listener(move |this, _ev, _win, cx| this.open_mix(number, cx))),
                                )
                            }))
                        }),
                )
            })
            .when(shown > 0, |d| {
                d.child(
                    div()
                        .px(px(pad_x))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(self.render_section_heading("Quick", "picks"))
                                .child(
                                    self.render_icon_btn("home-new-picks", "icons/repeat.svg", "New picks")
                                        .on_click(cx.listener(|this, _ev, _win, cx| this.new_picks(cx))),
                                ),
                        )
                        .child(div().ml(px(-10.0)).flex().flex_row().gap(px(18.0)).children((0..cols).map(|c| {
                            div().flex_1().min_w_0().flex().flex_col().gap(px(2.0)).children(
                                (c * per_col..((c + 1) * per_col).min(shown)).map(|i| {
                                    motion::rise(
                                        format!("pick-{picks_rev}-{i}"),
                                        c * 2 + i % per_col,
                                        self.render_compact_track_cell(
                                            "home-pick",
                                            i,
                                            picks[i].clone(),
                                            picks.clone(),
                                            Some(self.picks[i].why.clone()),
                                            cx,
                                        ),
                                    )
                                }),
                            )
                        }))),
                )
            })
            .when(!self.recent_tracks.is_empty(), |d| {
                d.child(self.render_track_shelf("home-rec-card", "Recently", "played", &self.recent_tracks, cx))
            })
            .when(more.len() > 3, |d| {
                d.child(self.render_track_shelf("home-sug", "More for", "you", &more, cx))
            })
    }

    /// Horizontal, scrollable shelf of covers that fades into the panel edge.
    fn render_track_shelf(
        &self,
        id: &'static str,
        lead: &str,
        accent: &str,
        tracks: &[ApiTrack],
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let pad_x = self.page_pad_x();
        let clear: gpui::Hsla = color(BG_WHITE).into();
        let queue = Rc::new(tracks.to_vec());
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(div().px(px(pad_x)).child(self.render_section_heading(lead, accent)))
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(
                        div()
                            .id(id)
                            .w_full()
                            .overflow_x_scroll()
                            .restrict_scroll_to_axis()
                            .flex()
                            .flex_row()
                            .gap(px(16.0))
                            .px(px(pad_x))
                            // Room for a lifted cover.
                            .pt(px(6.0))
                            .children(tracks.iter().take(16).enumerate().map(|(i, track)| {
                                let (t_play, t_rc, q) = (track.clone(), track.clone(), queue.clone());
                                self.render_shelf_card(
                                    format!("{id}-{i}"),
                                    self.render_cover(track.cover_url.as_deref(), 168.0, 10.0),
                                    track.title.clone(),
                                    track.artist_line(),
                                    168.0,
                                    shell::CardPlay::Card,
                                    cx,
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, ev: &MouseDownEvent, _win, cx| {
                                        cx.stop_propagation();
                                        this.open_track_menu(t_rc.clone(), ev.position, None, cx);
                                    }),
                                )
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.play_track(t_play.clone(), Some(q.to_vec()), cx);
                                }))
                            })),
                    )
                    .child(
                        div().absolute().top_0().right_0().w(px(56.0)).h_full().bg(linear_gradient(
                            90.0,
                            linear_color_stop(clear.opacity(0.0), 0.0),
                            linear_color_stop(clear, 1.0),
                        )),
                    ),
            )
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
            .rounded(px(14.0))
            .hover(|s| s.bg(color(BG_ALABASTER)))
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
            .rounded(px(14.0))
            .hover(|s| s.bg(color(BG_ALABASTER)))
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
            .rounded(px(14.0))
            .hover(|s| s.bg(color(BG_ALABASTER)))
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

        let genres: [(&str, &str); 10] = [
            ("Hip-Hop", "g_rap"),
            ("R&B", "g_rnb"),
            ("Electronic", "g_electronic"),
            ("Pop", "g_pop"),
            ("Indie", "g_indie"),
            ("Rock", "g_rock"),
            ("Jazz", "g_jazz"),
            ("Classical", "g_classical"),
            ("Chill", "g_chill"),
            ("Focus", "g_focus"),
        ];
        let genre_w = {
            let usable = self.content_width() - pad_x * 2.0;
            let cols = (usable / 170.0).floor().clamp(3.0, 5.0);
            ((usable - 12.0 * (cols - 1.0)) / cols).floor()
        };

        let search_tabs: [(SearchTab, &str); 5] = [
            (SearchTab::All, "All"),
            (SearchTab::Songs, "Songs"),
            (SearchTab::Artists, "Artists"),
            (SearchTab::Albums, "Albums"),
            (SearchTab::Playlists, "Playlists"),
        ];
        let tab_rev = self.search_tab_rev;

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .when(!self.recent_searches.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(2.0))
                        .child(
                            div()
                                .mr(px(8.0))
                                .text_size(px(13.0))
                                .text_color(color(TEXT_MUTED))
                                .child("Recent"),
                        )
                        .children(self.recent_searches.iter().enumerate().map(|(i, q)| {
                            let q_run = q.clone();
                            self.render_chip(format!("rec-q-{i}"), q, false)
                                .px(px(10.0))
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.run_search_query(q_run.clone(), cx);
                                }))
                        }))
                        .child(
                            self.render_chip("rec-q-clear".into(), "Clear", false)
                                .px(px(10.0))
                                .text_color(color(ACCENT_INK))
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.recent_searches.clear();
                                    cx.notify();
                                })),
                        ),
                )
            })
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
                                .child(self.render_section_heading("Your", "artists"))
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
                            .gap(px(16.0))
                            .child(self.render_section_heading("Browse by", "genre"))
                            .child(div().flex().flex_row().flex_wrap().gap(px(12.0)).children(
                                genres.into_iter().enumerate().map(|(i, (genre, art))| {
                                    let q = genre.to_string();
                                    div()
                                        .id(ElementId::Name(format!("genre-pill-{i}").into()))
                                        .relative()
                                        .w(px(genre_w))
                                        .h(px(104.0))
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.9))
                                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                                            this.browse_genre(q.clone(), cx);
                                        }))
                                        .child(
                                            img(woven(art, genre_w, 104.0, Tint::None))
                                                .absolute()
                                                .inset_0()
                                                .w(px(genre_w))
                                                .h(px(104.0))
                                                .rounded(px(10.0)),
                                        )
                                        .child(
                                            div()
                                                .absolute()
                                                .left(px(14.0))
                                                .bottom(px(11.0))
                                                .text_size(px(17.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(color(TEXT_ON_BRAND))
                                                .child(genre),
                                        )
                                }),
                            )),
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
                                .child(div().flex().flex_row().gap(px(4.0)).children(
                                    search_tabs.into_iter().map(|(tab, label)| {
                                        self.render_chip(format!("srch-tab-{label}"), label, self.search_tab == tab)
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                if this.search_tab != tab {
                                                    this.search_tab = tab;
                                                    this.search_tab_rev = this.search_tab_rev.wrapping_add(1);
                                                    cx.notify();
                                                }
                                            }))
                                    }),
                                )),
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
let top_tone = self.cover_stops(
&format!("top:{}", top.id),
&top.cover_url.iter().cloned().collect::<Vec<_>>(),
);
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
                                                            .child(self.render_section_heading("Top", "result"))
                                                            .child(
                                                                div()
                                                                    .id("search-top-result-card")
                                                                    .flex_1()
                                                                    .p(px(22.0))
                                                                    .rounded(px(14.0))
.bg(linear_gradient(
150.0,
linear_color_stop(crate::theme::raw_color(crate::theme::darken(top_tone[0], 0.30)), 0.0),
linear_color_stop(crate::theme::raw_color(crate::theme::darken(top_tone[0], 0.72)), 1.0),
))
.hover(|s| s.opacity(0.96))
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
                                                                            .rounded(px(10.0))
                                                                            .shadow(vec![make_shadow(
                                                                                0x111114, 0.14, 8.0,
                                                                                22.0,
                                                                            )])
                                                                            .w(px(148.0))
                                                                            .child(self.render_cover(
                                                                                top_cov.as_deref(),
                                                                                148.0,
10.0,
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
                                                                                    .text_size(px(32.0))
.line_height(px(38.0))
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::EXTRA_BOLD,
                                                                                    )
                                                                                    .text_color(color(
                                                                                        TEXT_ON_BRAND,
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
                                                                                    color_alpha(0xFFFFFFCC),
color(TEXT_ON_BRAND),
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
                                                                    .child(self.render_section_heading("Songs", ""))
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
                                                                                    .text_color(color(crate::theme::ACCENT_INK))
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
                                                                                    None,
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
                                                            .child(self.render_section_heading("Artists", ""))
                                                            .when(self.search_bundle.artists.len() > 6, |d| {
                                                                d.child(
                                                                    div()
                                                                        .id("srch-all-art-more")
                                                                        .text_size(px(12.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(color(crate::theme::ACCENT_INK))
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
                                                            .child(self.render_section_heading("Albums", ""))
                                                            .when(self.search_bundle.albums.len() > 6, |d| {
                                                                d.child(
                                                                    div()
                                                                        .id("srch-all-alb-more")
                                                                        .text_size(px(12.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(color(crate::theme::ACCENT_INK))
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
                                                            .child(self.render_section_heading("Playlists", ""))
                                                            .when(self.search_bundle.playlists.len() > 6, |d| {
                                                                d.child(
                                                                    div()
                                                                        .id("srch-all-pl-more")
                                                                        .text_size(px(12.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(color(crate::theme::ACCENT_INK))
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
                                                    .child(self.render_section_heading("More", "songs"))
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
                .child(self.render_section_heading("Loading", "artist..."))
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
                .child(self.render_section_heading("Artist", "unavailable"))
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
                    .rounded(px(14.0))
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
                                .rounded(px(14.0))
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    // Smooth Seamless Dark Gradient Scrim with matching 22px radius
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(14.0))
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
                            .justify_end()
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
                                                    .text_size(px(72.0))
                                                    .line_height(px(80.0))
                                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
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
                        .child(self.render_section_heading("Top", "songs"))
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
                        .child(self.render_section_heading("Albums", ""))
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
                        .child(self.render_section_heading("Singles", "& eps"))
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
                        .child(self.render_section_heading("Featured", "on"))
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
                        .child(self.render_section_heading("Fans", "might also like"))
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
                        .child(self.render_section_heading("About", ""))
                        .child(
                            div()
                                .w_full()
                                .p(px(20.0))
                                .rounded(px(14.0))
                                .bg(color(BG_ALABASTER))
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
            .relative()
            .pt(px(140.0))
            .pb(px(28.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            .child(self.render_woven_band(self.cover_stops(
                &format!("col:{}", col.title),
                &col.cover_url.iter().cloned().collect::<Vec<_>>(),
            )))
            // Header Card
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .relative()
                    .items_end()
                    .gap(px(26.0))
                    .child(
                        div()
                            .rounded(px(14.0))
                            .p(px(5.0))
                            .bg(color(BG_WHITE))
                            .shadow(vec![make_shadow(0x111114, 0.20, 12.0, 32.0)])
                            .child(self.render_cover(col.cover_url.as_deref(), 196.0, 10.0)),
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
                                    .w_full()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(if col.title.chars().count() > 20 { 38.0 } else { 56.0 }))
                                    .line_height(px(if col.title.chars().count() > 20 { 42.0 } else { 60.0 }))
                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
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
                                                "Play all",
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
                    .p(px(6.0))
                    .rounded(px(14.0))
                    .bg(color(BG_ALABASTER))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(tracks.iter().enumerate().map(|(i, t)| {
                        motion::rise(
                            format!("col-{i}"),
                            i,
                            self.render_track_row("col-trk", i, t.clone(), tracks.clone(), None, cx),
                        )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }
}
