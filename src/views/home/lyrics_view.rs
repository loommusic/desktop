use super::*;

impl HomeView {
    // ─── Dynamic Ambient Live Lyrics View (GPU-Blurred Cover + Spring Line Scroll!) ─

    /// Dedicated Fullscreen Visual Lyrics Stage (completely separate from Classic Lyrics!)
    pub(super) fn render_visual_lyrics_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(track) = self.current_track.clone() else {
            return div().size_full().bg(color(0x030305)).into_any_element();
        };
        let Some(lyrics_ref) = self.current_lyrics.as_ref() else {
            return div().size_full().bg(color(0x030305)).into_any_element();
        };
        let mode = self.visual_lyrics_mode;
        let light = mode.is_light_canvas();
        let effective_ms = (self.display_pos_ms as i64 - lyrics_ref.offset_ms).max(0) as f64;
        let ambient_scene = track
            .cover_url
            .as_deref()
            .and_then(|u| self.ambient_cache.get(u))
            .cloned();
        let base_rgb = ambient_scene
            .as_ref()
            .map(|s| s.base_rgb)
            .unwrap_or(0x101016);
        let accent_rgbs: Vec<u32> = ambient_scene
            .as_ref()
            .map(|s| s.accent_rgbs.clone())
            .unwrap_or_default();
        let orbs: Vec<Arc<Image>> = ambient_scene.map(|s| s.orbs).unwrap_or_default();
        let vw = self.viewport_w.max(980.0);
        let vh = self.viewport_h.max(660.0);
        let mode_rev = self.visual_mode_rev;

        let hud_bg = if light {
            color_alpha(0xFFFFFFDC)
        } else {
            color_alpha(0x14151CCC)
        };
        let hud_border = if light {
            color_alpha(0x11121818)
        } else {
            color_alpha(0xFFFFFF1E)
        };
        let hud_text = if light {
            crate::theme::raw_color(0x111114)
        } else {
            color(TEXT_ON_BRAND)
        };
        let hud_muted = if light {
            crate::theme::raw_color(0x55555E)
        } else {
            color_alpha(0xFFFFFF99)
        };

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            // Layer 1: Full-Viewport 120fps Kinetic Visual Lyrics Canvas
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(visual_lyrics::render_visual_canvas(
                        mode,
                        &track,
                        lyrics_ref,
                        effective_ms,
                        self.anim_time_s,
                        vw,
                        vh,
                        base_rgb,
                        &accent_rgbs,
                        &orbs,
                    ))
                    .with_animation(
                        ElementId::Name(format!("vis-mode-{mode_rev}").into()),
                        Animation::new(Duration::from_millis(220)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease)
                        },
                    ),
            )
            // Layer 2: Minimal Adaptive Top Bar (Back + Draggable Region + Window Controls)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(52.0))
                    .pl(px(16.0))
                    .pr(px(8.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id("vis-back-pill")
                            .h(px(32.0))
                            .px(px(12.0))
                            .rounded(px(10.0))
                            .bg(if light {
                                color_alpha(0x11121810)
                            } else {
                                color_alpha(0xFFFFFF18)
                            })
                            .hover(move |s| {
                                s.bg(if light {
                                    color_alpha(0x1112181E)
                                } else {
                                    color_alpha(0xFFFFFF2A)
                                })
                            })
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, win, cx| {
                                if win.is_fullscreen() {
                                    win.toggle_fullscreen();
                                }
                                this.set_visual_open(false, cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/chevron-down.svg")
                                    .size(px(14.0))
                                    .text_color(hud_text),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(hud_text)
                                    .child("Back"),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .child(self.window_chrome.clone()),
            )
            // Layer 3: Minimal Floating Bottom HUD (Mini Track + Play/Pause + Tunnel / Book Switcher ONLY)
            .child(
                div()
                    .absolute()
                    .bottom(px(20.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .h(px(46.0))
                            .px(px(10.0))
                            .rounded_full()
                            .bg(hud_bg)
                            .border_1()
                            .border_color(hud_border)
                            .shadow(vec![make_shadow(0x0A0B10, 0.22, 8.0, 24.0)])
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(self.render_cover(track.cover_url.as_deref(), 28.0, 8.0))
                                    .child(
                                        div()
                                            .max_w(px(140.0))
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(12.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(hud_text)
                                            .child(track.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .id("vis-hud-play")
                                            .size(px(28.0))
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
                                            .child(
                                                svg()
                                                    .path(if self.is_playing {
                                                        "icons/pause.svg"
                                                    } else {
                                                        "icons/play.svg"
                                                    })
                                                    .size(px(12.0))
                                                    .text_color(color(TEXT_ON_BRAND)),
                                            ),
                                    ),
                            )
                            .child(div().w(px(1.0)).h(px(20.0)).bg(hud_border))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(3.0))
                                    .children(VisualLyricsMode::ALL.into_iter().map(|m| {
                                        let active = self.visual_lyrics_mode == m;
                                        let lbl = m.label();
                                        div()
                                            .id(ElementId::Name(format!("vis-hud-m-{lbl}").into()))
                                            .h(px(30.0))
                                            .px(px(12.0))
                                            .rounded_full()
                                            .bg(if active {
                                                color(BRAND_PRIMARY)
                                            } else {
                                                color_alpha(0x00000000)
                                            })
                                            .hover(move |s| {
                                                if active {
                                                    s
                                                } else {
                                                    s.bg(if light {
                                                        color_alpha(0x11121810)
                                                    } else {
                                                        color_alpha(0xFFFFFF18)
                                                    })
                                                }
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.open_visual_lyrics_mode(m, cx);
                                            }))
                                            .child(
                                                div()
                                                    .whitespace_nowrap()
                                                    .text_size(px(11.5))
                                                    .font_weight(if active {
                                                        gpui::FontWeight::BOLD
                                                    } else {
                                                        gpui::FontWeight::MEDIUM
                                                    })
                                                    .text_color(if active {
                                                        color(TEXT_ON_BRAND)
                                                    } else {
                                                        hud_muted
                                                    })
                                                    .child(lbl),
                                            )
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_lyrics_theater(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(track) = self.current_track.clone() else {
            return div()
                .size_full()
                .bg(color(0x141418))
                .flex()
                .flex_col()
                .child(self.render_top_bar(true, cx))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(15.0))
                        .text_color(color_alpha(0xFFFFFF99))
                        .child("Play a track to view live lyrics."),
                )
                .into_any_element();
        };

        let is_liked = self.liked_ids.contains(&track.id);
        let track_like = track.clone();
        let display_pos_f64 = self.display_pos_ms;
        let dur_ms = track.duration_ms.max(1);
        let progress = (self.position_ms as f32 / dur_ms as f32).clamp(0.0, 1.0);
        let vol_ratio = if self.muted { 0.0 } else { self.volume };
        let ambient_scene = track
            .cover_url
            .as_deref()
            .and_then(|u| self.ambient_cache.get(u))
            .cloned();
        let base_rgb = ambient_scene
            .as_ref()
            .map(|s| s.base_rgb)
            .unwrap_or(0x16141A);
        let t = self.anim_time_s;
        let anim_rev = self.lyrics_anim_rev;

        let m = self.lyrics_metrics();
        let vw = self.viewport_w.max(980.0);
        let vh = self.viewport_h.max(660.0);
        let orb_base = vw.max(vh * 1.45);

        // 5 continuous 120fps fluid orbital clouds sized proportionally to the full viewport
        // True center-aligned across the entire screen so fullscreen 1080p/1440p/4K glows edge-to-edge!
        let orb_motion: [(f32, f32, f32, f32); 5] = [
            (
                0.24 + 0.24 * (t * 0.46).sin(),
                0.26 + 0.28 * (t * 0.37).cos(),
                orb_base * (0.78 + 0.08 * (t * 0.52).sin()),
                0.92,
            ),
            (
                0.76 + 0.22 * (t * 0.41 + 1.9).cos(),
                0.30 + 0.28 * (t * 0.49 + 0.8).sin(),
                orb_base * (0.82 + 0.09 * (t * 0.45).cos()),
                0.88,
            ),
            (
                0.32 + 0.28 * (t * 0.35 + 3.5).sin(),
                0.76 + 0.22 * (t * 0.44 + 2.2).cos(),
                orb_base * (0.76 + 0.08 * (t * 0.50 + 1.3).sin()),
                0.86,
            ),
            (
                0.74 + 0.24 * (t * 0.51 + 4.8).cos(),
                0.74 + 0.24 * (t * 0.39 + 3.7).sin(),
                orb_base * (0.80 + 0.09 * (t * 0.47 + 2.5).cos()),
                0.84,
            ),
            (
                0.50 + 0.28 * (t * 0.55 + 2.4).cos(),
                0.50 + 0.26 * (t * 0.42 + 1.1).sin(),
                orb_base * (0.72 + 0.07 * (t * 0.36).sin()),
                0.76,
            ),
        ];

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(color(base_rgb))
            // Layer 1: Living 120fps Fluid Album-Art Aurora Mesh (scales cleanly to 1080p/1440p/4K!)
            .when_some(ambient_scene, |d, scene| {
                d.children(scene.orbs.into_iter().enumerate().map(|(i, orb_img)| {
                    let (rx, ry, sz, op) = orb_motion[i % orb_motion.len()];
                    div()
                        .absolute()
                        .left(gpui::relative(rx))
                        .top(gpui::relative(ry))
                        .ml(px(-sz * 0.5))
                        .mt(px(-sz * 0.5))
                        .size(px(sz))
                        .overflow_hidden()
                        .opacity(op)
                        // Oversize inner img by 16px per side inside overflow_hidden so atlas UV border pixels
                        // (u=0 / u=1) are clipped completely off-quad (zero GPU texture-atlas seam lines!)
                        .child(
                            div()
                                .absolute()
                                .left(px(-16.0))
                                .top(px(-16.0))
                                .size(px(sz + 32.0))
                                .child(img(orb_img).size_full().object_fit(ObjectFit::Cover)),
                        )
                }))
            })
            // Layer 2: Subtle vertical depth veil so white lyrics stay razor-legible without dulling motion
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(color_alpha(0x05040812), 0.0),
                        linear_color_stop(color_alpha(0x05040834), 1.0),
                    )),
            )
            // Layer 3: Foreground Chrome + Responsive Centered Split Stage
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    // Same Persistent Top Bar with Crisp Dark Window Controls (─ ▢ ×)!
                    .child(self.render_top_bar(true, cx))
                    // Centered Responsive Split Content Stage (fills fullscreen gracefully!)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .w_full()
                                    .max_w(px(m.stage_max_w))
                                    .h_full()
                                    .px(px(m.stage_px))
                                    .pb(px(32.0))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(m.stage_gap))
                                    // Left Deck: Responsive Crisp Cover + Title/Artist + Seek + Controls + Volume
                                    .child(
                                        div()
                                            .w(px(m.cover_size))
                                            .flex_shrink_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(m.deck_gap))
                                            .child(
                                                div()
                                                    .rounded(px(m.cover_radius))
                                                    .shadow(vec![make_shadow(
                                                        0x000000, 0.48, 18.0, 52.0,
                                                    )])
                                                    .child(self.render_cover(
                                                        track.cover_url.as_deref(),
                                                        m.cover_size,
                                                        m.cover_radius,
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(12.0))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(3.0))
                                                            .child(
                                                                div()
                                                                    .w_full()
                                                                    .whitespace_nowrap()
                                                                    .overflow_hidden()
                                                                    .text_ellipsis()
                                                                    .text_size(px(m.deck_title_sz))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(
                                                                        TEXT_ON_BRAND,
                                                                    ))
                                                                    .child(track.title.clone()),
                                                            )
                                                            .child(self.render_artist_links(
                                                                "lyrics-deck".into(),
                                                                &track.artists,
                                                                m.deck_artist_sz,
                                                                color_alpha(0xFFFFFF99),
                                                                color(TEXT_ON_BRAND),
                                                                cx,
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("lyrics-like-btn")
                                                            .size(px(m.ctrl_btn_sz))
                                                            .flex_shrink_0()
                                                            .rounded(px(11.0))
                                                            .bg(color_alpha(0xFFFFFF14))
                                                            .hover(|s| {
                                                                s.bg(color_alpha(0xFFFFFF26))
                                                            })
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.toggle_like(
                                                                        track_like.clone(),
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                svg()
                                                                    .path(if is_liked {
                                                                        "icons/heart.svg"
                                                                    } else {
                                                                        "icons/heart-outline.svg"
                                                                    })
                                                                    .size(px(m.ctrl_icon_sz * 0.9))
                                                                    .text_color(if is_liked {
                                                                        color(BRAND_PRIMARY)
                                                                    } else {
                                                                        color_alpha(0xFFFFFFCC)
                                                                    }),
                                                            ),
                                                    ),
                                            )
                                    // Seek Bar
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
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
                                                                    this.seek_bounds = Some(b);
                                                                });
                                                            }
                                                        }
                                                    })
                                                    .child(
                                                        div()
                                                            .id("lyrics-seek-track")
                                                            .h(px(16.0))
                                                            .w_full()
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
                                                                    .h(px(4.5))
                                                                    .w_full()
                                                                    .rounded_full()
                                                                    .bg(color_alpha(0xFFFFFF26))
                                                                    .child(
                                                                        div()
                                                                            .h_full()
                                                                            .w(gpui::relative(
                                                                                progress,
                                                                            ))
                                                                            .rounded_full()
                                                                            .bg(color(
                                                                                TEXT_ON_BRAND,
                                                                            )),
                                                                    ),
                                                            ),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .justify_between()
                                                    .text_size(px(11.0))
                                                    .text_color(color_alpha(0xFFFFFF77))
                                                    .child(api::format_ms(self.position_ms))
                                                    .child(api::format_ms(dur_ms)),
                                            ),
                                    )
                                    // Controls Row
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_center()
                                            .gap(px(14.0))
                                            .child(
                                                div()
                                                    .id("lyr-shuf")
                                                    .size(px(32.0))
                                                    .rounded(px(9.0))
                                                    .hover(|s| s.bg(color_alpha(0xFFFFFF16)))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                        this.shuffle = !this.shuffle;
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        svg()
                                                            .path("icons/shuffle.svg")
                                                            .size(px(15.0))
                                                            .text_color(if self.shuffle {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color_alpha(0xFFFFFF88)
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("lyr-prev")
                                                    .size(px(m.ctrl_btn_sz))
                                                    .rounded(px(11.0))
                                                    .hover(|s| s.bg(color_alpha(0xFFFFFF16)))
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
                                                            .size(px(m.ctrl_icon_sz))
                                                            .text_color(color(TEXT_ON_BRAND)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("lyr-play")
                                                    .size(px(m.play_btn_sz))
                                                    .rounded(px(m.play_btn_sz * 0.33))
                                                    .bg(color(TEXT_ON_BRAND))
                                                    .hover(|s| s.opacity(0.92))
                                                    .shadow(vec![make_shadow(
                                                        0x000000, 0.30, 6.0, 18.0,
                                                    )])
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                        this.toggle_play_pause(cx);
                                                    }))
                                                    .child(
                                                        svg()
                                                            .path(if self.is_playing {
                                                                "icons/pause.svg"
                                                            } else {
                                                                "icons/play.svg"
                                                            })
                                                            .size(px(m.ctrl_icon_sz))
                                                            .text_color(crate::theme::raw_color(
                                                                0x111114,
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("lyr-next")
                                                    .size(px(m.ctrl_btn_sz))
                                                    .rounded(px(11.0))
                                                    .hover(|s| s.bg(color_alpha(0xFFFFFF16)))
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
                                                            .size(px(m.ctrl_icon_sz))
                                                            .text_color(color(TEXT_ON_BRAND)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("lyr-rep")
                                                    .size(px(32.0))
                                                    .rounded(px(9.0))
                                                    .hover(|s| s.bg(color_alpha(0xFFFFFF16)))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                        this.repeat = !this.repeat;
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        svg()
                                                            .path("icons/repeat.svg")
                                                            .size(px(15.0))
                                                            .text_color(if self.repeat {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color_alpha(0xFFFFFF88)
                                                            }),
                                                    ),
                                            ),
                                    )
                                    // Volume Row
                                    .child(
                                        div()
                                            .w_full()
                                            .px(px(12.0))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(
                                                div()
                                                    .id("lyr-mute")
                                                    .size(px(28.0))
                                                    .rounded(px(7.0))
                                                    .hover(|s| s.bg(color_alpha(0xFFFFFF16)))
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
                                                            .size(px(15.0))
                                                            .text_color(color_alpha(0xFFFFFFAA)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .on_children_prepainted({
                                                        let entity = cx.entity().clone();
                                                        move |bounds_list, _win, cx| {
                                                            if let Some(b) =
                                                                bounds_list.first().copied()
                                                            {
                                                                entity.update(cx, |this, _| {
                                                                    this.volume_bounds = Some(b);
                                                                });
                                                            }
                                                        }
                                                    })
                                                    .child(
                                                        div()
                                                            .id("lyr-vol-track")
                                                            .h(px(16.0))
                                                            .w_full()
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
                                                                    .h(px(4.0))
                                                                    .w_full()
                                                                    .rounded_full()
                                                                    .bg(color_alpha(0xFFFFFF26))
                                                                    .child(
                                                                        div()
                                                                            .h_full()
                                                                            .w(gpui::relative(
                                                                                vol_ratio,
                                                                            ))
                                                                            .rounded_full()
                                                                            .bg(color(
                                                                                TEXT_ON_BRAND,
                                                                            )),
                                                                    ),
                                                            ),
                                                    ),
                                            ),
                                    ),
                            )
                            // Right: Spring-Scrolling Smooth 120fps Progressive Lyrics (Mouse-Wheel Scrollable!)
                            .child(
                                div()
                                    .id("lyrics-stage-column")
                                    .relative()
                                    .flex_1()
                                    .h_full()
                                    .overflow_hidden()
                                    .on_scroll(cx.listener(
                                        |this, ev: &gpui::ScrollEvent, _win, cx| {
                                            let dy: f32 = match ev.delta {
                                                gpui::ScrollDelta::Pixels(p) => p.y.into(),
                                                gpui::ScrollDelta::Lines(l) => l.y * 52.0,
                                            };
                                            this.lyrics_manual_offset =
                                                (this.lyrics_manual_offset + dy).clamp(-3600.0, 3600.0);
                                            this.lyrics_last_scroll = Some(Instant::now());
                                            cx.notify();
                                        },
                                    ))
                                    .child(if self.lyrics_loading {
                                        div()
                                            .size_full()
                                            .flex()
                                            .items_center()
                                            .text_size(px(17.0))
                                            .text_color(color_alpha(0xFFFFFF88))
                                            .child("Loading synced lyrics...")
                                            .into_any_element()
                                    } else if let Some(lyrics) = &self.current_lyrics {
                                        let effective_ms_f =
                                            (display_pos_f64 + lyrics.offset_ms as f64).max(0.0);
                                        let effective_ms = effective_ms_f as u64;
                                        if !lyrics.synced_lines.is_empty() {
                                            let active_idx = lyrics
                                                .synced_lines
                                                .iter()
                                                .rposition(|l| effective_ms >= l.start_ms)
                                                .unwrap_or(0);

                                            let line_heights =
                                                Self::estimate_line_heights(lyrics, m);
                                            let scroll_y = self.lyrics_scroll_y;
                                            let scroll_vel = self.lyrics_scroll_vel;
                                            let wave_pos = self.lyrics_wave_pos;
                                            let anim_t = self.anim_time_s;

                                            div()
                                                .absolute()
                                                .left_0()
                                                .right_0()
                                                .top(px(scroll_y))
                                                .flex()
                                                .flex_col()
                                                .children(lyrics.synced_lines.iter().enumerate().map(
                                                    |(line_idx, line)| {
                                                        let slot_h = line_heights[line_idx];
                                                        let dist = (line_idx as isize
                                                            - active_idx as isize)
                                                            .abs();
                                                        if dist > 8 {
                                                            return div()
                                                                .h(px(slot_h))
                                                                .flex_shrink_0()
                                                                .into_any_element();
                                                        }

                                                        let is_active = line_idx == active_idx;
                                                        let jump_ms = line.start_ms;
                                                        let focus = self
                                                            .lyrics_line_focus
                                                            .get(&line_idx)
                                                            .copied()
                                                            .unwrap_or(if is_active {
                                                                1.0
                                                            } else {
                                                                0.0
                                                            });

                                                        // Smooth distance falloff + focus bloom (matches active unsung base for zero flicker!)
                                                        let base_alpha = match dist {
                                                            0 => 0.36,
                                                            1 => 0.36,
                                                            2 => 0.24,
                                                            3 => 0.14,
                                                            _ => 0.07,
                                                        };
                                                        let line_alpha =
                                                            (base_alpha + (1.0 - base_alpha) * focus)
                                                                .clamp(0.06, 1.0);
                                                        // Paint-only staggered Apple Music cascade wave (relative top never shifts siblings!)
                                                        // Negative scroll_vel (rising stack) makes lower lines (rel_idx > 0) lag downward gently
                                                        let rel_idx = ((line_idx as f32)
                                                            - (active_idx as f32))
                                                            .clamp(-3.0, 5.0);
                                                        let cascade_y = (-scroll_vel * 0.015 * rel_idx)
                                                            .clamp(-16.0, 22.0);
                                                        // Constant viewport-scaled font size & identical word-wrap layout across all lines = ZERO re-wrap jump!
                                                        let font_sz = m.font_sz;
                                                        let line_lh = m.line_lh;
                                                        let word_gap = m.word_gap;
                                                        let dot_sz = m.dot_sz;

                                                        // Silky 120fps Floating Sine-Wave Instrumental Dots!
                                                        if line.is_instrumental {
                                                            return div()
                                                                .id(ElementId::Name(
                                                                    format!("lyr-ln-{line_idx}")
                                                                        .into(),
                                                                ))
                                                                .relative()
                                                                .top(px(cascade_y))
                                                                .h(px(slot_h))
                                                                .flex_shrink_0()
                                                                .flex()
                                                                .flex_row()
                                                                .items_center()
                                                                .gap(px(dot_sz * 1.1))
                                                                .opacity(line_alpha)
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |this, _ev, _win, cx| {
                                                                        this.position_ms = jump_ms;
                                                                        this.display_pos_ms =
                                                                            jump_ms as f64;
                                                                        this.lyrics_wave_line = None;
                                                                        this.lyrics_manual_offset = 0.0;
                                                                        this.lyrics_last_scroll = None;
                                                                        this.audio.seek(jump_ms);
                                                                        this.last_tick =
                                                                            Instant::now();
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .children((0..3).map(|dot| {
                                                                    let phase = anim_t * 3.8
                                                                        - (dot as f32) * 0.95;
                                                                    let wave = (phase.sin() * 0.5
                                                                        + 0.5)
                                                                        .clamp(0.0, 1.0);
                                                                    let y_off = if focus > 0.05 {
                                                                        -6.0 * wave * focus
                                                                    } else {
                                                                        0.0
                                                                    };
                                                                    let alpha = ((0.32
                                                                        + 0.68 * wave * focus
                                                                        + 0.18 * (1.0 - focus))
                                                                        .clamp(0.15, 1.0)
                                                                        * 255.0)
                                                                        .round()
                                                                        as u32;
                                                                    div()
                                                                        .relative()
                                                                        .top(px(y_off))
                                                                        .size(px(dot_sz))
                                                                        .rounded_full()
                                                                        .bg(color_alpha(
                                                                            0xFFFFFF00 | alpha,
                                                                        ))
                                                                }))
                                                                .into_any_element();
                                                        }

                                                        // Shared word tokens so active and inactive lines wrap at the EXACT same pixel!
                                                        let words_vec: Vec<String> = if !line.words.is_empty() {
                                                            line.words
                                                                .iter()
                                                                .map(|w| w.text.clone())
                                                                .collect()
                                                        } else {
                                                            line.text
                                                                .split_whitespace()
                                                                .map(|s| s.to_string())
                                                                .collect()
                                                        };

                                                        // Liquid 120fps Smoothed Feathered Wave across the Active Line!
                                                        if is_active && !words_vec.is_empty() {
                                                            let mut char_cursor = 0usize;
                                                            let word_els: Vec<_> = words_vec
                                                                .iter()
                                                                .enumerate()
                                                                .map(|(wi, word_text)| {
                                                                    if wi > 0 {
                                                                        char_cursor += 1;
                                                                    }
                                                                    let chars: Vec<char> =
                                                                        word_text.chars().collect();
                                                                    let start_ci = char_cursor;
                                                                    char_cursor += chars.len();

                                                                    div().flex().flex_row().children(
                                                                        chars
                                                                            .into_iter()
                                                                            .enumerate()
                                                                            .map(|(i, ch)| {
                                                                                let gci = (start_ci
                                                                                    + i)
                                                                                    as f32;
                                                                                let dist_c =
                                                                                    wave_pos - gci;
                                                                                // Wide 6.8-char Hermite feather (pure silky gradient, zero jitter!)
                                                                                let raw = ((dist_c
                                                                                    + 3.4)
                                                                                    / 6.8)
                                                                                    .clamp(0.0, 1.0);
                                                                                let smooth = raw
                                                                                    * raw
                                                                                    * (3.0
                                                                                        - 2.0
                                                                                            * raw);
                                                                                let alpha = ((0.36
                                                                                    + 0.64
                                                                                        * smooth)
                                                                                    * 255.0)
                                                                                    .round()
                                                                                    as u32;
                                                                                div()
                                                                                    .text_size(px(
                                                                                        font_sz,
                                                                                    ))
                                                                                    .line_height(
                                                                                        px(line_lh),
                                                                                    )
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::BOLD,
                                                                                    )
                                                                                    .text_color(
                                                                                        color_alpha(
                                                                                            0xFFFFFF00
                                                                                                | alpha,
                                                                                        ),
                                                                                    )
                                                                                    .child(
                                                                                        ch.to_string(
                                                                                        ),
                                                                                    )
                                                                            }),
                                                                    )
                                                                })
                                                                .collect();

                                                            return div()
                                                                .id(ElementId::Name(
                                                                    format!("lyr-ln-{line_idx}")
                                                                        .into(),
                                                                ))
                                                                .relative()
                                                                .top(px(cascade_y))
                                                                .min_h(px(slot_h))
                                                                .py(px(10.0))
                                                                .flex_shrink_0()
                                                                .flex()
                                                                .flex_row()
                                                                .flex_wrap()
                                                                .items_center()
                                                                .gap_x(px(word_gap))
                                                                .gap_y(px(2.0))
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |this, _ev, _win, cx| {
                                                                        this.position_ms = jump_ms;
                                                                        this.display_pos_ms =
                                                                            jump_ms as f64;
                                                                        this.lyrics_wave_line = None;
                                                                        this.lyrics_manual_offset = 0.0;
                                                                        this.lyrics_last_scroll = None;
                                                                        this.audio.seek(jump_ms);
                                                                        this.last_tick =
                                                                            Instant::now();
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .children(word_els)
                                                                .into_any_element();
                                                        }

                                                        div()
                                                            .id(ElementId::Name(
                                                                format!("lyr-ln-{line_idx}").into(),
                                                            ))
                                                            .relative()
                                                            .top(px(cascade_y))
                                                            .min_h(px(slot_h))
                                                            .py(px(10.0))
                                                            .flex_shrink_0()
                                                            .flex()
                                                            .flex_row()
                                                            .flex_wrap()
                                                            .items_center()
                                                            .gap_x(px(word_gap))
                                                            .gap_y(px(2.0))
                                                            .opacity(line_alpha)
                                                            .hover(|s| s.opacity(0.84))
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.position_ms = jump_ms;
                                                                    this.display_pos_ms =
                                                                        jump_ms as f64;
                                                                    this.lyrics_wave_line = None;
                                                                    this.audio.seek(jump_ms);
                                                                    this.last_tick = Instant::now();
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .children(words_vec.into_iter().map(
                                                                |w| {
                                                                    div()
                                                                        .text_size(px(font_sz))
                                                                        .line_height(px(line_lh))
                                                                        .font_weight(
                                                                            gpui::FontWeight::BOLD,
                                                                        )
                                                                        .text_color(
                                                                            crate::theme::raw_color(
                                                                                0xFFFFFF,
                                                                            ),
                                                                        )
                                                                        .child(w)
                                                                },
                                                            ))
                                                            .into_any_element()
                                                    },
                                                ))
                                                .into_any_element()
                                        } else if let Some(plain) = &lyrics.plain_text {
                                            let plain_lines: Vec<String> = plain
                                                .lines()
                                                .map(|s| s.trim().to_string())
                                                .filter(|s| !s.is_empty())
                                                .collect();
                                            div()
                                                .id("lyrics-plain-scroll")
                                                .size_full()
                                                .overflow_y_scroll()
                                                .py(px(36.0))
                                                .flex()
                                                .flex_col()
                                                .gap(px(16.0))
                                                .children(plain_lines.into_iter().map(|ln| {
                                                    div()
                                                        .text_size(px(
                                                            (m.font_sz * 0.84).clamp(22.0, 34.0),
                                                        ))
                                                        .line_height(px(
                                                            (m.line_lh * 0.86).clamp(32.0, 46.0),
                                                        ))
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(color_alpha(0xFFFFFFDD))
                                                        .child(ln)
                                                }))
                                                .into_any_element()
                                        } else {
                                            div()
                                                .size_full()
                                                .flex()
                                                .items_center()
                                                .text_size(px(17.0))
                                                .text_color(color_alpha(0xFFFFFF88))
                                                .child("No lyrics available for this track.")
                                                .into_any_element()
                                        }
                                    } else {
                                        div()
                                            .size_full()
                                            .flex()
                                            .items_center()
                                            .text_size(px(17.0))
                                            .text_color(color_alpha(0xFFFFFF88))
                                            .child(self.lyrics_error.clone().unwrap_or_else(|| {
                                                "Lyrics unavailable for this track.".into()
                                            }))
                                            .into_any_element()
                                    }),
                                    ),
                            ),
                    ),
            )
            // Smooth entrance fade/lift when opening Lyrics
            .with_animation(
                ElementId::Name(format!("lyrics-enter-{anim_rev}").into()),
                Animation::new(Duration::from_millis(240)),
                |el, delta| {
                    let ease = 1.0 - (1.0 - delta).powi(3);
                    el.opacity(ease)
                },
            )
            .into_any_element()
    }
}
