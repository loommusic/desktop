use super::shell::raised;
use super::*;
use crate::art::{Tint, woven};
use crate::theme::{ACCENT_INK, ON_ACCENT, accent_deep_rgb, current_accent_rgb, on_accent_for, raw_color};

impl HomeView {
    /// Space used by the songs kept on this computer, and what may be done about it.
    fn render_discord_setting(&self, cx: &mut Context<Self>) -> gpui::Div {
        let on = crate::discord::enabled();
        div()
            .p(px(22.0))
            .rounded(px(14.0))
            .bg(color(BG_ALABASTER))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .size(px(40.0))
                    .flex_shrink_0()
                    .rounded(px(10.0))
                    .bg(raw_color(crate::theme::DISCORD_BG))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(svg().path("icons/discord.svg").size(px(21.0)).text_color(raw_color(0xFFFFFF))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child("Discord status"),
                    )
                    .child(
                        div().text_size(px(12.5)).line_height(px(18.0)).text_color(color(TEXT_MUTED)).child(
                            "Shows the song you are playing on your Discord profile, with a link to Loom. The Discord app must be open.",
                        ),
                    ),
            )
            .child(
                div()
                    .id("discord-toggle")
                    .relative()
                    .flex_shrink_0()
                    .w(px(46.0))
                    .h(px(26.0))
                    .rounded_full()
                    .bg(if on { color(BRAND_PRIMARY) } else { color(0xD2D2DC) })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        crate::discord::set_enabled(!on);
                        this.sync_discord(true);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .absolute()
                            .top(px(3.0))
                            .left(px(3.0))
                            .size(px(20.0))
                            .rounded_full()
                            .bg(color(BG_WHITE))
                            .shadow(vec![make_shadow(0x111114, 0.16, 1.5, 4.0)])
                            .with_spring(
                                "discord-knob",
                                SpringAnimation::new(SpringConfig::new(480.0, 28.0, 1.0)).to(if on { 20.0 } else { 0.0 }),
                                |el, x| el.left(px(3.0 + x)),
                            ),
                    ),
            )
    }

    fn render_cache_settings(&self, cx: &mut Context<Self>) -> gpui::Div {
        const STEP: f32 = 64.0;
        const THREAD: u32 = 0xFFEBD9;
        let limit = audio_cache::limit();
        let on = audio_cache::save_ahead();
        let n = self.cached_tracks.len();
        let songs = format!("{n} song{}", if n == 1 { "" } else { "s" });
        let ahead = audio_cache::ahead_bytes().min(self.cached_bytes);
        let played = self.cached_bytes - ahead;
        let limit_idx = audio_cache::LIMITS.iter().position(|l| *l == limit).unwrap_or(1);
        let sure = self.confirm_clear_cache && n > 0;

        let card = || {
            div()
                .p(px(22.0))
                .rounded(px(14.0))
                .bg(color(BG_ALABASTER))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(24.0))
        };
        let text = |title: &'static str, note: String| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child(title),
                )
                .child(div().text_size(px(12.5)).line_height(px(18.0)).text_color(color(TEXT_MUTED)).child(note))
        };
        let accent = raw_color(current_accent_rgb());
        let thread = raw_color(THREAD);
        let segment = |bytes: u64, fill| {
            let share = (bytes as f64 / limit.max(1) as f64).min(1.0) as f32;
            div().h_full().w(gpui::relative(share)).when(bytes > 0, |d| d.min_w(px(8.0))).rounded_full().bg(fill)
        };
        let legend = |fill, label: &'static str, bytes: u64| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .text_size(px(12.5))
                .text_color(thread)
                .child(div().size(px(8.0)).rounded_full().bg(fill))
                .child(format!("{label} {}", audio_cache::format_size(bytes)))
        };

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .pb(px(6.0))
                    .font_family(FONT_DISPLAY)
                    .text_size(px(30.0))
                    .line_height(px(36.0))
                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                    .text_color(color(TEXT_PRIMARY))
                    .child("Cache"),
            )
            // The cloth of the Cached Songs cover, spread over the whole card.
            .child(
                div()
                    .h(px(204.0))
                    .rounded(px(18.0))
                    .overflow_hidden()
                    .bg(raw_color(accent_deep_rgb()))
                    .flex()
                    .flex_row()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .p(px(24.0))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .font_family(FONT_DISPLAY)
                                            .text_size(px(50.0))
                                            .line_height(px(54.0))
                                            .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                            .text_color(thread)
                                            .child(audio_cache::format_size(self.cached_bytes)),
                                    )
                                    .child(
                                        div().text_size(px(14.0)).text_color(thread).opacity(0.8).child(format!(
                                            "{songs}, out of {} allowed",
                                            audio_cache::format_size(limit)
                                        )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .h(px(8.0))
                                            .w_full()
                                            .rounded_full()
                                            .overflow_hidden()
                                            .bg(thread.opacity(0.16))
                                            .flex()
                                            .flex_row()
                                            .gap(px(2.0))
                                            .child(segment(played, accent))
                                            .child(segment(ahead, thread)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .gap(px(18.0))
                                            .child(legend(accent, "Played", played))
                                            .child(legend(thread, "Saved ahead", ahead)),
                                    ),
                            ),
                    )
                    .child(
                        img(woven("saved", 204.0, 204.0, Tint::Over(accent_deep_rgb())))
                            .size(px(204.0))
                            .flex_shrink_0()
                            .rounded_r(px(18.0)),
                    ),
            )
            .child(
                card()
                    .child(text("Save songs ahead", "Loom guesses what you will play next from your quick picks, mixes and recent likes, and gets it ready.".into()))
                    .child(
                        div()
                            .id("cache-ahead")
                            .relative()
                            .flex_shrink_0()
                            .w(px(46.0))
                            .h(px(26.0))
                            .rounded_full()
                            .bg(if on { color(BRAND_PRIMARY) } else { color(0xD2D2DC) })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                audio_cache::set_save_ahead(!on);
                                if !on {
                                    this.start_saving_ahead(cx);
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .absolute()
                                    .top(px(3.0))
                                    .left(px(3.0))
                                    .size(px(20.0))
                                    .rounded_full()
                                    .bg(color(BG_WHITE))
                                    .shadow(vec![make_shadow(0x111114, 0.16, 1.5, 4.0)])
                                    .with_spring(
                                        "cache-ahead-knob",
                                        SpringAnimation::new(SpringConfig::new(480.0, 28.0, 1.0))
                                            .to(if on { 20.0 } else { 0.0 }),
                                        |el, x| el.left(px(3.0 + x)),
                                    ),
                            ),
                    ),
            )
            .child(
                card()
                    .child(text("Space limit", "When it is full, the songs you play least make room for new ones.".into()))
                    .child(
                        div()
                            .relative()
                            .flex_shrink_0()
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
                                    .w(px(STEP))
                                    .h(px(30.0))
                                    .rounded(px(8.0))
                                    .bg(raised())
                                    .shadow(vec![make_shadow(0x111114, 0.08, 1.5, 4.0)])
                                    .with_spring(
                                        "cache-limit-pill",
                                        SpringAnimation::new(SpringConfig::new(440.0, 30.0, 1.0))
                                            .to(limit_idx as f32 * STEP),
                                        |el, x| el.left(px(3.0 + x)),
                                    ),
                            )
                            .children(audio_cache::LIMITS.map(|l| {
                                let active = l == limit;
                                div()
                                    .id(ElementId::Name(format!("cache-limit-{l}").into()))
                                    .relative()
                                    .w(px(STEP))
                                    .h(px(30.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_size(px(12.5))
                                    .font_weight(if active { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::MEDIUM })
                                    .text_color(color(if active { TEXT_PRIMARY } else { TEXT_SECONDARY }))
                                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                                        audio_cache::set_limit(l);
                                        this.sync_cached(cx);
                                    }))
                                    .child(audio_cache::format_size(l))
                            })),
                    ),
            )
            .child(
                card()
                    .child(text(
                        "Clear the cache",
                        if n == 0 {
                            "Nothing is saved on this computer yet.".into()
                        } else if sure {
                            format!("This removes {songs} from this computer. Your likes and playlists stay.")
                        } else {
                            format!("Frees {}. Your likes and playlists stay.", audio_cache::format_size(self.cached_bytes))
                        },
                    ))
                    .when(sure, |d| {
                        d.child(self.render_secondary_btn("cache-clear-no", "Keep them", None).flex_shrink_0().on_click(
                            cx.listener(|this, _ev, _win, cx| {
                                this.confirm_clear_cache = false;
                                cx.notify();
                            }),
                        ))
                    })
                    .when(n > 0, |d| {
                        d.child(
                            div()
                                .id("cache-clear")
                                .flex_shrink_0()
                                .h(px(38.0))
                                .px(px(16.0))
                                .rounded(px(10.0))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.88))
                                .bg(if sure { raw_color(0xD92D20) } else { raw_color(0xD92D20).opacity(0.1) })
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(if sure { raw_color(0xFFFFFF) } else { color(DANGER) })
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    if sure {
                                        audio_cache::clear();
                                        this.sync_cached(cx);
                                        this.show_toast("Cache cleared", false, cx);
                                    }
                                    this.confirm_clear_cache = !sure;
                                    cx.notify();
                                }))
                                .child(svg().path("icons/trash.svg").size(px(14.0)).text_color(if sure {
                                    raw_color(0xFFFFFF)
                                } else {
                                    color(DANGER)
                                }))
                                .child(if sure { "Remove all" } else { "Clear" }),
                        )
                    }),
            )
    }

    // ─── Page 7: Editorial Magazine Wrapped Showcase (Zero SaaS KPI Boxes!) ─────

    pub(super) fn render_wrapped_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let periods: [(&'static str, &'static str); 5] = [
            ("7d", "7 Days"),
            ("30d", "30 Days"),
            ("90d", "90 Days"),
            ("1y", "1 Year"),
            ("all", "All Time"),
        ];
        let active_p_idx = periods
            .iter()
            .position(|(c, _)| *c == self.wrapped_period)
            .unwrap_or(1);

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            // Header + Spring-Sliding Period Switcher
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(self.render_page_title("Your", "Wrapped"))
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
                                    .w(px(76.0))
                                    .h(px(30.0))
                                    .rounded(px(9.0))
                                    .bg(color(BG_WHITE))
                                    .shadow(vec![make_shadow(0x111114, 0.08, 1.5, 5.0)])
                                    .with_spring(
                                        "wrapped-period-pill",
                                        SpringAnimation::new(SpringConfig::new(420.0, 30.0, 1.0))
                                            .to((active_p_idx as f32) * 76.0),
                                        |el, x| el.left(px(3.0 + x)),
                                    ),
                            )
                            .children(periods.into_iter().map(|(code, label)| {
                                let active = self.wrapped_period == code;
                                div()
                                    .id(ElementId::Name(format!("wrap-{code}").into()))
                                    .relative()
                                    .w(px(76.0))
                                    .h(px(30.0))
                                    .rounded(px(9.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                                        this.load_wrapped(code, cx);
                                    }))
                                    .child(
                                        div()
                                            .whitespace_nowrap()
                                            .text_size(px(12.0))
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
            .child(if self.wrapped_loading {
                div()
                    .py(px(80.0))
                    .flex()
                    .justify_center()
                    .text_size(px(14.5))
                    .text_color(color(TEXT_MUTED))
                    .child("Composing your listening story...")
                    .into_any_element()
            } else if let Some(w) = &self.wrapped_data {
                let headline = if w.total_minutes >= 60 {
                    format!("{}h {}m", w.total_minutes / 60, w.total_minutes % 60)
                } else {
                    format!("{} min", w.total_minutes)
                };
                let caption = match w.top_artists.first() {
                    Some(a) => format!("of pure music, mostly with {}.", a.name),
                    None => "of pure music.".to_string(),
                };
                let max_plays = w.top_artists.first().map(|a| a.plays.max(1)).unwrap_or(1) as f32;
                let plural = |n: u64, one: &str| format!("{one}{}", if n == 1 { "" } else { "s" });
                let mut stats = vec![
                    (w.total_plays.to_string(), plural(w.total_plays, "play")),
                    (w.active_days_count.to_string(), plural(w.active_days_count, "active day")),
                ];
                if let Some(h) = w.peak_listening_hour {
                    stats.push((format!("{h:02}:00"), "peak hour".into()));
                }
                let poster_w = (self.content_width() - pad_x * 2.0).floor();
                let step_w = (poster_w / 120.0).ceil() * 120.0;
                let ink = color(ON_ACCENT);

                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(40.0))
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(376.0))
                            .child(
                                img(woven("wrapped", step_w, 376.0, Tint::Over(current_accent_rgb())))
                                    .absolute()
                                    .inset_0()
                                    .size_full()
                                    .rounded(px(14.0))
                                    .object_fit(ObjectFit::Cover),
                            )
                            .child(
                                div()
                                    .relative()
                                    .size_full()
                                    .p(px(38.0))
                                    .flex()
                                    .flex_col()
                                    .justify_between()
                                    .child(
                                        div()
                                            .child(
                                                div()
                                                    .font_family(FONT_DISPLAY)
                                                    .text_size(px(if headline.len() > 7 || poster_w < 960.0 { 104.0 } else { 140.0 }))
                                                    .line_height(px(126.0))
                                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                                    .whitespace_nowrap()
                                                    .text_color(ink)
                                                    .child(headline),
                                            )
                                            .child(
                                                div()
                                                    .mt(px(14.0))
                                                    .text_size(px(19.0))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(ink)
                                                    .child(caption),
                                            ),
                                    )
                                    .child(div().flex().flex_row().gap(px(44.0)).children(stats.into_iter().map(
                                        |(value, label)| {
                                            div()
                                                .child(
                                                    div()
                                                        .font_family(FONT_DISPLAY)
                                                        .text_size(px(30.0))
                                                        .line_height(px(34.0))
                                                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                                        .text_color(ink)
                                                        .child(value),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(14.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(ink)
                                                        .child(label),
                                                )
                                        },
                                    ))),
                            )
                            .when_some(w.top_tracks.first(), |d, t| {
                                let query = t.title.clone();
                                d.child(
                                    div()
                                        .id("wrapped-top-track")
                                        .absolute()
                                        .right(px(32.0))
                                        .bottom(px(32.0))
                                        .w(px(270.0))
                                        .p(px(10.0))
                                        .rounded(px(12.0))
                                        .bg(color(BG_WHITE))
                                        .shadow(vec![make_shadow(0x3C1405, 0.28, 12.0, 32.0)])
                                        .hover(|s| s.bg(color(BG_ALABASTER)))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                                            this.navigate(Page::Search, cx);
                                            this.run_search_query(query.clone(), cx);
                                        }))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(14.0))
                                        .child(self.render_cover(t.cover_url.as_deref(), 68.0, 8.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .whitespace_nowrap()
                                                        .overflow_hidden()
                                                        .text_ellipsis()
                                                        .text_size(px(16.0))
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child(t.title.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(13.0))
                                                        .text_color(color(TEXT_SECONDARY))
                                                        .child("Your most played track"),
                                                ),
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap(px(44.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(18.0))
                                    .child(self.render_section_heading("Top", "artists"))
                                    .when(w.top_artists.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_size(px(14.0))
                                                .text_color(color(TEXT_MUTED))
                                                .child("Play tracks to populate your top artists."),
                                        )
                                    })
                                    .children(w.top_artists.iter().take(7).enumerate().map(|(i, a)| {
                                        let name = a.name.clone();
                                        div()
                                            .id(ElementId::Name(format!("wrap-art-{i}").into()))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.open_artist_by_name(name.clone(), cx);
                                            }))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_baseline()
                                                    .justify_between()
                                                    .gap(px(12.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(15.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .hover(|s| s.text_color(color(ACCENT_INK)))
                                                            .child(a.name.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_size(px(13.0))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child(format!("{} {}", a.plays, plural(a.plays, "play"))),
                                                    ),
                                            )
                                            .child(self.render_thread(
                                                (a.plays as f32 / max_plays).clamp(0.05, 1.0),
                                                false,
                                                4.0,
                                                color(BRAND_PRIMARY),
                                                None,
                                            ))
                                    })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(12.0))
                                    .child(self.render_section_heading("Top", "tracks"))
                                    .when(w.top_tracks.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_size(px(14.0))
                                                .text_color(color(TEXT_MUTED))
                                                .child("Your most played tracks will appear here."),
                                        )
                                    })
                                    .child(div().mx(px(-10.0)).flex().flex_col().children(
                                        w.top_tracks.iter().take(7).enumerate().map(|(i, t)| {
                                            let query = t.title.clone();
                                            div()
                                                .id(ElementId::Name(format!("wrap-trk-{i}").into()))
                                                .h(px(62.0))
                                                .px(px(10.0))
                                                .rounded(px(10.0))
                                                .hover(|s| s.bg(color(BG_ALABASTER)))
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(14.0))
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                    this.navigate(Page::Search, cx);
                                                    this.run_search_query(query.clone(), cx);
                                                }))
                                                .child(self.render_cover(t.cover_url.as_deref(), 46.0, 8.0))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .whitespace_nowrap()
                                                        .overflow_hidden()
                                                        .text_ellipsis()
                                                        .text_size(px(14.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child(t.title.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .text_size(px(13.0))
                                                        .text_color(color(TEXT_MUTED))
                                                        .child(format!("{} {}", t.plays, plural(t.plays, "play"))),
                                                )
                                        }),
                                    )),
                            ),
                    )
                .into_any_element()
            } else {
                div()
                    .py(px(48.0))
                    .text_size(px(14.0))
                    .text_color(color(TEXT_MUTED))
                    .child("No Wrapped data yet.")
                    .into_any_element()
            })
    }

    // ─── Page 8: Fully Spring-Animated Settings Studio ──────────────────────────

    pub(super) fn render_settings_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let email = self
            .user
            .email
            .clone()
            .unwrap_or_else(|| "No email linked".to_string());
        let qualities = [("low", "Low"), ("medium", "Medium"), ("high", "High")];
        let qual_idx = qualities
            .iter()
            .position(|(v, _)| *v == self.settings_audio_quality.as_str())
            .unwrap_or(2);
        let sections: [(SettingsSection, &str, &str); 5] = [
            (SettingsSection::Account, "Profile", "icons/user.svg"),
            (SettingsSection::Appearance, "Appearance", "icons/sparkles.svg"),
            (SettingsSection::Playback, "Playback", "icons/sliders.svg"),
            (SettingsSection::Cache, "Cache", "icons/import.svg"),
            (
                SettingsSection::Integrations,
                "Connections",
                "icons/youtube.svg",
            ),
        ];
        let sec_idx = self.settings_section.index();
        let set_rev = self.settings_anim_rev;

        div()
            .size_full()
            .flex()
            .flex_row()
            // Left Sidebar with Spring-Gliding Active Pill
            .child(
                div()
                    .w(px(232.0))
                    .h_full()
                    .flex_shrink_0()
                    .p(px(14.0))
                    .rounded_l(px(16.0))
                    .bg(color(if crate::theme::is_dark_mode() { crate::theme::BG_FRAME } else { BG_SUBTLE }))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            // Spring-animated sliding white card indicator
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .top(px(0.0))
                                    .h(px(38.0))
                                    .rounded(px(10.0))
                                    .bg(raised())
                                    .shadow(vec![make_shadow(0x111114, 0.07, 2.0, 6.0)])
                                    .with_spring(
                                        "settings-sidebar-pill",
                                        SpringAnimation::new(SpringConfig::new(420.0, 30.0, 1.0))
                                            .to((sec_idx as f32) * 42.0),
                                        |el, y| el.top(px(y)),
                                    ),
                            )
                            .children(sections.into_iter().map(|(sec, label, icon)| {
                                let active = self.settings_section == sec;
                                div()
                                    .id(ElementId::Name(format!("set-nav-{label}").into()))
                                    .relative()
                                    .h(px(38.0))
                                    .px(px(11.0))
                                    .rounded(px(10.0))
                                    .hover(|s| {
                                        if active {
                                            s
                                        } else {
                                            s.bg(color_alpha(0x11111408))
                                        }
                                    })
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                                        if this.settings_section != sec {
                                            this.settings_section = sec;
                                            this.confirm_clear_cache = false;
                                            this.settings_anim_rev =
                                                this.settings_anim_rev.wrapping_add(1);
                                            cx.notify();
                                        }
                                    }))
                                    .child(svg().path(icon).size(px(15.0)).text_color(if active {
                                        color(BRAND_PRIMARY)
                                    } else {
                                        color(TEXT_MUTED)
                                    }))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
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
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                self.render_secondary_btn(
                                    "settings-check-updates",
                                    if self.update_checking {
                                        "Checking..."
                                    } else {
                                        "Check for Updates"
                                    },
                                    Some("icons/import.svg"),
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.check_for_updates(true, cx);
                                })),
                            )
                            .child(
                                self.render_secondary_btn(
                                    "settings-sidebar-signout",
                                    "Sign out",
                                    Some("icons/sign-out.svg"),
                                )
                                .w_full()
                                .on_click(cx.listener(|_this, _ev, _win, cx| {
                                    cx.emit(HomeViewEvent::SignOut);
                                })),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .text_center()
                                    .text_size(px(11.0))
                                    .text_color(color(TEXT_MUTED))
                                    .child(format!(
                                        "Loom Desktop v{}",
                                        crate::updater::CURRENT_VERSION
                                    )),
                            ),
                    ),
            )
            // Right Section Panel with Smooth Entrance Animation on Every Tab Click!
            .child(
                div()
                    .id("settings-body")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .p(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child(match self.settings_section {
                        SettingsSection::Account => div()
                            .flex()
                            .flex_col()
                            .gap(px(20.0))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(30.0))
.line_height(px(36.0))
.font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Profile"),
                            )
                            .child(
                                div()
.relative()
.h(px(96.0))
.w_full()
.child(
img(woven("wrapped", 672.0, 96.0, Tint::Over(current_accent_rgb())))
.size_full()
.rounded(px(12.0))
.object_fit(ObjectFit::Cover),
),
)
.child(
div()
                                    .p(px(22.0))
                                    .rounded(px(14.0))
                                    .bg(color(BG_ALABASTER))
                                    .flex()
                                    .flex_col()
                                    .gap(px(16.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(16.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(16.0))
                                                    .child(
                                                        div()
                                                            .id("settings-avatar-pick")
                                                            .rounded_full()
                                                            .cursor_pointer()
                                                            .hover(|s| s.opacity(0.86))
                                                            .on_click(cx.listener(
                                                                |this, _ev, _win, cx| {
                                                                    this.pick_and_upload_avatar(cx);
                                                                },
                                                            ))
                                                            .child(self.render_user_avatar(84.0)),
                                                    )
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(2.0))
                                                            .child(
                                                                div()
                                                                    .whitespace_nowrap()
                                                                    .overflow_hidden()
                                                                    .text_ellipsis()
                                                                    .text_size(px(22.0))
.font_family(FONT_DISPLAY)
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child(
                                                                        self.user
                                                                            .display_name
                                                                            .clone()
                                                                            .unwrap_or_else(|| {
                                                                                self.user
                                                                                    .username
                                                                                    .clone()
                                                                            }),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.5))
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child(format!(
                                                                        "@{} • {}",
                                                                        self.user.username, email
                                                                    )),
                                                            ),
                                                    ),
                                            )
                                            .child(
                                                self.render_secondary_btn(
                                                    "settings-change-avatar-btn",
                                                    if self.avatar_uploading {
                                                        "Uploading..."
                                                    } else {
                                                        "Change Photo"
                                                    },
                                                    Some("icons/user.svg"),
                                                )
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.pick_and_upload_avatar(cx);
                                                })),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .gap(px(14.0))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(6.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_SECONDARY))
                                                            .child("Display Name"),
                                                    )
                                                    .child(self.settings_display_name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(6.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_SECONDARY))
                                                            .child("Username"),
                                                    )
                                                    .child(self.settings_username.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_SECONDARY))
                                                    .child("Bio"),
                                            )
                                            .child(self.settings_bio.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .pt(px(4.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(13.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child("Public Profile"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child("Allow friends to discover your profile and public playlists."),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("settings-toggle-public")
                                                    .relative()
                                                    .w(px(46.0))
                                                    .h(px(26.0))
                                                    .rounded_full()
                                                    .bg(if self.settings_is_public {
                                                        color(BRAND_PRIMARY)
                                                    } else {
                                                        color(0xD2D2DC)
                                                    })
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                        this.settings_is_public =
                                                            !this.settings_is_public;
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        div()
                                                            .absolute()
                                                            .top(px(3.0))
                                                            .left(px(3.0))
                                                            .size(px(20.0))
                                                            .rounded_full()
                                                            .bg(color(BG_WHITE))
                                                            .shadow(vec![make_shadow(
                                                                0x111114, 0.16, 1.5, 4.0,
                                                            )])
                                                            .with_spring(
                                                                "settings-public-knob",
                                                                SpringAnimation::new(
                                                                    SpringConfig::new(
                                                                        480.0, 28.0, 1.0,
                                                                    ),
                                                                )
                                                                .to(if self.settings_is_public {
                                                                    20.0
                                                                } else {
                                                                    0.0
                                                                }),
                                                                |el, x| el.left(px(3.0 + x)),
                                                            ),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div().pt(px(4.0)).flex().justify_end().child(
                                            self.render_primary_btn(
                                                "settings-save-btn",
                                                if self.settings_saving {
                                                    "Saving..."
                                                } else {
                                                    "Save Changes"
                                                },
                                                Some("icons/check.svg"),
                                            )
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.save_settings(cx);
                                            })),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .p(px(18.0))
                                    .rounded(px(16.0))
                                    .bg(color(BG_ALABASTER))
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Sign-in Providers"),
                                    )
                                    .child(if self.oauth_accounts.is_empty() {
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Signed in with Email & Password.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.0))
                                            .children(self.oauth_accounts.iter().map(|acc| {
                                                div()
                                                    .p(px(10.0))
                                                    .rounded(px(10.0))
                                                    .bg(color(BG_WHITE))
                                                    .border_1()
                                                    .border_color(color(BORDER_SUBTLE))
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(
                                                        div()
                                                            .text_size(px(13.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child(acc.provider.to_uppercase()),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child(
                                                                acc.email
                                                                    .clone()
                                                                    .unwrap_or_else(|| {
                                                                        "Linked".into()
                                                                    }),
                                                            ),
                                                    )
                                            }))
                                            .into_any_element()
                                    }),
                            )
                            .into_any_element(),

                        SettingsSection::Appearance => {
                            let is_dark = crate::theme::is_dark_mode();
                            let active_accent = crate::theme::current_accent_rgb();
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(20.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .font_family(FONT_DISPLAY)
                                                .text_size(px(30.0))
.line_height(px(36.0))
.font_weight(gpui::FontWeight::EXTRA_BOLD)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child("Appearance"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .text_color(color(TEXT_MUTED))
                                                .child("Personalize Loom's theme and signature accent color."),
                                        ),
                                )
                                // Theme Mode Card (Light / Dark)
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
                                                .gap(px(2.0))
                                                .child(
                                                    div()
                                                        .text_size(px(14.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Theme Mode"),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .text_color(color(TEXT_MUTED))
                                                        .child("Switch between pure crisp Light mode and studio Dark mode."),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .gap(px(14.0))
                                                .children(
                                                [(false, "Light", 0xE9E9ECu32, 0xFFFFFFu32, 0x111114u32), (true, "Dark", 0x0E0E13, 0x17171D, 0xF5F5FA)]
                                                    .into_iter()
                                                    .map(|(dark_opt, title, frame, panel, ink)| {
                                                        let bar = |w: f32, c: u32| div().w(px(w)).h(px(9.0)).rounded(px(3.0)).bg(raw_color(c));
                                                        div()
                                                            .id(ElementId::Name(format!("theme-opt-{title}").into()))
                                                            .flex_1()
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                                this.set_dark_mode(dark_opt, cx);
                                                            }))
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(8.0))
                                                            .child(
                                                                div()
                                                                    .p(px(3.0))
                                                                    .rounded(px(14.0))
                                                                    .border_2()
                                                                    .border_color(if is_dark == dark_opt {
                                                                        color(BRAND_PRIMARY)
                                                                    } else {
                                                                        color_alpha(0x00000000)
                                                                    })
                                                                    .child(
                                                                        div()
                                                                            .h(px(148.0))
                                                                            .p(px(9.0))
                                                                            .pl(px(34.0))
                                                                            .rounded(px(10.0))
                                                                            .bg(raw_color(frame))
                                                                            .child(
                                                                                div()
                                                                                    .size_full()
                                                                                    .p(px(12.0))
                                                                                    .rounded(px(8.0))
                                                                                    .bg(raw_color(panel))
                                                                                    .flex()
                                                                                    .flex_col()
                                                                                    .gap(px(5.0))
                                                                                    .child(bar(84.0, ink))
                                                                                    .child(bar(62.0, active_accent))
                                                                                    .child(
                                                                                        div().mt(px(10.0)).flex().flex_row().gap(px(6.0)).children(
                                                                                            ["mix1", "mix2", "mix3", "mix4"].map(|m| {
                                                                                                img(woven(m, 38.0, 38.0, Tint::None))
                                                                                                    .size(px(38.0))
                                                                                                    .rounded(px(5.0))
                                                                                            }),
                                                                                        ),
                                                                                    ),
                                                                            ),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(13.5))
                                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child(title),
                                                            )
                                                    }),
                                            ),
                                        ),
                                )
                                // Accent Color Card
                                .child(
                                    div()
                                        .p(px(22.0))
                                        .rounded(px(14.0))
                                        .bg(color(BG_ALABASTER))
                                        .flex()
                                        .flex_col()
                                        .gap(px(16.0))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap(px(2.0))
                                                        .child(
                                                            div()
                                                                .text_size(px(14.5))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child("Accent Color"),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(12.0))
                                                                .text_color(color(TEXT_MUTED))
                                                                .child("Highlights buttons, active controls, and playback progress."),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .px(px(10.0))
                                                        .py(px(4.0))
                                                        .rounded_full()
                                                        .bg(color(BRAND_TINT))
                                                        .text_size(px(11.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(crate::theme::ACCENT_INK))
                                                        .child(
                                                    crate::theme::ACCENT_PRESETS
                                                        .iter()
                                                        .find(|(_, hex)| *hex == active_accent)
                                                        .map(|(name, _)| *name)
                                                        .unwrap_or("Custom"),
                                                ),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .flex_wrap()
                                                .gap(px(10.0))
                                                .children(crate::theme::ACCENT_PRESETS.into_iter().map(|(_, hex)| {
                                            let selected = active_accent == hex;
                                            div()
                                                .id(ElementId::Name(format!("accent-{hex:06X}").into()))
                                                .p(px(3.0))
                                                .rounded_full()
                                                .border_2()
                                                .border_color(if selected { raw_color(hex) } else { color_alpha(0x00000000) })
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                    this.set_accent_rgb(hex, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .size(px(38.0))
                                                        .rounded_full()
                                                        .bg(raw_color(hex))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .when(selected, |d| {
                                                            d.child(
                                                                svg()
                                                                    .path("icons/check.svg")
                                                                    .size(px(15.0))
                                                                    .text_color(raw_color(on_accent_for(hex))),
                                                            )
                                                        }),
                                                )
                                        })),
                                        ),
                                )
                                .into_any_element()
                        }

                        SettingsSection::Playback => div()
                            .flex()
                            .flex_col()
                            .gap(px(20.0))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(30.0))
.line_height(px(36.0))
.font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Playback"),
                            )
                            .child(
                                div()
                                    .p(px(22.0))
                                    .rounded(px(14.0))
                                    .bg(color(BG_ALABASTER))
                                    .flex()
                                    .flex_col()
                                    .gap(px(18.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(14.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child("Audio Quality"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child("Preferred audio bitrate when streaming tracks."),
                                                    ),
                                            )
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
                                                            .w(px(74.0))
                                                            .h(px(30.0))
                                                            .rounded(px(8.0))
                                                            .bg(color(BG_WHITE))
                                                            .shadow(vec![make_shadow(
                                                                0x111114, 0.08, 1.5, 4.0,
                                                            )])
                                                            .with_spring(
                                                                "settings-qual-pill",
                                                                SpringAnimation::new(
                                                                    SpringConfig::new(
                                                                        440.0, 30.0, 1.0,
                                                                    ),
                                                                )
                                                                .to((qual_idx as f32) * 74.0),
                                                                |el, x| el.left(px(3.0 + x)),
                                                            ),
                                                    )
                                                    .children(qualities.into_iter().map(
                                                        |(val, label)| {
                                                            let active =
                                                                self.settings_audio_quality == val;
                                                            div()
                                                                .id(ElementId::Name(
                                                                    format!("qual-{val}").into(),
                                                                ))
                                                                .relative()
                                                                .w(px(74.0))
                                                                .h(px(30.0))
                                                                .rounded(px(8.0))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |this, _ev, _win, cx| {
                                                                        this.settings_audio_quality =
                                                                            val.to_string();
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .child(
                                                                    div()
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
                                                        },
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div().flex().justify_end().child(
                                            self.render_primary_btn(
                                                "settings-save-pb",
                                                if self.settings_saving {
                                                    "Saving..."
                                                } else {
                                                    "Save Quality"
                                                },
                                                Some("icons/check.svg"),
                                            )
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.save_settings(cx);
                                            })),
                                        ),
                                    ),
                            )
                            .into_any_element(),

                        SettingsSection::Cache => self.render_cache_settings(cx).into_any_element(),

                        SettingsSection::Integrations => div()
                            .flex()
                            .flex_col()
                            .gap(px(20.0))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(30.0))
.line_height(px(36.0))
.font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Connections"),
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
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(16.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(12.0))
                                                    .child(
                                                        div()
                                                            .size(px(40.0))
                                                            .rounded(px(10.0))
                                                            .bg(color(0xFEE2E2))
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .child(
                                                                svg()
                                                                    .path("icons/youtube.svg")
                                                                    .size(px(20.0))
                                                                    .text_color(color(0xDC2626)),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(2.0))
                                                            .child(
                                                                div()
                                                                    .text_size(px(14.5))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("YouTube Music"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.0))
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child(if self.yt_connected {
                                                                        "Connected — authenticated TVHTML5 + VisionOS"
                                                                    } else {
                                                                        "Optional — full playback works without login; connect for extra reliability"
                                                                    }),
                                                            ),
                                                    ),
                                            )
                                            .child(if self.yt_connected {
                                                self.render_secondary_btn(
                                                    "yt-disconnect-btn",
                                                    "Disconnect",
                                                    None,
                                                )
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.disconnect_youtube(cx);
                                                }))
                                                .into_any_element()
                                            } else {
                                                self.render_primary_btn(
                                                    "yt-connect-btn",
                                                    if self.yt_auth_loading {
                                                        "Starting..."
                                                    } else {
                                                        "Connect"
                                                    },
                                                    None,
                                                )
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.start_youtube_connect(cx);
                                                }))
                                                .into_any_element()
                                            }),
                                    )
                                    .when_some(self.yt_auth_challenge.clone(), |d, ch| {
                                        let url_open = ch.verification_url.clone();
                                        d.child(
                                            div()
                                                .p(px(14.0))
                                                .rounded(px(12.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(color(BRAND_PEACH))
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap(px(4.0))
                                                        .child(
                                                            div()
                                                                .text_size(px(12.0))
                                                                .text_color(color(TEXT_SECONDARY))
                                                                .child(format!(
                                                                    "Enter this code at {}:",
                                                                    ch.verification_url
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(22.0))
                                                                .font_weight(gpui::FontWeight::BOLD)
                                                                .text_color(color(crate::theme::ACCENT_INK))
                                                                .child(ch.user_code.clone()),
                                                        ),
                                                )
                                                .child(
                                                    self.render_secondary_btn(
                                                        "yt-reopen-browser",
                                                        "Open Browser",
                                                        None,
                                                    )
                                                    .on_click(cx.listener(
                                                        move |_this, _ev, _win, _cx| {
                                                            let _ = api::open_system_browser(
                                                                &url_open,
                                                            );
                                                        },
                                                    )),
                                                ),
                                        )
                                    }),
                            )
                            .child(self.render_discord_setting(cx))
                            .into_any_element(),
                    })
                    .with_animation(
                        ElementId::Name(format!("settings-sec-enter-{set_rev}").into()),
                        Animation::new(Duration::from_millis(190)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease).pt(px(28.0 + (1.0 - ease) * 8.0))
                        },
                    ),
            )
    }
}
