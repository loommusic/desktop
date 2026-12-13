use super::*;

impl HomeView {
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
                    .child(self.render_section_heading("Your Loom", "Wrapped"))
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
                let peak_str = w
                    .peak_listening_hour
                    .map(|h| format!("{h:02}:00"))
                    .unwrap_or_else(|| "—".to_string());
                let max_artist_plays = w.top_artists.first().map(|a| a.plays.max(1)).unwrap_or(1);
                let total_artist_plays: u64 =
                    w.top_artists.iter().map(|a| a.plays).sum::<u64>().max(1);
                let top_artist_name = w
                    .top_artists
                    .first()
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| "Discovering".to_string());
                let top_track = w.top_tracks.first().cloned();
                let time_headline = if w.total_minutes >= 60 {
                    format!("{}h {}m", w.total_minutes / 60, w.total_minutes % 60)
                } else {
                    format!("{} min", w.total_minutes)
                };
                let period_label = periods[active_p_idx].1;

                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(26.0))
                    // Editorial Magazine Spotlight Poster
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .min_h(px(236.0))
                            .rounded(px(22.0))
                            .overflow_hidden()
                            .shadow(vec![make_shadow(BRAND_PRIMARY, 0.22, 12.0, 34.0)])
                            // Lush textured warm gradient poster art (with matching 22px radius)
                            .child(
                                img("images/gradient.jpeg")
                                    .absolute()
                                    .inset_0()
                                    .size_full()
                                    .rounded(px(22.0))
                                    .object_fit(ObjectFit::Cover),
                            )
                            // Deep cinematic editorial scrim for razor-sharp white display typography
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(px(22.0))
                                    .bg(linear_gradient(
                                        125.0,
                                        linear_color_stop(color_alpha(0x16121ACC), 0.0),
                                        linear_color_stop(color_alpha(0x2A181299), 1.0),
                                    )),
                            )
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .p(px(34.0))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(28.0))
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
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .px(px(10.0))
                                                            .py(px(3.0))
                                                            .rounded_full()
                                                            .bg(color_alpha(0xFFFFFF22))
                                                            .text_size(px(11.0))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(color(TEXT_ON_BRAND))
                                                            .child(format!(
                                                                "SOUND REPORT • {}",
                                                                period_label.to_uppercase()
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_baseline()
                                                    .gap(px(14.0))
                                                    .child(
                                                        div()
                                                            .font_family(FONT_DISPLAY)
                                                            .text_size(px(54.0))
                                                            .line_height(px(58.0))
                                                            .font_weight(
                                                                gpui::FontWeight::EXTRA_BOLD,
                                                            )
                                                            .text_color(color(TEXT_ON_BRAND))
                                                            .child(time_headline),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_family(FONT_DISPLAY)
                                                            .text_size(px(18.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color_alpha(0xFFFFFFBB))
                                                            .child("of pure music"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(15.0))
                                                    .text_color(color_alpha(0xFFFFFFDD))
                                                    .child(format!(
                                                        "Your #1 artist was {top_artist_name}."
                                                    )),
                                            )
                                            // Woven editorial glass badges (replaces sterile SaaS boxes!)
                                            .child(
                                                div()
                                                    .pt(px(6.0))
                                                    .flex()
                                                    .flex_row()
                                                    .flex_wrap()
                                                    .gap(px(10.0))
                                                    .children(
                                                        [
                                                            format!("{} plays", w.total_plays),
                                                            format!(
                                                                "{} active days",
                                                                w.active_days_count
                                                            ),
                                                            format!("Peak listening • {peak_str}"),
                                                        ]
                                                        .into_iter()
                                                        .map(|pill| {
                                                            div()
                                                                .px(px(14.0))
                                                                .py(px(7.0))
                                                                .rounded_full()
                                                                .bg(color_alpha(0xFFFFFF1C))
                                                                .border_1()
                                                                .border_color(color_alpha(
                                                                    0xFFFFFF2A,
                                                                ))
                                                                .text_size(px(12.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_ON_BRAND))
                                                                .child(pill)
                                                        }),
                                                    ),
                                            ),
                                    )
                                    // Right: #1 Track Vinyl Spotlight
                                    .when_some(top_track, |d, tt| {
                                        let cov = tt.cover_url.clone();
                                        d.child(
                                            div()
                                                .flex_shrink_0()
                                                .p(px(14.0))
                                                .rounded(px(18.0))
                                                .bg(color_alpha(0x00000038))
                                                .border_1()
                                                .border_color(color_alpha(0xFFFFFF22))
                                                .flex()
                                                .flex_col()
                                                .items_center()
                                                .gap(px(10.0))
                                                .child(
                                                    div()
                                                        .rounded(px(14.0))
                                                        .shadow(vec![make_shadow(
                                                            0x000000, 0.36, 10.0, 24.0,
                                                        )])
                                                        .child(self.render_cover(
                                                            cov.as_deref(),
                                                            134.0,
                                                            14.0,
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .w(px(140.0))
                                                        .flex()
                                                        .flex_col()
                                                        .items_center()
                                                        .gap(px(3.0))
                                                        .child(
                                                            div()
                                                                .text_center()
                                                                .text_size(px(10.5))
                                                                .font_weight(gpui::FontWeight::BOLD)
                                                                .text_color(color(BRAND_PEACH))
                                                                .child("#1 MOST PLAYED"),
                                                        )
                                                        .child(
                                                            div()
                                                                .w_full()
                                                                .text_center()
                                                                .whitespace_nowrap()
                                                                .overflow_hidden()
                                                                .text_ellipsis()
                                                                .text_size(px(13.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_ON_BRAND))
                                                                .child(tt.title.clone()),
                                                        ),
                                                ),
                                        )
                                    }),
                            ),
                    )
                    // 2-Column Editorial Breakdown: Top Artists + Top Tracks
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .gap(px(24.0))
                            // Left: Top Artists Podium & Visual Share Bars
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .p(px(24.0))
                                    .rounded(px(22.0))
                                    .bg(color(BG_ALABASTER))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .flex()
                                    .flex_col()
                                    .gap(px(18.0))
                                    .child(self.render_section_heading("Top", "Artists"))
                                    .child(if w.top_artists.is_empty() {
                                        div()
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Play tracks to populate your top artists.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(15.0))
                                            .children(w.top_artists.iter().take(7).enumerate().map(
                                                |(i, a)| {
                                                    let ratio = (a.plays as f32
                                                        / max_artist_plays as f32)
                                                        .clamp(0.08, 1.0);
                                                    let share = ((a.plays as f32
                                                        / total_artist_plays as f32)
                                                        * 100.0)
                                                        .round()
                                                        as u32;
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(14.0))
                                                        .child(
                                                            div()
                                                                .w(px(28.0))
                                                                .flex_shrink_0()
                                                                .font_family(FONT_DISPLAY)
                                                                .text_size(px(18.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::EXTRA_BOLD,
                                                                )
                                                                .text_color(if i == 0 {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(0xC2C2CE)
                                                                })
                                                                .child(format!("{:02}", i + 1)),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .flex()
                                                                .flex_col()
                                                                .gap(px(6.0))
                                                                .child(
                                                                    div()
                                                                        .flex()
                                                                        .flex_row()
                                                                        .justify_between()
                                                                        .items_baseline()
                                                                        .child(
                                                                            div()
                                                                                .whitespace_nowrap()
                                                                                .overflow_hidden()
                                                                                .text_ellipsis()
                                                                                .text_size(px(14.0))
                                                                                .font_weight(
                                                                                    gpui::FontWeight::SEMIBOLD,
                                                                                )
                                                                                .text_color(color(
                                                                                    TEXT_PRIMARY,
                                                                                ))
                                                                                .child(
                                                                                    a.name.clone(),
                                                                                ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .flex_shrink_0()
                                                                                .text_size(px(12.0))
                                                                                .text_color(color(
                                                                                    TEXT_MUTED,
                                                                                ))
                                                                                .child(format!(
                                                                                    "{} plays • {}%",
                                                                                    a.plays, share
                                                                                )),
                                                                        ),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .h(px(7.0))
                                                                        .w_full()
                                                                        .rounded_full()
                                                                        .bg(color(0xE8E8F0))
                                                                        .overflow_hidden()
                                                                        .child(
                                                                            div()
                                                                                .h_full()
                                                                                .w(gpui::relative(
                                                                                    ratio,
                                                                                ))
                                                                                .rounded_full()
                                                                                .bg(if i == 0 {
                                                                                    linear_gradient(
                                                                                        90.0,
                                                                                        linear_color_stop(
                                                                                            color(BRAND_PRIMARY),
                                                                                            0.0,
                                                                                        ),
                                                                                        linear_color_stop(
                                                                                            color(0xF69B75),
                                                                                            1.0,
                                                                                        ),
                                                                                    )
                                                                                } else {
                                                                                    linear_gradient(
                                                                                        90.0,
                                                                                        linear_color_stop(
                                                                                            color(0x2B2B33),
                                                                                            0.0,
                                                                                        ),
                                                                                        linear_color_stop(
                                                                                            color(0x4A4A58),
                                                                                            1.0,
                                                                                        ),
                                                                                    )
                                                                                }),
                                                                        ),
                                                                ),
                                                        )
                                                },
                                            ))
                                            .into_any_element()
                                    }),
                            )
                            // Right: Top Tracks Ranked Showcase (Click to Search/Play!)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .p(px(24.0))
                                    .rounded(px(22.0))
                                    .bg(color(BG_ALABASTER))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .flex()
                                    .flex_col()
                                    .gap(px(16.0))
                                    .child(self.render_section_heading("Top", "Tracks"))
                                    .child(if w.top_tracks.is_empty() {
                                        div()
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Your most played tracks will appear here.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.0))
                                            .children(w.top_tracks.iter().take(7).enumerate().map(
                                                |(i, t)| {
                                                    let t_title = t.title.clone();
                                                    let cov = t.cover_url.clone();
                                                    div()
                                                        .id(ElementId::Name(
                                                            format!("wrap-trk-{i}").into(),
                                                        ))
                                                        .h(px(58.0))
                                                        .px(px(10.0))
                                                        .rounded(px(13.0))
                                                        .hover(|s| s.bg(color(BG_WHITE)))
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(12.0))
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            move |this, _ev, _win, cx| {
                                                                this.navigate(Page::Search, cx);
                                                                this.run_search_query(
                                                                    t_title.clone(),
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(
                                                            div()
                                                                .w(px(24.0))
                                                                .flex_shrink_0()
                                                                .font_family(FONT_DISPLAY)
                                                                .text_size(px(16.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::EXTRA_BOLD,
                                                                )
                                                                .text_color(if i == 0 {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(0xC2C2CE)
                                                                })
                                                                .child(format!("{:02}", i + 1)),
                                                        )
                                                        .child(self.render_cover(
                                                            cov.as_deref(),
                                                            44.0,
                                                            10.0,
                                                        ))
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .whitespace_nowrap()
                                                                .overflow_hidden()
                                                                .text_ellipsis()
                                                                .text_size(px(13.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child(t.title.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .px(px(10.0))
                                                                .py(px(4.0))
                                                                .rounded_full()
                                                                .bg(color(BG_WHITE))
                                                                .border_1()
                                                                .border_color(color(BORDER_SUBTLE))
                                                                .flex_shrink_0()
                                                                .text_size(px(11.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_SECONDARY))
                                                                .child(format!("{}×", t.plays)),
                                                        )
                                                },
                                            ))
                                            .into_any_element()
                                    }),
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
        let pad_x = self.page_pad_x();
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
        let sections: [(SettingsSection, &str, &str); 4] = [
            (SettingsSection::Account, "Account", "icons/user.svg"),
            (SettingsSection::Appearance, "Appearance", "icons/sparkles.svg"),
            (SettingsSection::Playback, "Playback", "icons/sliders.svg"),
            (
                SettingsSection::Integrations,
                "Integrations",
                "icons/youtube.svg",
            ),
        ];
        let sec_idx = self.settings_section.index();
        let set_rev = self.settings_anim_rev;

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(28.0))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(28.0))
            // Left Sidebar with Spring-Gliding Active Pill
            .child(
                div()
                    .w(px(236.0))
                    .flex_shrink_0()
                    .p(px(12.0))
                    .rounded(px(20.0))
                    .bg(color(BG_ALABASTER))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(6.0))
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_MUTED))
                            .child("SETTINGS"),
                    )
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
                                    .rounded(px(11.0))
                                    .bg(color(BG_WHITE))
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
                                    .rounded(px(11.0))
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
                            .mt(px(10.0))
                            .pt(px(12.0))
                            .border_t_1()
                            .border_color(color(BORDER_SUBTLE))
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
                    .flex_1()
                    .min_w_0()
                    .max_w(px(860.0))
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
                                    .text_size(px(26.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Account"),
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
                                                            .child(self.render_user_avatar(60.0)),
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
                                                                    .text_size(px(17.0))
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
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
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
                                                .text_size(px(26.0))
                                                .font_weight(gpui::FontWeight::BOLD)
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
                                                .children([
                                                    (false, "Light", "Pure white studio canvas", 0xFFFFFFu32, 0xF1F1F5u32, 0x111114u32),
                                                    (true, "Dark", "Deep midnight obsidian", 0x0E0E13u32, 0x1D1D27u32, 0xF5F5FAu32),
                                                ].into_iter().map(|(dark_opt, title, sub, bg_hex, card_hex, fg_hex)| {
                                                    let selected = is_dark == dark_opt;
                                                    div()
                                                        .id(ElementId::Name(format!("theme-opt-{title}").into()))
                                                        .flex_1()
                                                        .p(px(14.0))
                                                        .rounded(px(16.0))
                                                        .bg(color(BG_WHITE))
                                                        .border_2()
                                                        .border_color(if selected {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(BORDER_SUBTLE)
                                                        })
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                            this.set_dark_mode(dark_opt, cx);
                                                        }))
                                                        .flex()
                                                        .flex_col()
                                                        .gap(px(12.0))
                                                        // Mini visual mockup preview
                                                        .child(
                                                            div()
                                                                .h(px(74.0))
                                                                .w_full()
                                                                .rounded(px(11.0))
                                                                .bg(crate::theme::raw_color(bg_hex))
                                                                .border_1()
                                                                .border_color(color(BORDER_DEFAULT))
                                                                .p(px(10.0))
                                                                .flex()
                                                                .flex_col()
                                                                .justify_between()
                                                                .child(
                                                                    div()
                                                                        .flex()
                                                                        .flex_row()
                                                                        .items_center()
                                                                        .justify_between()
                                                                        .child(
                                                                            div()
                                                                                .w(px(58.0))
                                                                                .h(px(8.0))
                                                                                .rounded_full()
                                                                                .bg(crate::theme::raw_color(fg_hex))
                                                                                .opacity(0.85),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .w(px(22.0))
                                                                                .h(px(8.0))
                                                                                .rounded_full()
                                                                                .bg(color(BRAND_PRIMARY)),
                                                                        ),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .flex()
                                                                        .flex_row()
                                                                        .gap(px(6.0))
                                                                        .children((0..3).map(|_| {
                                                                            div()
                                                                                .flex_1()
                                                                                .h(px(28.0))
                                                                                .rounded(px(7.0))
                                                                                .bg(crate::theme::raw_color(card_hex))
                                                                        })),
                                                                ),
                                                        )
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
                                                                                .child(title),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .text_size(px(11.5))
                                                                                .text_color(color(TEXT_MUTED))
                                                                                .child(sub),
                                                                        ),
                                                                )
                                                                .when(selected, |d| {
                                                                    d.child(
                                                                        div()
                                                                            .size(px(22.0))
                                                                            .rounded_full()
                                                                            .bg(color(BRAND_PRIMARY))
                                                                            .flex()
                                                                            .items_center()
                                                                            .justify_center()
                                                                            .child(
                                                                                svg()
                                                                                    .path("icons/check.svg")
                                                                                    .size(px(12.0))
                                                                                    .text_color(color(TEXT_ON_BRAND)),
                                                                            ),
                                                                    )
                                                                }),
                                                        )
                                                })),
                                        ),
                                )
                                // Accent Color Card
                                .child(
                                    div()
                                        .p(px(22.0))
                                        .rounded(px(18.0))
                                        .bg(color(BG_ALABASTER))
                                        .border_1()
                                        .border_color(color(BORDER_SUBTLE))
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
                                                        .text_color(color(BRAND_PRIMARY))
                                                        .child(format!("#{:06X}", active_accent)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .flex_wrap()
                                                .gap(px(10.0))
                                                .children(crate::theme::ACCENT_PRESETS.into_iter().map(|(name, hex)| {
                                                    let selected = active_accent == hex;
                                                    div()
                                                        .id(ElementId::Name(format!("accent-{hex:06X}").into()))
                                                        .px(px(12.0))
                                                        .py(px(9.0))
                                                        .rounded(px(13.0))
                                                        .bg(color(BG_WHITE))
                                                        .border_2()
                                                        .border_color(if selected {
                                                            crate::theme::raw_color(hex)
                                                        } else {
                                                            color(BORDER_SUBTLE)
                                                        })
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                            this.set_accent_rgb(hex, cx);
                                                        }))
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(9.0))
                                                        .child(
                                                            div()
                                                                .size(px(20.0))
                                                                .rounded_full()
                                                                .bg(crate::theme::raw_color(hex))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .when(selected, |d| {
                                                                    d.child(
                                                                        svg()
                                                                            .path("icons/check.svg")
                                                                            .size(px(11.0))
                                                                            .text_color(color(TEXT_ON_BRAND)),
                                                                    )
                                                                }),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(12.5))
                                                                .font_weight(if selected {
                                                                    gpui::FontWeight::SEMIBOLD
                                                                } else {
                                                                    gpui::FontWeight::MEDIUM
                                                                })
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child(name),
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
                                    .text_size(px(26.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Playback"),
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

                        SettingsSection::Integrations => div()
                            .flex()
                            .flex_col()
                            .gap(px(20.0))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(26.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Integrations"),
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
                                                            .rounded(px(11.0))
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
                                                                .text_color(color(BRAND_PRIMARY))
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
                            .into_any_element(),
                    })
                    .with_animation(
                        ElementId::Name(format!("settings-sec-enter-{set_rev}").into()),
                        Animation::new(Duration::from_millis(190)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease).pt(px((1.0 - ease) * 8.0))
                        },
                    ),
            )
    }
}
