use super::*;

impl HomeView {
    // ─── Windows-Style Floating Studio Tools Tray (Speed, Pitch, Reverb & Future Tools) ──

    pub(super) fn render_tools_tray_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rev = self.tray_anim_rev;
        let view_rev = self.tray_view_rev;
        let has_fx = self.has_active_speed_fx();
        let eq_on = self.eq_enabled;
        let eq_non_flat = self.eq_bands.iter().any(|b| b.abs() > 0.05);
        let tray_w = match self.tray_view {
            TrayView::Menu => 284.0,
            TrayView::AudioFx => 356.0,
            TrayView::Equalizer => 436.0,
            TrayView::VisualLyrics => 376.0,
            TrayView::Sleeper => 332.0,
        };

        let speed_ratio = ((self.fx_speed - 0.50) / 1.00).clamp(0.0, 1.0);
        let pitch_ratio = ((self.fx_pitch_st + 12.0) / 24.0).clamp(0.0, 1.0);
        let presets: [f32; 6] = [0.8, 0.9, 1.0, 1.15, 1.25, 1.35];
        let matched_preset = presets
            .iter()
            .position(|&p| (self.fx_speed - p).abs() < 0.015);

        let render_spring_switch = |id: &'static str, knob_id: &'static str, on: bool| {
            div()
                .id(id)
                .w(px(42.0))
                .h(px(24.0))
                .p(px(2.0))
                .rounded_full()
                .bg(if on {
                    color(BRAND_PRIMARY)
                } else {
                    color(0xD2D4E0)
                })
                .flex()
                .items_center()
                .cursor_pointer()
                .child(
                    div()
                        .size(px(20.0))
                        .rounded_full()
                        .bg(color(BG_WHITE))
                        .shadow(vec![make_shadow(0x111114, 0.18, 1.0, 4.0)])
                        .with_spring(
                            knob_id,
                            SpringAnimation::new(SpringConfig::new(460.0, 28.0, 1.0)).to(if on {
                                18.0
                            } else {
                                0.0
                            }),
                            |el, x| el.ml(px(x)),
                        ),
                )
        };

        let fx_summary = if !has_fx {
            "Off".to_string()
        } else {
            let mut parts: Vec<String> = Vec::new();
            if (self.fx_speed - 1.0).abs() > 0.005 {
                parts.push(format!("{:.2}×", self.fx_speed));
            }
            if !self.fx_link_speed_pitch && self.fx_pitch_st.abs() > 0.05 {
                parts.push(format!("{:+.1}st", self.fx_pitch_st));
            }
            if self.fx_reverb {
                parts.push("Reverb".to_string());
            }
            parts.join(" • ")
        };

        let speed_label = format!("{:.2}×", self.fx_speed);
        let pitch_label = if self.fx_pitch_st > 0.05 {
            format!("+{:.1} st", self.fx_pitch_st)
        } else if self.fx_pitch_st < -0.05 {
            format!("{:.1} st", self.fx_pitch_st)
        } else {
            "0.0 st".to_string()
        };

        let vibes: [(&str, f32, bool); 4] = [
            ("Normal", 1.0, false),
            ("Slowed", 0.82, true),
            ("Nightcore", 1.25, false),
            ("Chopped", 0.74, true),
        ];

        div()
            .id("tools-tray-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.tray_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("tools-tray-card")
                    .absolute()
                    .bottom(px(94.0))
                    .right(px(24.0))
                    .w(px(tray_w))
                    .p(px(14.0))
                    .rounded(px(22.0))
                    // Distinct cool studio-alabaster shell + crisp border + deep elevation shadow
                    // so it pops unmistakably off the pure-white app canvas!
                    .bg(color(0xF1F2F7))
                    .border_1()
                    .border_color(color(0xD4D6E2))
                    .shadow(vec![
                        make_shadow(0x111114, 0.22, 16.0, 42.0),
                        make_shadow(0x111114, 0.08, 3.0, 10.0),
                    ])
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(match self.tray_view {
                                TrayView::Menu => {
                                    // ── View 1: Compact, Extensible Windows-Style Studio Tools Menu ──
                                    let eq_badge = if eq_on {
                                        self.eq_preset_name.to_string()
                                    } else {
                                        "Off".to_string()
                                    };
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .px(px(4.0))
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .font_family(FONT_DISPLAY)
                                                        .text_size(px(14.0))
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Studio Tools"),
                                                ),
                                        )
                                        // Compact Tile 1: Audio FX (Speed, Pitch & Reverb)
                                        .child(
                                            div()
                                                .id("tray-menu-audio-fx")
                                                .w_full()
                                                .h(px(46.0))
                                                .px(px(10.0))
                                                .rounded(px(13.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(if has_fx {
                                                    color(BRAND_PEACH)
                                                } else {
                                                    color(0xE2E4EE)
                                                })
                                                .shadow(vec![make_shadow(0x111114, 0.04, 1.5, 5.0)])
                                                .hover(|s| {
                                                    s.bg(color(0xFDFDFD))
                                                        .border_color(color(BRAND_PRIMARY))
                                                })
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(10.0))
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.set_tray_view(TrayView::AudioFx, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .size(px(30.0))
                                                        .flex_shrink_0()
                                                        .rounded(px(9.0))
                                                        .bg(if has_fx {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(BRAND_TINT)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            svg()
                                                                .path("icons/sparkles.svg")
                                                                .size(px(15.0))
                                                                .text_color(if has_fx {
                                                                    color(TEXT_ON_BRAND)
                                                                } else {
                                                                    color(BRAND_PRIMARY)
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Audio FX"),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .child(
                                                            div()
                                                                .px(px(7.0))
                                                                .py(px(2.0))
                                                                .rounded_full()
                                                                .bg(if has_fx {
                                                                    color(BRAND_TINT)
                                                                } else {
                                                                    color(BG_SUBTLE)
                                                                })
                                                                .text_size(px(10.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(if has_fx {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(TEXT_MUTED)
                                                                })
                                                                .child(fx_summary),
                                                        )
                                                        .child(
                                                            svg()
                                                                .path("icons/chevron-right.svg")
                                                                .size(px(12.0))
                                                                .text_color(color(TEXT_MUTED)),
                                                        ),
                                                ),
                                        )
                                        // Compact Tile 2: 10-Band Studio Equalizer
                                        .child(
                                            div()
                                                .id("tray-menu-equalizer")
                                                .w_full()
                                                .h(px(46.0))
                                                .px(px(10.0))
                                                .rounded(px(13.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(if eq_on {
                                                    color(BRAND_PEACH)
                                                } else {
                                                    color(0xE2E4EE)
                                                })
                                                .shadow(vec![make_shadow(0x111114, 0.04, 1.5, 5.0)])
                                                .hover(|s| {
                                                    s.bg(color(0xFDFDFD))
                                                        .border_color(color(BRAND_PRIMARY))
                                                })
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(10.0))
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.set_tray_view(TrayView::Equalizer, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .size(px(30.0))
                                                        .flex_shrink_0()
                                                        .rounded(px(9.0))
                                                        .bg(if eq_on {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(BRAND_TINT)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            svg()
                                                                .path("icons/sliders.svg")
                                                                .size(px(15.0))
                                                                .text_color(if eq_on {
                                                                    color(TEXT_ON_BRAND)
                                                                } else {
                                                                    color(BRAND_PRIMARY)
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Equalizer"),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .child(
                                                            div()
                                                                .px(px(7.0))
                                                                .py(px(2.0))
                                                                .rounded_full()
                                                                .bg(if eq_on {
                                                                    color(BRAND_TINT)
                                                                } else {
                                                                    color(BG_SUBTLE)
                                                                })
                                                                .text_size(px(10.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(if eq_on {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(TEXT_MUTED)
                                                                })
                                                                .child(eq_badge),
                                                        )
                                                        .child(
                                                            svg()
                                                                .path("icons/chevron-right.svg")
                                                                .size(px(12.0))
                                                                .text_color(color(TEXT_MUTED)),
                                                        ),
                                                ),
                                        )
                                        // Compact Tile 3: Visual Lyrics Studio (Syllable-Synced Kinetic Modes)
                                        .child({
                                            let vis_on = self.visual_open;
                                            let vis_badge = if vis_on {
                                                self.visual_lyrics_mode.label().to_string()
                                            } else {
                                                "2 Modes".to_string()
                                            };
                                            div()
                                                .id("tray-menu-visual-lyrics")
                                                .w_full()
                                                .h(px(46.0))
                                                .px(px(10.0))
                                                .rounded(px(13.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(if vis_on {
                                                    color(BRAND_PEACH)
                                                } else {
                                                    color(0xE2E4EE)
                                                })
                                                .shadow(vec![make_shadow(0x111114, 0.04, 1.5, 5.0)])
                                                .hover(|s| {
                                                    s.bg(color(0xFDFDFD))
                                                        .border_color(color(BRAND_PRIMARY))
                                                })
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(10.0))
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.set_tray_view(TrayView::VisualLyrics, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .size(px(30.0))
                                                        .flex_shrink_0()
                                                        .rounded(px(9.0))
                                                        .bg(if vis_on {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(BRAND_TINT)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            svg()
                                                                .path("icons/lyrics.svg")
                                                                .size(px(15.0))
                                                                .text_color(if vis_on {
                                                                    color(TEXT_ON_BRAND)
                                                                } else {
                                                                    color(BRAND_PRIMARY)
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Visual Lyrics"),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .child(
                                                            div()
                                                                .px(px(7.0))
                                                                .py(px(2.0))
                                                                .rounded_full()
                                                                .bg(if vis_on {
                                                                    color(BRAND_TINT)
                                                                } else {
                                                                    color(BG_SUBTLE)
                                                                })
                                                                .text_size(px(10.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(if vis_on {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(TEXT_MUTED)
                                                                })
                                                                .child(vis_badge),
                                                        )
                                                        .child(
                                                            svg()
                                                                .path("icons/chevron-right.svg")
                                                                .size(px(12.0))
                                                                .text_color(color(TEXT_MUTED)),
                                                        ),
                                                )
                                        })
                                        // Compact Tile 4: Sleeper (Sleep Timer)
                                        .child({
                                            let slp_on = self.has_active_sleep_timer();
                                            let slp_badge = if let Some(secs) = self.sleep_remaining_secs() {
                                                let m = secs / 60;
                                                let s = secs % 60;
                                                format!("{m:02}:{s:02}")
                                            } else if self.sleep_end_of_track {
                                                "Track end".to_string()
                                            } else {
                                                "Off".to_string()
                                            };
                                            div()
                                                .id("tray-menu-sleeper")
                                                .w_full()
                                                .h(px(46.0))
                                                .px(px(10.0))
                                                .rounded(px(13.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(if slp_on {
                                                    color(BRAND_PEACH)
                                                } else {
                                                    color(0xE2E4EE)
                                                })
                                                .shadow(vec![make_shadow(0x111114, 0.04, 1.5, 5.0)])
                                                .hover(|s| {
                                                    s.bg(color(0xFDFDFD))
                                                        .border_color(color(BRAND_PRIMARY))
                                                })
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(10.0))
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.set_tray_view(TrayView::Sleeper, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .size(px(30.0))
                                                        .flex_shrink_0()
                                                        .rounded(px(9.0))
                                                        .bg(if slp_on {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(BRAND_TINT)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            svg()
                                                                .path("icons/pause.svg")
                                                                .size(px(14.0))
                                                                .text_color(if slp_on {
                                                                    color(TEXT_ON_BRAND)
                                                                } else {
                                                                    color(BRAND_PRIMARY)
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Sleeper"),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .child(
                                                            div()
                                                                .px(px(7.0))
                                                                .py(px(2.0))
                                                                .rounded_full()
                                                                .bg(if slp_on {
                                                                    color(BRAND_TINT)
                                                                } else {
                                                                    color(BG_SUBTLE)
                                                                })
                                                                .text_size(px(10.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(if slp_on {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(TEXT_MUTED)
                                                                })
                                                                .child(slp_badge),
                                                        )
                                                        .child(
                                                            svg()
                                                                .path("icons/chevron-right.svg")
                                                                .size(px(12.0))
                                                                .text_color(color(TEXT_MUTED)),
                                                        ),
                                                )
                                        })
                                        .into_any_element()
                                }
                                TrayView::AudioFx => {
                                // ── View 2: Original Loom Audio FX Studio (Fully Spring-Animated!) ──
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(11.0))
                                    // Header with Back to Studio Tools Menu + Reset
                                    .child(
                                        div()
                                            .w_full()
                                            .px(px(2.0))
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
                                                            .id("tray-back-to-menu")
                                                            .size(px(28.0))
                                                            .rounded(px(9.0))
                                                            .bg(color(BG_WHITE))
                                                            .border_1()
                                                            .border_color(color(0xE0E2EC))
                                                            .hover(|s| s.bg(color(BG_SUBTLE)))
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                |this, _ev, _win, cx| {
                                                                    this.set_tray_view(
                                                                        TrayView::Menu,
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                svg()
                                                                    .path("icons/chevron-left.svg")
                                                                    .size(px(13.0))
                                                                    .text_color(color(TEXT_PRIMARY)),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_family(FONT_DISPLAY)
                                                            .text_size(px(15.0))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child("Audio FX"),
                                                    ),
                                            )
                                            .when(has_fx, |d| {
                                                d.child(
                                                    div()
                                                        .id("tray-fx-reset")
                                                        .px(px(10.0))
                                                        .py(px(4.0))
                                                        .rounded(px(8.0))
                                                        .bg(color(BRAND_TINT))
                                                        .border_1()
                                                        .border_color(color(BRAND_PEACH))
                                                        .hover(|s| s.bg(color(0xFDE0D2)))
                                                        .text_size(px(11.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(BRAND_PRIMARY))
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            |this, _ev, _win, cx| {
                                                                this.reset_fx(cx);
                                                            },
                                                        ))
                                                        .child("Reset"),
                                                )
                                            }),
                                    )
                                    // 1. One-Click Musical Vibe Chips (Original Loom Concept)
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_row()
                                            .gap(px(6.0))
                                            .children(vibes.into_iter().enumerate().map(
                                                |(i, (name, spd, rev_on))| {
                                                    let active = (self.fx_speed - spd).abs() < 0.02
                                                        && self.fx_reverb == rev_on
                                                        && self.fx_link_speed_pitch;
                                                    div()
                                                        .id(ElementId::Name(
                                                            format!("fx-vibe-{i}").into(),
                                                        ))
                                                        .flex_1()
                                                        .h(px(30.0))
                                                        .rounded(px(10.0))
                                                        .bg(if active {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(BG_WHITE)
                                                        })
                                                        .border_1()
                                                        .border_color(if active {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(0xE2E4EE)
                                                        })
                                                        .hover(move |s| {
                                                            if active {
                                                                s
                                                            } else {
                                                                s.border_color(color(BRAND_PEACH))
                                                                    .bg(color(BRAND_TINT))
                                                            }
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            move |this, _ev, _win, cx| {
                                                                this.apply_fx_vibe(spd, rev_on, cx);
                                                            },
                                                        ))
                                                        .child(
                                                            div()
                                                                .text_size(px(11.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(if active {
                                                                    color(TEXT_ON_BRAND)
                                                                } else {
                                                                    color(TEXT_PRIMARY)
                                                                })
                                                                .child(name),
                                                        )
                                                },
                                            )),
                                    )
                                    // 2. Tempo Studio Card (Spring-Animated Slider + Quick Multipliers)
                                    .child(
                                        div()
                                            .w_full()
                                            .p(px(13.0))
                                            .rounded(px(16.0))
                                            .bg(color(BG_WHITE))
                                            .border_1()
                                            .border_color(color(0xE2E4EE))
                                            .shadow(vec![make_shadow(0x111114, 0.04, 2.0, 6.0)])
                                            .flex()
                                            .flex_col()
                                            .gap(px(10.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_baseline()
                                                            .gap(px(8.0))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child("TEMPO"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("fx-speed-readout")
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(18.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .hover(|s| {
                                                                        s.text_color(color(
                                                                            BRAND_PRIMARY,
                                                                        ))
                                                                    })
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_speed(
                                                                                1.0, cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child(speed_label),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .gap(px(4.0))
                                                            .child(
                                                                div()
                                                                    .id("fx-speed-minus")
                                                                    .w(px(28.0))
                                                                    .h(px(26.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BG_SUBTLE))
                                                                    .hover(|s| s.bg(color(BG_HOVER)))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .text_size(px(14.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_speed(
                                                                                this.fx_speed
                                                                                    - 0.05,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child("−"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("fx-speed-plus")
                                                                    .w(px(28.0))
                                                                    .h(px(26.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BG_SUBTLE))
                                                                    .hover(|s| s.bg(color(BG_HOVER)))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .text_size(px(14.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_speed(
                                                                                this.fx_speed
                                                                                    + 0.05,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child("+"),
                                                            ),
                                                    ),
                                            )
                                            // Spring-Animated Continuous Tempo Slider
                                            .child(
                                                div()
                                                    .w_full()
                                                    .on_children_prepainted({
                                                        let entity = cx.entity().clone();
                                                        move |bounds_list, _win, cx| {
                                                            if let Some(b) =
                                                                bounds_list.first().copied()
                                                            {
                                                                entity.update(cx, |this, _| {
                                                                    this.fx_speed_bounds = Some(b);
                                                                });
                                                            }
                                                        }
                                                    })
                                                    .child(
                                                        div()
                                                            .id("fx-speed-ruler")
                                                            .w_full()
                                                            .h(px(22.0))
                                                            .flex()
                                                            .items_center()
                                                            .cursor_pointer()
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(
                                                                    |this,
                                                                     ev: &MouseDownEvent,
                                                                     _win,
                                                                     cx| {
                                                                        cx.stop_propagation();
                                                                        this.dragging_speed = true;
                                                                        this.speed_from_mouse_x(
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
                                                                    .h(px(6.0))
                                                                    .rounded_full()
                                                                    .bg(color(0xEAEBF2))
                                                                    // Center 1.0x notch
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .top(px(-2.0))
                                                                            .left(gpui::relative(
                                                                                0.5,
                                                                            ))
                                                                            .ml(px(-1.0))
                                                                            .w(px(2.0))
                                                                            .h(px(10.0))
                                                                            .rounded_full()
                                                                            .bg(color(0xC6C8D6)),
                                                                    )
                                                                    // Spring-animated peach fill
                                                                    .child(
                                                                        div()
                                                                            .h_full()
                                                                            .rounded_full()
                                                                            .bg(color(
                                                                                BRAND_PRIMARY,
                                                                            ))
                                                                            .with_spring(
                                                                                "fx-speed-fill",
                                                                                SpringAnimation::new(
                                                                                    SpringConfig::new(
                                                                                        380.0,
                                                                                        28.0,
                                                                                        1.0,
                                                                                    ),
                                                                                )
                                                                                .to(speed_ratio),
                                                                                |el, r| {
                                                                                    el.w(gpui::relative(
                                                                                        r.clamp(0.0, 1.0),
                                                                                    ))
                                                                                },
                                                                            ),
                                                                    )
                                                                    // Spring-animated glowing thumb
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .top(px(-5.0))
                                                                            .ml(px(-8.0))
                                                                            .size(px(16.0))
                                                                            .rounded_full()
                                                                            .bg(color(BG_WHITE))
                                                                            .border_2()
                                                                            .border_color(color(
                                                                                BRAND_PRIMARY,
                                                                            ))
                                                                            .shadow(vec![
                                                                                make_shadow(
                                                                                    BRAND_PRIMARY,
                                                                                    0.32,
                                                                                    2.0,
                                                                                    8.0,
                                                                                ),
                                                                            ])
                                                                            .with_spring(
                                                                                "fx-speed-thumb",
                                                                                SpringAnimation::new(
                                                                                    SpringConfig::new(
                                                                                        380.0,
                                                                                        28.0,
                                                                                        1.0,
                                                                                    ),
                                                                                )
                                                                                .to(speed_ratio),
                                                                                |el, r| {
                                                                                    el.left(gpui::relative(
                                                                                        r.clamp(0.0, 1.0),
                                                                                    ))
                                                                                },
                                                                            ),
                                                                    ),
                                                            ),
                                                    ),
                                            )
                                            // Spring-Sliding Preset Multiplier Strip
                                            .child(
                                                div()
                                                    .relative()
                                                    .w_full()
                                                    .h(px(30.0))
                                                    .p(px(2.0))
                                                    .rounded(px(9.0))
                                                    .bg(color(0xF1F2F7))
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .when_some(matched_preset, |d, p_idx| {
                                                        let step_w = 49.0f32;
                                                        d.child(
                                                            div()
                                                                .absolute()
                                                                .top(px(2.0))
                                                                .left(px(2.0))
                                                                .w(px(step_w))
                                                                .h(px(26.0))
                                                                .rounded(px(7.0))
                                                                .bg(color(BG_WHITE))
                                                                .shadow(vec![make_shadow(
                                                                    0x111114, 0.08, 1.0, 4.0,
                                                                )])
                                                                .with_spring(
                                                                    "fx-preset-pill",
                                                                    SpringAnimation::new(
                                                                        SpringConfig::new(
                                                                            420.0, 30.0, 1.0,
                                                                        ),
                                                                    )
                                                                    .to((p_idx as f32) * step_w),
                                                                    |el, x| el.left(px(2.0 + x)),
                                                                ),
                                                        )
                                                    })
                                                    .children(presets.into_iter().enumerate().map(
                                                        |(i, val)| {
                                                            let active =
                                                                matched_preset == Some(i);
                                                            let lbl = if (val * 100.0).round()
                                                                as i32
                                                                % 10
                                                                == 0
                                                            {
                                                                format!("{val:.1}×")
                                                            } else {
                                                                format!("{val:.2}×")
                                                            };
                                                            div()
                                                                .id(ElementId::Name(
                                                                    format!("fx-preset-{i}").into(),
                                                                ))
                                                                .relative()
                                                                .flex_1()
                                                                .h_full()
                                                                .rounded(px(7.0))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |this, _ev, _win, cx| {
                                                                        this.set_fx_speed(val, cx);
                                                                    },
                                                                ))
                                                                .child(
                                                                    div()
                                                                        .text_size(px(11.0))
                                                                        .font_weight(if active {
                                                                            gpui::FontWeight::BOLD
                                                                        } else {
                                                                            gpui::FontWeight::MEDIUM
                                                                        })
                                                                        .text_color(if active {
                                                                            color(BRAND_PRIMARY)
                                                                        } else {
                                                                            color(TEXT_SECONDARY)
                                                                        })
                                                                        .child(lbl),
                                                                )
                                                        },
                                                    )),
                                            ),
                                    )
                                    // 3. Pitch Studio Card (Spring-Animated Bipolar Slider)
                                    .child(
                                        div()
                                            .w_full()
                                            .p(px(13.0))
                                            .rounded(px(16.0))
                                            .bg(color(BG_WHITE))
                                            .border_1()
                                            .border_color(color(0xE2E4EE))
                                            .shadow(vec![make_shadow(0x111114, 0.04, 2.0, 6.0)])
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_baseline()
                                                            .gap(px(8.0))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child("PITCH"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("fx-pitch-readout")
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(17.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .hover(|s| {
                                                                        s.text_color(color(
                                                                            BRAND_PRIMARY,
                                                                        ))
                                                                    })
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_pitch(
                                                                                0.0, cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child(pitch_label),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .gap(px(4.0))
                                                            .child(
                                                                div()
                                                                    .id("fx-pitch-minus")
                                                                    .w(px(28.0))
                                                                    .h(px(26.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BG_SUBTLE))
                                                                    .hover(|s| s.bg(color(BG_HOVER)))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .text_size(px(14.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_pitch(
                                                                                this.fx_pitch_st
                                                                                    - 0.5,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child("−"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("fx-pitch-plus")
                                                                    .w(px(28.0))
                                                                    .h(px(26.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BG_SUBTLE))
                                                                    .hover(|s| s.bg(color(BG_HOVER)))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .text_size(px(14.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_pitch(
                                                                                this.fx_pitch_st
                                                                                    + 0.5,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child("+"),
                                                            ),
                                                    ),
                                            )
                                            // Spring-Animated Bipolar Center-Origin Pitch Slider
                                            .child(
                                                div()
                                                    .w_full()
                                                    .on_children_prepainted({
                                                        let entity = cx.entity().clone();
                                                        move |bounds_list, _win, cx| {
                                                            if let Some(b) =
                                                                bounds_list.first().copied()
                                                            {
                                                                entity.update(cx, |this, _| {
                                                                    this.fx_pitch_bounds = Some(b);
                                                                });
                                                            }
                                                        }
                                                    })
                                                    .child(
                                                        div()
                                                            .id("fx-pitch-ruler")
                                                            .w_full()
                                                            .h(px(22.0))
                                                            .flex()
                                                            .items_center()
                                                            .cursor_pointer()
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(
                                                                    |this,
                                                                     ev: &MouseDownEvent,
                                                                     _win,
                                                                     cx| {
                                                                        cx.stop_propagation();
                                                                        this.dragging_pitch = true;
                                                                        this.pitch_from_mouse_x(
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
                                                                    .h(px(6.0))
                                                                    .rounded_full()
                                                                    .bg(color(0xEAEBF2))
                                                                    // Center 0.0 st notch
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .top(px(-2.0))
                                                                            .left(gpui::relative(
                                                                                0.5,
                                                                            ))
                                                                            .ml(px(-1.0))
                                                                            .w(px(2.0))
                                                                            .h(px(10.0))
                                                                            .rounded_full()
                                                                            .bg(color(0xC6C8D6)),
                                                                    )
                                                                    // Spring-animated bipolar fill from 0.5 center
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .top_0()
                                                                            .h_full()
                                                                            .rounded_full()
                                                                            .bg(color(
                                                                                BRAND_PRIMARY,
                                                                            ))
                                                                            .with_spring(
                                                                                "fx-pitch-fill",
                                                                                SpringAnimation::new(
                                                                                    SpringConfig::new(
                                                                                        380.0,
                                                                                        28.0,
                                                                                        1.0,
                                                                                    ),
                                                                                )
                                                                                .to(pitch_ratio),
                                                                                |el, r| {
                                                                                    let rc = r.clamp(0.0, 1.0);
                                                                                    let start = rc.min(0.5);
                                                                                    let span = (rc - 0.5).abs();
                                                                                    el.left(gpui::relative(start))
                                                                                        .w(gpui::relative(span))
                                                                                },
                                                                            ),
                                                                    )
                                                                    // Spring-animated thumb
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .top(px(-5.0))
                                                                            .ml(px(-8.0))
                                                                            .size(px(16.0))
                                                                            .rounded_full()
                                                                            .bg(color(BG_WHITE))
                                                                            .border_2()
                                                                            .border_color(color(
                                                                                BRAND_PRIMARY,
                                                                            ))
                                                                            .shadow(vec![
                                                                                make_shadow(
                                                                                    BRAND_PRIMARY,
                                                                                    0.32,
                                                                                    2.0,
                                                                                    8.0,
                                                                                ),
                                                                            ])
                                                                            .with_spring(
                                                                                "fx-pitch-thumb",
                                                                                SpringAnimation::new(
                                                                                    SpringConfig::new(
                                                                                        380.0,
                                                                                        28.0,
                                                                                        1.0,
                                                                                    ),
                                                                                )
                                                                                .to(pitch_ratio),
                                                                                |el, r| {
                                                                                    el.left(gpui::relative(
                                                                                        r.clamp(0.0, 1.0),
                                                                                    ))
                                                                                },
                                                                            ),
                                                                    ),
                                                            ),
                                                    ),
                                            ),
                                    )
                                    // 4. Spring-Animated Switches Card
                                    .child(
                                        div()
                                            .w_full()
                                            .px(px(13.0))
                                            .py(px(10.0))
                                            .rounded(px(16.0))
                                            .bg(color(BG_WHITE))
                                            .border_1()
                                            .border_color(color(0xE2E4EE))
                                            .shadow(vec![make_shadow(0x111114, 0.04, 2.0, 6.0)])
                                            .flex()
                                            .flex_col()
                                            .gap(px(10.0))
                                            // Switch 1: Vinyl Link
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.0))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .flex()
                                                            .flex_col()
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.5))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Vinyl Link"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child("Lock pitch to speed"),
                                                            ),
                                                    )
                                                    .child(
                                                        render_spring_switch(
                                                            "fx-link-toggle",
                                                            "fx-link-knob",
                                                            self.fx_link_speed_pitch,
                                                        )
                                                        .on_click(cx.listener(
                                                            |this, _ev, _win, cx| {
                                                                this.toggle_fx_link(cx);
                                                            },
                                                        )),
                                                    ),
                                            )
                                            .child(
                                                div().h(px(1.0)).w_full().bg(color(0xEFEFF5)),
                                            )
                                            // Switch 2: Stereo Reverb
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.0))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .flex()
                                                            .flex_col()
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_row()
                                                                    .items_center()
                                                                    .gap(px(5.0))
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(12.5))
                                                                            .font_weight(
                                                                                gpui::FontWeight::SEMIBOLD,
                                                                            )
                                                                            .text_color(color(
                                                                                TEXT_PRIMARY,
                                                                            ))
                                                                            .child("Stereo Reverb"),
                                                                    )
                                                                    .child(
                                                                        svg()
                                                                            .path(
                                                                                "icons/sparkles.svg",
                                                                            )
                                                                            .size(px(12.0))
                                                                            .text_color(
                                                                                if self.fx_reverb {
                                                                                    color(
                                                                                        BRAND_PRIMARY,
                                                                                    )
                                                                                } else {
                                                                                    color(TEXT_MUTED)
                                                                                },
                                                                            ),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child(
                                                                        "Atmospheric room space",
                                                                    ),
                                                            ),
                                                    )
                                                    .child(
                                                        render_spring_switch(
                                                            "fx-reverb-toggle",
                                                            "fx-reverb-knob",
                                                            self.fx_reverb,
                                                        )
                                                        .on_click(cx.listener(
                                                            |this, _ev, _win, cx| {
                                                                this.fx_reverb = !this.fx_reverb;
                                                                this.sync_audio_fx();
                                                                cx.notify();
                                                            },
                                                        )),
                                                    ),
                                            )
                                            .child(
                                                div().h(px(1.0)).w_full().bg(color(0xEFEFF5)),
                                            )
                                            // Switch 3: Persist across tracks
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.0))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .flex()
                                                            .flex_col()
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.5))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Keep Across Tracks"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child(
                                                                        "Persist FX on next song",
                                                                    ),
                                                            ),
                                                    )
                                                    .child(
                                                        render_spring_switch(
                                                            "fx-keep-toggle",
                                                            "fx-keep-knob",
                                                            self.fx_keep_across_tracks,
                                                        )
                                                        .on_click(cx.listener(
                                                            |this, _ev, _win, cx| {
                                                                this.fx_keep_across_tracks =
                                                                    !this.fx_keep_across_tracks;
                                                                cx.notify();
                                                            },
                                                        )),
                                                    ),
                                            ),
                                    )
                                    .into_any_element()
                                }
                                TrayView::Equalizer => {
                                    // ── View 3: Original 10-Band Loom Studio Equalizer ──
                                    let band_labels: [&str; 10] = [
                                        "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k",
                                        "16k",
                                    ];
                                    let eq_cats: [(EqCategory, &str); 3] = [
                                        (EqCategory::Enhance, "Enhance"),
                                        (EqCategory::Genres, "Genres"),
                                        (EqCategory::Devices, "Devices"),
                                    ];
                                    let cat_idx = self.eq_category.index();

                                    let presets_list: &[(&'static str, [f32; 10])] =
                                        match self.eq_category {
                                            EqCategory::Enhance => &[
                                                ("Flat", [0.0; 10]),
                                                (
                                                    "Bass Boost",
                                                    [5.5, 5.0, 3.5, 1.5, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0],
                                                ),
                                                (
                                                    "Sub-Bass",
                                                    [7.5, 5.5, 2.0, 0.0, -0.5, 0.0, 0.0, 0.5, 0.5, 0.0],
                                                ),
                                                (
                                                    "Mid-Bass",
                                                    [1.5, 4.0, 6.0, 4.0, 1.0, 0.0, 0.0, 0.5, 0.5, 0.0],
                                                ),
                                                (
                                                    "Vocals",
                                                    [-1.5, -1.0, 0.0, 1.5, 3.5, 4.5, 4.0, 2.5, 1.0, 0.5],
                                                ),
                                                (
                                                    "Treble",
                                                    [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 4.5, 5.5, 6.0],
                                                ),
                                                (
                                                    "Loudness",
                                                    [5.0, 4.0, 2.0, 0.0, -1.5, -1.0, 0.5, 2.5, 4.5, 5.0],
                                                ),
                                            ],
                                            EqCategory::Genres => &[
                                                (
                                                    "Hip-Hop",
                                                    [5.5, 4.5, 2.5, 1.0, -1.0, 0.0, 1.5, 2.5, 3.0, 2.0],
                                                ),
                                                (
                                                    "Electronic",
                                                    [6.0, 5.0, 2.0, 0.0, -1.5, 0.5, 1.5, 3.5, 4.5, 4.0],
                                                ),
                                                (
                                                    "Pop",
                                                    [1.5, 2.5, 2.0, 0.5, 0.0, 1.0, 2.0, 2.5, 2.0, 1.5],
                                                ),
                                                (
                                                    "Rock",
                                                    [4.0, 3.0, 1.5, -0.5, -1.5, 0.5, 2.5, 3.5, 3.5, 2.5],
                                                ),
                                                (
                                                    "R&B",
                                                    [4.5, 4.0, 2.5, 1.0, -0.5, 1.0, 2.0, 1.5, 2.0, 2.5],
                                                ),
                                                (
                                                    "Jazz",
                                                    [2.0, 1.5, 1.0, 2.0, -1.0, -0.5, 1.0, 2.0, 2.5, 2.0],
                                                ),
                                                (
                                                    "Classical",
                                                    [2.5, 2.0, 0.5, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.5],
                                                ),
                                            ],
                                            EqCategory::Devices => &[
                                                (
                                                    "Headphones",
                                                    [2.5, 2.0, 1.0, 0.0, -0.5, 0.5, 1.5, 2.0, 2.5, 3.0],
                                                ),
                                                (
                                                    "Earbuds",
                                                    [4.0, 3.0, 1.5, 0.0, 0.5, 1.5, 2.0, 2.5, 2.0, 1.5],
                                                ),
                                                (
                                                    "Laptop",
                                                    [-2.0, 3.0, 4.5, 3.0, 1.0, 1.5, 2.5, 3.0, 2.0, 1.0],
                                                ),
                                                (
                                                    "Speakers",
                                                    [1.5, 1.0, 0.5, 0.0, 0.0, 0.0, 0.5, 1.0, 1.5, 1.5],
                                                ),
                                                (
                                                    "Car Audio",
                                                    [3.5, 2.5, -1.0, -1.5, 0.5, 1.5, 2.5, 2.5, 3.0, 2.0],
                                                ),
                                                (
                                                    "Late Night",
                                                    [-4.0, -2.5, -1.0, 0.5, 2.0, 3.0, 2.5, 1.5, 0.5, -0.5],
                                                ),
                                            ],
                                        };

                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap(px(11.0))
                                        // Header: Back + Title + Reset + Master Toggle
                                        .child(
                                            div()
                                                .w_full()
                                                .px(px(2.0))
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
                                                                .id("eq-back-to-menu")
                                                                .size(px(28.0))
                                                                .rounded(px(9.0))
                                                                .bg(color(BG_WHITE))
                                                                .border_1()
                                                                .border_color(color(0xE0E2EC))
                                                                .hover(|s| s.bg(color(BG_SUBTLE)))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    |this, _ev, _win, cx| {
                                                                        this.set_tray_view(
                                                                            TrayView::Menu,
                                                                            cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(
                                                                    svg()
                                                                        .path(
                                                                            "icons/chevron-left.svg",
                                                                        )
                                                                        .size(px(13.0))
                                                                        .text_color(color(
                                                                            TEXT_PRIMARY,
                                                                        )),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family(FONT_DISPLAY)
                                                                .text_size(px(15.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::BOLD,
                                                                )
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child("Equalizer"),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(8.0))
                                                        .when(eq_non_flat, |d| {
                                                            d.child(
                                                                div()
                                                                    .id("eq-reset-btn")
                                                                    .px(px(9.0))
                                                                    .py(px(4.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BRAND_TINT))
                                                                    .border_1()
                                                                    .border_color(color(
                                                                        BRAND_PEACH,
                                                                    ))
                                                                    .hover(|s| {
                                                                        s.bg(color(0xFDE0D2))
                                                                    })
                                                                    .text_size(px(11.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(
                                                                        BRAND_PRIMARY,
                                                                    ))
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.reset_eq(cx);
                                                                        },
                                                                    ))
                                                                    .child("Flat"),
                                                            )
                                                        })
                                                        .child(
                                                            render_spring_switch(
                                                                "eq-master-toggle",
                                                                "eq-master-knob",
                                                                eq_on,
                                                            )
                                                            .on_click(cx.listener(
                                                                |this, _ev, _win, cx| {
                                                                    this.eq_enabled =
                                                                        !this.eq_enabled;
                                                                    this.sync_eq();
                                                                    cx.notify();
                                                                },
                                                            )),
                                                        ),
                                                ),
                                        )
                                        // Spring-Sliding Preset Category Bar (Enhance | Genres | Devices)
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .h(px(32.0))
                                                .p(px(2.0))
                                                .rounded(px(10.0))
                                                .bg(color(0xE4E6F0))
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .child({
                                                    let step_w = 134.0f32;
                                                    div()
                                                        .absolute()
                                                        .top(px(2.0))
                                                        .left(px(2.0))
                                                        .w(px(step_w))
                                                        .h(px(28.0))
                                                        .rounded(px(8.0))
                                                        .bg(color(BG_WHITE))
                                                        .shadow(vec![make_shadow(
                                                            0x111114, 0.08, 1.0, 4.0,
                                                        )])
                                                        .with_spring(
                                                            "eq-cat-pill",
                                                            SpringAnimation::new(
                                                                SpringConfig::new(420.0, 30.0, 1.0),
                                                            )
                                                            .to((cat_idx as f32) * step_w),
                                                            |el, x| el.left(px(2.0 + x)),
                                                        )
                                                })
                                                .children(eq_cats.into_iter().map(
                                                    |(cat, label)| {
                                                        let active = self.eq_category == cat;
                                                        div()
                                                            .id(ElementId::Name(
                                                                format!("eq-cat-{label}").into(),
                                                            ))
                                                            .relative()
                                                            .flex_1()
                                                            .h_full()
                                                            .rounded(px(8.0))
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.eq_category = cat;
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.5))
                                                                    .font_weight(if active {
                                                                        gpui::FontWeight::BOLD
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
                                        )
                                        // Preset Chips Wrap Grid
                                        .child(
                                            div()
                                                .w_full()
                                                .flex()
                                                .flex_row()
                                                .flex_wrap()
                                                .gap(px(6.0))
                                                .children(presets_list.iter().enumerate().map(
                                                    |(i, &(name, bands))| {
                                                        let active =
                                                            self.eq_preset_name == name && eq_on;
                                                        div()
                                                            .id(ElementId::Name(
                                                                format!("eq-pre-{cat_idx}-{i}")
                                                                    .into(),
                                                            ))
                                                            .h(px(27.0))
                                                            .px(px(10.0))
                                                            .rounded(px(9.0))
                                                            .bg(if active {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color(BG_WHITE)
                                                            })
                                                            .border_1()
                                                            .border_color(if active {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color(0xE2E4EE)
                                                            })
                                                            .hover(move |s| {
                                                                if active {
                                                                    s
                                                                } else {
                                                                    s.border_color(color(
                                                                        BRAND_PEACH,
                                                                    ))
                                                                    .bg(color(BRAND_TINT))
                                                                }
                                                            })
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.apply_eq_preset(
                                                                        name, bands, cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(if active {
                                                                        color(TEXT_ON_BRAND)
                                                                    } else {
                                                                        color(TEXT_PRIMARY)
                                                                    })
                                                                    .child(name),
                                                            )
                                                    },
                                                )),
                                        )
                                        // 10-Band Vertical Studio Fader Console (Spring-Animated!)
                                        .child(
                                            div()
                                                .w_full()
                                                .px(px(10.0))
                                                .py(px(12.0))
                                                .rounded(px(16.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(color(0xE2E4EE))
                                                .shadow(vec![make_shadow(0x111114, 0.04, 2.0, 6.0)])
                                                .opacity(if eq_on { 1.0 } else { 0.52 })
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(2.0))
                                                .children((0..10).map(|i| {
                                                    let db = self.eq_bands[i];
                                                    // 0.0 = top (+12 dB), 0.5 = center (0 dB), 1.0 = bottom (-12 dB)
                                                    let top_ratio =
                                                        ((12.0 - db) / 24.0).clamp(0.0, 1.0);
                                                    let db_str = if db > 0.25 {
                                                        format!("+{:.0}", db)
                                                    } else if db < -0.25 {
                                                        format!("{:.0}", db)
                                                    } else {
                                                        "0".to_string()
                                                    };
                                                    div()
                                                        .flex_1()
                                                        .flex()
                                                        .flex_col()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        // Clickable dB value (click to snap band to 0 dB)
                                                        .child(
                                                            div()
                                                                .id(ElementId::Name(
                                                                    format!("eq-val-{i}").into(),
                                                                ))
                                                                .text_size(px(10.0))
                                                                .font_weight(if db.abs() > 0.25 {
                                                                    gpui::FontWeight::BOLD
                                                                } else {
                                                                    gpui::FontWeight::MEDIUM
                                                                })
                                                                .text_color(if db.abs() > 0.25 {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(TEXT_MUTED)
                                                                })
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |this, _ev, _win, cx| {
                                                                        this.set_eq_band(
                                                                            i, 0.0, cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(db_str),
                                                        )
                                                        // Vertical Interactive Fader Track
                                                        .child(
                                                            div()
                                                                .w(px(26.0))
                                                                .h(px(126.0))
                                                                .flex()
                                                                .justify_center()
                                                                .on_children_prepainted({
                                                                    let entity =
                                                                        cx.entity().clone();
                                                                    move |bounds_list, _win, cx| {
                                                                        if let Some(b) = bounds_list
                                                                            .first()
                                                                            .copied()
                                                                        {
                                                                            entity.update(
                                                                                cx,
                                                                                |this, _| {
                                                                                    this.eq_band_bounds
                                                                                        [i] =
                                                                                        Some(b);
                                                                                },
                                                                            );
                                                                        }
                                                                    }
                                                                })
                                                                .child(
                                                                    div()
                                                                        .id(ElementId::Name(
                                                                            format!(
                                                                                "eq-fader-{i}"
                                                                            )
                                                                            .into(),
                                                                        ))
                                                                        .w(px(26.0))
                                                                        .h(px(126.0))
                                                                        .flex()
                                                                        .justify_center()
                                                                        .cursor_pointer()
                                                                        .on_mouse_down(
                                                                            MouseButton::Left,
                                                                            cx.listener(
                                                                                move |this,
                                                                                      ev: &MouseDownEvent,
                                                                                      _win,
                                                                                      cx| {
                                                                                    cx.stop_propagation();
                                                                                    this.dragging_eq_band = Some(i);
                                                                                    this.eq_band_from_mouse_y(i, ev.position.y, cx);
                                                                                },
                                                                            ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .relative()
                                                                                .w(px(5.0))
                                                                                .h_full()
                                                                                .rounded_full()
                                                                                .bg(color(0xEAEBF2))
                                                                                // Center 0 dB hairline notch
                                                                                .child(
                                                                                    div()
                                                                                        .absolute()
                                                                                        .top(
                                                                                            gpui::relative(
                                                                                                0.5,
                                                                                            ),
                                                                                        )
                                                                                        .left(px(
                                                                                            -3.0,
                                                                                        ))
                                                                                        .w(px(11.0))
                                                                                        .h(px(1.5))
                                                                                        .rounded_full()
                                                                                        .bg(color(
                                                                                            0xCDD0DE,
                                                                                        )),
                                                                                )
                                                                                // Spring-animated bipolar fill from 0 dB center
                                                                                .child(
                                                                                    div()
                                                                                        .absolute()
                                                                                        .left_0()
                                                                                        .w_full()
                                                                                        .rounded_full()
                                                                                        .bg(color(
                                                                                            BRAND_PRIMARY,
                                                                                        ))
                                                                                        .with_spring(
                                                                                            ElementId::Name(
                                                                                                format!(
                                                                                                    "eq-fill-{i}"
                                                                                                )
                                                                                                .into(),
                                                                                            ),
                                                                                            SpringAnimation::new(
                                                                                                SpringConfig::new(
                                                                                                    380.0,
                                                                                                    28.0,
                                                                                                    1.0,
                                                                                                ),
                                                                                            )
                                                                                            .to(top_ratio),
                                                                                            |el, r| {
                                                                                                let rc = r.clamp(0.0, 1.0);
                                                                                                let start = rc.min(0.5);
                                                                                                let span = (rc - 0.5).abs();
                                                                                                el.top(gpui::relative(start))
                                                                                                    .h(gpui::relative(span))
                                                                                            },
                                                                                        ),
                                                                                )
                                                                                // Spring-animated fader thumb
                                                                                .child(
                                                                                    div()
                                                                                        .absolute()
                                                                                        .left(px(
                                                                                            -4.5,
                                                                                        ))
                                                                                        .mt(px(
                                                                                            -7.0,
                                                                                        ))
                                                                                        .size(px(
                                                                                            14.0,
                                                                                        ))
                                                                                        .rounded_full()
                                                                                        .bg(color(
                                                                                            BG_WHITE,
                                                                                        ))
                                                                                        .border_2()
                                                                                        .border_color(
                                                                                            color(
                                                                                                BRAND_PRIMARY,
                                                                                            ),
                                                                                        )
                                                                                        .shadow(vec![
                                                                                            make_shadow(
                                                                                                BRAND_PRIMARY,
                                                                                                0.28,
                                                                                                1.5,
                                                                                                6.0,
                                                                                            ),
                                                                                        ])
                                                                                        .with_spring(
                                                                                            ElementId::Name(
                                                                                                format!(
                                                                                                    "eq-thumb-{i}"
                                                                                                )
                                                                                                .into(),
                                                                                            ),
                                                                                            SpringAnimation::new(
                                                                                                SpringConfig::new(
                                                                                                    380.0,
                                                                                                    28.0,
                                                                                                    1.0,
                                                                                                ),
                                                                                            )
                                                                                            .to(top_ratio),
                                                                                            |el, r| {
                                                                                                el.top(gpui::relative(
                                                                                                    r.clamp(0.0, 1.0),
                                                                                                ))
                                                                                            },
                                                                                        ),
                                                                                ),
                                                                        ),
                                                                ),
                                                        )
                                                        // Frequency Label
                                                        .child(
                                                            div()
                                                                .text_size(px(10.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::MEDIUM,
                                                                )
                                                                .text_color(color(TEXT_MUTED))
                                                                .child(band_labels[i]),
                                                        )
                                                })),
                                        )
                                        .into_any_element()
                                }
                                TrayView::VisualLyrics => {
                                    // ── View 4: Visual Lyrics Studio Picker (Completely Separate from Classic Lyrics!) ──
                                    let has_syl = self.has_syllable_lyrics();
                                    let lyrics_pending = self.lyrics_loading
                                        || (self.current_track.is_some()
                                            && self.current_lyrics.is_none());

                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap(px(11.0))
                                        // Header: Back + Title + Syllable Sync Status Pill
                                        .child(
                                            div()
                                                .w_full()
                                                .px(px(2.0))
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
                                                                .id("vis-back-to-menu")
                                                                .size(px(28.0))
                                                                .rounded(px(9.0))
                                                                .bg(color(BG_WHITE))
                                                                .border_1()
                                                                .border_color(color(0xE0E2EC))
                                                                .hover(|s| s.bg(color(BG_SUBTLE)))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    |this, _ev, _win, cx| {
                                                                        this.set_tray_view(
                                                                            TrayView::Menu,
                                                                            cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(
                                                                    svg()
                                                                        .path(
                                                                            "icons/chevron-left.svg",
                                                                        )
                                                                        .size(px(13.0))
                                                                        .text_color(color(
                                                                            TEXT_PRIMARY,
                                                                        )),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family(FONT_DISPLAY)
                                                                .text_size(px(15.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::BOLD,
                                                                )
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child("Visual Lyrics"),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .px(px(8.0))
                                                        .py(px(3.0))
                                                        .rounded_full()
                                                        .bg(if has_syl {
                                                            color(0xDCFCE7)
                                                        } else if lyrics_pending {
                                                            color(BRAND_TINT)
                                                        } else {
                                                            color(BG_SUBTLE)
                                                        })
                                                        .text_size(px(10.0))
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(if has_syl {
                                                            color(0x15803D)
                                                        } else if lyrics_pending {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(TEXT_MUTED)
                                                        })
                                                        .child(if has_syl {
                                                            "Syllable Ready"
                                                        } else if lyrics_pending {
                                                            "Ready to Load"
                                                        } else {
                                                            "Syllable Only"
                                                        }),
                                                ),
                                        )
                                        // 2-Column Visual Mode Showcase (Tunnel & Book)
                                        .child(
                                            div()
                                                .w_full()
                                                .flex()
                                                .flex_row()
                                                .gap(px(10.0))
                                                .children(VisualLyricsMode::ALL.into_iter().map(
                                                    |m| {
                                                        let active = self.visual_open
                                                            && self.visual_lyrics_mode == m;
                                                        let lbl = m.label();
                                                        div()
                                                            .id(ElementId::Name(
                                                                format!("vis-card-{lbl}").into(),
                                                            ))
                                                            .flex_1()
                                                            .p(px(8.0))
                                                            .rounded(px(15.0))
                                                            .bg(color(BG_WHITE))
                                                            .border_1()
                                                            .border_color(if active {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color(0xE2E4EE)
                                                            })
                                                            .shadow(vec![make_shadow(
                                                                0x111114, 0.05, 2.0, 6.0,
                                                            )])
                                                            .opacity(
                                                                if has_syl || lyrics_pending {
                                                                    1.0
                                                                } else {
                                                                    0.56
                                                                },
                                                            )
                                                            .hover(move |s| {
                                                                s.border_color(color(BRAND_PRIMARY))
                                                            })
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(8.0))
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.open_visual_lyrics_mode(
                                                                        m, cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                visual_lyrics::render_mode_preview_swatch(m),
                                                            )
                                                            .child(
                                                                div()
                                                                    .px(px(2.0))
                                                                    .flex()
                                                                    .flex_row()
                                                                    .items_center()
                                                                    .justify_between()
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(12.5))
                                                                            .font_weight(
                                                                                gpui::FontWeight::SEMIBOLD,
                                                                            )
                                                                            .text_color(if active {
                                                                                color(BRAND_PRIMARY)
                                                                            } else {
                                                                                color(TEXT_PRIMARY)
                                                                            })
                                                                            .child(lbl),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(10.0))
                                                                            .text_color(color(
                                                                                TEXT_MUTED,
                                                                            ))
                                                                            .child(m.tag()),
                                                                    ),
                                                            )
                                                    },
                                                )),
                                        )
                                        .into_any_element()
                                }
                                TrayView::Sleeper => {
                                    let slp_on = self.has_active_sleep_timer();
                                    let rem_secs = self.sleep_remaining_secs();
                                    let eot = self.sleep_end_of_track;
                                    let presets_mins: [u64; 6] = [10, 15, 30, 45, 60, 90];

                                    div()
                                        .w_full()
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
                                                            div()
                                                                .id("tray-slp-back")
                                                                .size(px(26.0))
                                                                .rounded(px(8.0))
                                                                .bg(color(BG_SUBTLE))
                                                                .hover(|s| s.bg(color(BG_HOVER)))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    |this, _ev, _win, cx| {
                                                                        this.set_tray_view(
                                                                            TrayView::Menu,
                                                                            cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(
                                                                    svg()
                                                                        .path("icons/chevron-left.svg")
                                                                        .size(px(13.0))
                                                                        .text_color(color(
                                                                            TEXT_PRIMARY,
                                                                        )),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family(FONT_DISPLAY)
                                                                .text_size(px(14.5))
                                                                .font_weight(gpui::FontWeight::BOLD)
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child("Sleeper"),
                                                        ),
                                                )
                                                .when(slp_on, |d| {
                                                    d.child(
                                                        div()
                                                            .id("tray-slp-off")
                                                            .px(px(9.0))
                                                            .py(px(4.0))
                                                            .rounded(px(8.0))
                                                            .bg(color(crate::theme::DANGER_BG))
                                                            .hover(|s| s.opacity(0.88))
                                                            .cursor_pointer()
                                                            .text_size(px(11.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(DANGER))
                                                            .on_click(cx.listener(
                                                                |this, _ev, _win, cx| {
                                                                    this.cancel_sleep_timer(cx);
                                                                },
                                                            ))
                                                            .child("Turn Off"),
                                                    )
                                                }),
                                        )
                                        // Live Countdown Card
                                        .child(
                                            div()
                                                .w_full()
                                                .p(px(14.0))
                                                .rounded(px(14.0))
                                                .bg(if slp_on {
                                                    color(BRAND_TINT)
                                                } else {
                                                    color(BG_ALABASTER)
                                                })
                                                .border_1()
                                                .border_color(if slp_on {
                                                    color(BRAND_PRIMARY)
                                                } else {
                                                    color(BORDER_SUBTLE)
                                                })
                                                .flex()
                                                .flex_col()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    div()
                                                        .font_family(FONT_DISPLAY)
                                                        .text_size(px(if rem_secs.is_some() {
                                                            28.0
                                                        } else {
                                                            16.0
                                                        }))
                                                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                                        .text_color(if slp_on {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(TEXT_PRIMARY)
                                                        })
                                                        .child(if let Some(secs) = rem_secs {
                                                            let h = secs / 3600;
                                                            let m = (secs % 3600) / 60;
                                                            let s = secs % 60;
                                                            if h > 0 {
                                                                format!("{h}:{m:02}:{s:02}")
                                                            } else {
                                                                format!("{m:02}:{s:02}")
                                                            }
                                                        } else if eot {
                                                            "End of current track".to_string()
                                                        } else {
                                                            "Timer Off".to_string()
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .text_center()
                                                        .text_size(px(11.5))
                                                        .text_color(color(TEXT_MUTED))
                                                        .child(if slp_on {
                                                            "Music will fade out gently and pause automatically."
                                                        } else {
                                                            "Choose a duration to auto-pause before sleep."
                                                        }),
                                                )
                                                .when(rem_secs.is_some(), |d| {
                                                    d.child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .gap(px(8.0))
                                                            .child(
                                                                div()
                                                                    .id("slp-minus-5")
                                                                    .px(px(11.0))
                                                                    .py(px(4.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BG_WHITE))
                                                                    .border_1()
                                                                    .border_color(color(
                                                                        BORDER_DEFAULT,
                                                                    ))
                                                                    .hover(|s| s.bg(color(BG_SUBTLE)))
                                                                    .cursor_pointer()
                                                                    .text_size(px(11.5))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.adjust_sleep_timer_mins(-5, cx);
                                                                        },
                                                                    ))
                                                                    .child("-5 min"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("slp-plus-5")
                                                                    .px(px(11.0))
                                                                    .py(px(4.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BG_WHITE))
                                                                    .border_1()
                                                                    .border_color(color(
                                                                        BORDER_DEFAULT,
                                                                    ))
                                                                    .hover(|s| s.bg(color(BG_SUBTLE)))
                                                                    .cursor_pointer()
                                                                    .text_size(px(11.5))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.adjust_sleep_timer_mins(5, cx);
                                                                        },
                                                                    ))
                                                                    .child("+5 min"),
                                                            ),
                                                    )
                                                }),
                                        )
                                        // Quick Duration Presets
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .flex_wrap()
                                                .gap(px(7.0))
                                                .children(presets_mins.into_iter().map(|mins| {
                                                    div()
                                                        .id(ElementId::Name(
                                                            format!("slp-pre-{mins}").into(),
                                                        ))
                                                        .w(px(92.0))
                                                        .h(px(34.0))
                                                        .rounded(px(10.0))
                                                        .bg(color(BG_WHITE))
                                                        .border_1()
                                                        .border_color(color(BORDER_DEFAULT))
                                                        .hover(|s| {
                                                            s.bg(color(BRAND_TINT))
                                                                .border_color(color(BRAND_PRIMARY))
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .cursor_pointer()
                                                        .text_size(px(12.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .on_click(cx.listener(
                                                            move |this, _ev, _win, cx| {
                                                                this.set_sleep_timer_mins(mins, cx);
                                                            },
                                                        ))
                                                        .child(format!("{mins} min"))
                                                })),
                                        )
                                        // End of Track Option
                                        .child(
                                            div()
                                                .id("slp-end-of-track")
                                                .w_full()
                                                .h(px(38.0))
                                                .px(px(12.0))
                                                .rounded(px(11.0))
                                                .bg(if eot {
                                                    color(BRAND_PRIMARY)
                                                } else {
                                                    color(BG_WHITE)
                                                })
                                                .border_1()
                                                .border_color(if eot {
                                                    color(BRAND_PRIMARY)
                                                } else {
                                                    color(BORDER_DEFAULT)
                                                })
                                                .hover(|s| {
                                                    if eot {
                                                        s
                                                    } else {
                                                        s.bg(color(BRAND_TINT))
                                                            .border_color(color(BRAND_PRIMARY))
                                                    }
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .text_size(px(12.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(if eot {
                                                    color(TEXT_ON_BRAND)
                                                } else {
                                                    color(TEXT_PRIMARY)
                                                })
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.set_sleep_end_of_track(cx);
                                                }))
                                                .child("Stop at end of current track"),
                                        )
                                        .into_any_element()
                                }
                            })
                            // Smooth transition whenever switching between Studio Tools Menu & Audio FX
                            .with_animation(
                                ElementId::Name(format!("tray-view-{view_rev}").into()),
                                Animation::new(Duration::from_millis(190)),
                                |el, delta| {
                                    let ease = 1.0 - (1.0 - delta).powi(3);
                                    el.opacity(ease).pt(px((1.0 - ease) * 6.0))
                                },
                            ),
                    )
                    // Smooth spring-like slide-up + fade entrance when opening the tray
                    .with_animation(
                        ElementId::Name(format!("tray-enter-{rev}").into()),
                        Animation::new(Duration::from_millis(240)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease)
                                .bottom(px(94.0 - (1.0 - ease) * 18.0))
                        },
                    ),
            )
    }
}
