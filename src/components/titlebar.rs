use gpui::{
    AnimationExt, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    SpringAnimation, SpringConfig, StatefulInteractiveElement, Styled, Transformation, Window,
    WindowControlArea, div, prelude::FluentBuilder, px, size, svg,
};

use crate::theme::{
    BG_HOVER, BG_WHITE, DANGER, TEXT_ON_BRAND, TEXT_PRIMARY, TEXT_SECONDARY, color_alpha, lerp_rgb,
    make_shadow,
};

#[derive(Debug, Clone, Copy, Default)]
struct ControlState {
    hovered: bool,
    pressed: bool,
}

impl ControlState {
    fn set_hover(&mut self, hovered: bool) -> bool {
        if self.hovered != hovered {
            self.hovered = hovered;
            if !hovered {
                self.pressed = false;
            }
            true
        } else {
            false
        }
    }

    fn set_pressed(&mut self, pressed: bool) -> bool {
        if self.pressed != pressed {
            self.pressed = pressed;
            true
        } else {
            false
        }
    }

    fn target(&self) -> f32 {
        if self.pressed {
            -0.6
        } else if self.hovered {
            1.0
        } else {
            0.0
        }
    }
}

pub struct WindowChrome {
    inline: bool,
    min_btn: ControlState,
    max_btn: ControlState,
    close_btn: ControlState,
}

impl WindowChrome {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            inline: false,
            min_btn: ControlState::default(),
            max_btn: ControlState::default(),
            close_btn: ControlState::default(),
        }
    }

    pub fn new_inline(_cx: &mut Context<Self>) -> Self {
        Self {
            inline: true,
            min_btn: ControlState::default(),
            max_btn: ControlState::default(),
            close_btn: ControlState::default(),
        }
    }
}

impl Render for WindowChrome {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let min_target = self.min_btn.target();
        let max_target = self.max_btn.target();
        let close_target = self.close_btn.target();

        let controls = div()
            .h_full()
            .when(!self.inline, |d| d.pr(px(6.0)).pt(px(4.0)))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(3.0))
            .child(
                        div()
                            .id("win-btn-min")
                            .w(px(38.0))
                            .h(px(32.0))
                            .rounded(px(9.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Min)
                            .on_hover(cx.listener(|this, hovered, _win, cx| {
                                if this.min_btn.set_hover(*hovered) {
                                    cx.notify();
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    if this.min_btn.set_pressed(true) {
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    if this.min_btn.set_pressed(false) {
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_click(cx.listener(|this, _ev, window, _cx| {
                                this.min_btn.set_pressed(false);
                                window.minimize_window();
                            }))
                            .child(
                                svg()
                                    .path("icons/win-min.svg")
                                    .size(px(14.0))
                                    .with_spring(
                                        "win-min-icon-spring",
                                        SpringAnimation::new(SpringConfig::new(500.0, 28.0, 1.0))
                                            .to(min_target),
                                        |el, v| {
                                            let h = v.clamp(0.0, 1.2);
                                            let p = (-v).clamp(0.0, 1.0);
                                            let scale = 1.0 + 0.10 * h - 0.14 * p;
                                            el.text_color(lerp_rgb(TEXT_SECONDARY, TEXT_PRIMARY, h))
                                                .with_transformation(Transformation::scale(size(
                                                    scale, scale,
                                                )))
                                        },
                                    ),
                            )
                            .with_spring(
                                "win-min-bg-spring",
                                SpringAnimation::new(SpringConfig::new(480.0, 30.0, 1.0))
                                    .to(min_target),
                                |el, v| {
                                    let h = v.clamp(0.0, 1.0);
                                    let p = (-v).clamp(0.0, 1.0);
                                    let alpha = (0.0 + 0.85 * h + 0.95 * p).clamp(0.0, 1.0);
                                    let col = if p > 0.01 { 0xE2DAD1 } else { BG_HOVER };
                                    let a_byte = (alpha * 255.0).round() as u32;
                                    el.bg(color_alpha((col << 8) | a_byte))
                                },
                            ),
                    )
                    .child(
                        div()
                            .id("win-btn-max")
                            .w(px(38.0))
                            .h(px(32.0))
                            .rounded(px(9.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Max)
                            .on_hover(cx.listener(|this, hovered, _win, cx| {
                                if this.max_btn.set_hover(*hovered) {
                                    cx.notify();
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    if this.max_btn.set_pressed(true) {
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    if this.max_btn.set_pressed(false) {
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_click(cx.listener(|this, _ev, window, _cx| {
                                this.max_btn.set_pressed(false);
                                window.zoom_window();
                            }))
                            .child(
                                svg()
                                    .path("icons/win-max.svg")
                                    .size(px(13.0))
                                    .with_spring(
                                        "win-max-icon-spring",
                                        SpringAnimation::new(SpringConfig::new(500.0, 28.0, 1.0))
                                            .to(max_target),
                                        |el, v| {
                                            let h = v.clamp(0.0, 1.2);
                                            let p = (-v).clamp(0.0, 1.0);
                                            let scale = 1.0 + 0.10 * h - 0.14 * p;
                                            el.text_color(lerp_rgb(TEXT_SECONDARY, TEXT_PRIMARY, h))
                                                .with_transformation(Transformation::scale(size(
                                                    scale, scale,
                                                )))
                                        },
                                    ),
                            )
                            .with_spring(
                                "win-max-bg-spring",
                                SpringAnimation::new(SpringConfig::new(480.0, 30.0, 1.0))
                                    .to(max_target),
                                |el, v| {
                                    let h = v.clamp(0.0, 1.0);
                                    let p = (-v).clamp(0.0, 1.0);
                                    let alpha = (0.0 + 0.85 * h + 0.95 * p).clamp(0.0, 1.0);
                                    let col = if p > 0.01 { 0xE2DAD1 } else { BG_HOVER };
                                    let a_byte = (alpha * 255.0).round() as u32;
                                    el.bg(color_alpha((col << 8) | a_byte))
                                },
                            ),
                    )
                    .child(
                        div()
                            .id("win-btn-close")
                            .w(px(38.0))
                            .h(px(32.0))
                            .rounded(px(9.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Close)
                            .on_hover(cx.listener(|this, hovered, _win, cx| {
                                if this.close_btn.set_hover(*hovered) {
                                    cx.notify();
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    if this.close_btn.set_pressed(true) {
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _ev, _win, cx| {
                                    if this.close_btn.set_pressed(false) {
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_click(cx.listener(|this, _ev, window, _cx| {
                                this.close_btn.set_pressed(false);
                                window.remove_window();
                            }))
                            .child(
                                svg()
                                    .path("icons/win-close.svg")
                                    .size(px(13.0))
                                    .with_spring(
                                        "win-close-icon-spring",
                                        SpringAnimation::new(SpringConfig::new(480.0, 25.0, 1.0))
                                            .to(close_target),
                                        |el, v| {
                                            let h = v.clamp(0.0, 1.2);
                                            let p = (-v).clamp(0.0, 1.0);
                                            let active = (h + p).clamp(0.0, 1.0);
                                            let scale = 1.0 + 0.10 * h - 0.14 * p;
                                            el.text_color(lerp_rgb(
                                                TEXT_PRIMARY,
                                                TEXT_ON_BRAND,
                                                active,
                                            ))
                                            .with_transformation(Transformation::scale(size(
                                                scale, scale,
                                            )))
                                        },
                                    ),
                            )
                            .with_spring(
                                "win-close-bg-spring",
                                SpringAnimation::new(SpringConfig::new(480.0, 28.0, 1.0))
                                    .to(close_target),
                                |el, v| {
                                    let h = v.clamp(0.0, 1.0);
                                    let p = (-v).clamp(0.0, 1.0);
                                    let active = (h + p).clamp(0.0, 1.0);
                                    let bg = if p > 0.01 {
                                        lerp_rgb(DANGER, 0xB91C1C, p)
                                    } else {
                                        lerp_rgb(BG_WHITE, DANGER, h)
                                    };
                                    let a_byte = (active * 255.0).round() as u32;
                                    let rgb_hex = (((bg.r * 255.0) as u32) << 16)
                                        | (((bg.g * 255.0) as u32) << 8)
                                        | ((bg.b * 255.0) as u32);
                                    el.bg(color_alpha((rgb_hex << 8) | a_byte))
                                        .shadow(vec![make_shadow(DANGER, 0.28 * h, 3.0 * h, 10.0 * h)])
                                },
                            ),
                    );

        if self.inline {
            controls
        } else {
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(40.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .window_control_area(WindowControlArea::Drag),
                )
                .child(controls)
        }
    }
}
