use gpui::{
    Animation, AnimationExt, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable,
    FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Render, SharedString, SpringAnimation,
    SpringConfig, StatefulInteractiveElement, Styled, Transformation, Window, div,
    prelude::FluentBuilder, px, radians, size, svg,
};
use std::time::Duration;

use crate::theme::{
    BG_ALABASTER, BG_WHITE, BORDER_DEFAULT, BORDER_STRONG, BRAND_PEACH, BRAND_PRIMARY, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, color, lerp_rgb, make_inset_shadow, make_shadow, color_alpha,
};

pub enum TextInputEvent {
    Submit,
    Tab,
}

pub struct TextInput {
    id: SharedString,
    label: SharedString,
    placeholder: SharedString,
    value: String,
    cursor: usize,
    selection_anchor: Option<usize>,
    is_dragging: bool,
    drag_origin_x: f32,
    is_password: bool,
    reveal_password: bool,
    reveal_revision: u64,
    hovered: bool,
    eye_hovered: bool,
    focus_handle: FocusHandle,
    bare: bool,
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInput {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        is_password: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            placeholder: placeholder.into(),
            value: String::new(),
            cursor: 0,
            selection_anchor: None,
            is_dragging: false,
            drag_origin_x: 0.0,
            is_password,
            reveal_password: false,
            reveal_revision: 0,
            hovered: false,
            eye_hovered: false,
            focus_handle: cx.focus_handle(),
            bare: false,
        }
    }

    /// No box of its own: the parent draws the field around it.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: String, cx: &mut Context<Self>) {
        self.cursor = value.chars().count();
        self.value = value;
        self.selection_anchor = None;
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.value.clear();
        self.cursor = 0;
        self.selection_anchor = None;
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
    }

    fn char_len(&self) -> usize {
        self.value.chars().count()
    }

    fn byte_index_of_char(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.value.len())
    }

    fn selection_range(&self) -> Option<(usize, usize)> {
        let anchor = self.selection_anchor?;
        if anchor == self.cursor {
            None
        } else if anchor < self.cursor {
            Some((anchor, self.cursor))
        } else {
            Some((self.cursor, anchor))
        }
    }

    fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection_range()?;
        let b_start = self.byte_index_of_char(start);
        let b_end = self.byte_index_of_char(end);
        Some(self.value[b_start..b_end].to_string())
    }

    fn delete_selection(&mut self) -> bool {
        if let Some((start, end)) = self.selection_range() {
            let b_start = self.byte_index_of_char(start);
            let b_end = self.byte_index_of_char(end);
            self.value.replace_range(b_start..b_end, "");
            self.cursor = start;
            self.selection_anchor = None;
            true
        } else {
            false
        }
    }

    fn insert_str(&mut self, s: &str) {
        self.delete_selection();
        let byte_pos = self.byte_index_of_char(self.cursor);
        self.value.insert_str(byte_pos, s);
        self.cursor += s.chars().count();
        self.selection_anchor = None;
    }

    fn select_all(&mut self) {
        let len = self.char_len();
        self.selection_anchor = Some(0);
        self.cursor = len;
    }

    fn handle_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        let len = self.char_len();
        if ev.click_count >= 2 {
            self.select_all();
            self.is_dragging = false;
        } else {
            // Place cursor at end on single click and allow horizontal drag selection
            let x: f32 = ev.position.x.into();
            self.drag_origin_x = x;
            self.cursor = len;
            self.selection_anchor = Some(len);
            self.is_dragging = true;
        }
        cx.notify();
    }

    fn handle_mouse_move(&mut self, ev: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_dragging {
            return;
        }
        let len = self.char_len();
        if len == 0 {
            return;
        }
        let current_x: f32 = ev.position.x.into();
        let delta_px = current_x - self.drag_origin_x;
        let char_w = if self.is_password && !self.reveal_password {
            7.2
        } else {
            8.0
        };
        let anchor = self.selection_anchor.unwrap_or(len) as isize;
        let offset_chars = (delta_px / char_w).round() as isize;
        let next_cursor = (anchor + offset_chars).clamp(0, len as isize) as usize;
        if next_cursor != self.cursor {
            self.cursor = next_cursor;
            cx.notify();
        }
    }

    fn handle_mouse_up(&mut self, _ev: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.is_dragging {
            self.is_dragging = false;
            if self.selection_anchor == Some(self.cursor) {
                self.selection_anchor = None;
            }
            cx.notify();
        }
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let primary = mods.control || mods.platform;

        if key == "enter" {
            cx.emit(TextInputEvent::Submit);
            return;
        }
        if key == "tab" {
            cx.emit(TextInputEvent::Tab);
            return;
        }

        // Ctrl+A — Select All
        if primary && key.eq_ignore_ascii_case("a") {
            self.select_all();
            cx.notify();
            return;
        }

        // Ctrl+C — Copy
        if primary && key.eq_ignore_ascii_case("c") {
            let text = self.selected_text().unwrap_or_else(|| self.value.clone());
            if !text.is_empty() && !self.is_password {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            return;
        }

        // Ctrl+X — Cut
        if primary && key.eq_ignore_ascii_case("x") {
            if let Some(text) = self.selected_text() {
                if !self.is_password {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                self.delete_selection();
                cx.notify();
            }
            return;
        }

        // Ctrl+V — Paste
        if primary && key.eq_ignore_ascii_case("v") {
            if let Some(item) = cx.read_from_clipboard() {
                if let Some(text) = item.text() {
                    let clean: String = text.chars().filter(|c| *c != '\r' && *c != '\n').collect();
                    self.insert_str(&clean);
                    cx.notify();
                }
            }
            return;
        }

        // Arrow navigation + Shift selection
        if key == "left" {
            if mods.shift {
                if self.selection_anchor.is_none() {
                    self.selection_anchor = Some(self.cursor);
                }
                self.cursor = self.cursor.saturating_sub(1);
            } else if let Some((start, _)) = self.selection_range() {
                self.cursor = start;
                self.selection_anchor = None;
            } else {
                self.cursor = self.cursor.saturating_sub(1);
            }
            cx.notify();
            return;
        }
        if key == "right" {
            let len = self.char_len();
            if mods.shift {
                if self.selection_anchor.is_none() {
                    self.selection_anchor = Some(self.cursor);
                }
                self.cursor = (self.cursor + 1).min(len);
            } else if let Some((_, end)) = self.selection_range() {
                self.cursor = end;
                self.selection_anchor = None;
            } else {
                self.cursor = (self.cursor + 1).min(len);
            }
            cx.notify();
            return;
        }
        if key == "home" {
            if mods.shift {
                if self.selection_anchor.is_none() {
                    self.selection_anchor = Some(self.cursor);
                }
            } else {
                self.selection_anchor = None;
            }
            self.cursor = 0;
            cx.notify();
            return;
        }
        if key == "end" {
            let len = self.char_len();
            if mods.shift {
                if self.selection_anchor.is_none() {
                    self.selection_anchor = Some(self.cursor);
                }
            } else {
                self.selection_anchor = None;
            }
            self.cursor = len;
            cx.notify();
            return;
        }

        if key == "backspace" {
            if !self.delete_selection() {
                if primary {
                    let b = self.byte_index_of_char(self.cursor);
                    self.value.replace_range(0..b, "");
                    self.cursor = 0;
                } else if self.cursor > 0 {
                    let b_start = self.byte_index_of_char(self.cursor - 1);
                    let b_end = self.byte_index_of_char(self.cursor);
                    self.value.replace_range(b_start..b_end, "");
                    self.cursor -= 1;
                }
            }
            cx.notify();
            return;
        }

        if key == "delete" {
            if !self.delete_selection() && self.cursor < self.char_len() {
                let b_start = self.byte_index_of_char(self.cursor);
                let b_end = self.byte_index_of_char(self.cursor + 1);
                self.value.replace_range(b_start..b_end, "");
            }
            cx.notify();
            return;
        }

        if primary || mods.alt {
            return;
        }

        if let Some(ch) = &event.keystroke.key_char {
            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                self.insert_str(ch);
                cx.notify();
            }
        } else if key == "space" {
            self.insert_str(" ");
            cx.notify();
        }
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_focused = self.focus_handle.is_focused(window);
        let bare = self.bare;
        let masked = self.is_password && !self.reveal_password;
        let display_chars: Vec<char> = if masked {
            vec!['•'; self.char_len()]
        } else {
            self.value.chars().collect()
        };
        let len = display_chars.len();
        let cursor = self.cursor.min(len);
        let sel_range = self.selection_range().map(|(a, b)| (a.min(len), b.min(len)));

        // Spring target: 0.0 idle, 0.45 hovered, 1.0 focused
        let field_target = if is_focused {
            1.0_f32
        } else if self.hovered {
            0.45_f32
        } else {
            0.0_f32
        };

        let spring_id = SharedString::from(format!("{}-spring", self.id));
        let reveal_rev = self.reveal_revision;
        let reveal_anim_id = SharedString::from(format!("{}-reveal-{reveal_rev}", self.id));
        let eye_spring_id = SharedString::from(format!("{}-eye-spring", self.id));
        let eye_target = if self.reveal_password {
            1.0_f32
        } else if self.eye_hovered {
            0.45_f32
        } else {
            0.0_f32
        };

        let has_label = !self.label.is_empty();
        div()
            .flex()
            .flex_col()
            .when(has_label, |d| d.gap(px(6.0)))
            .w_full()
            .when(has_label, |d| {
                d.child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if is_focused {
                            color(TEXT_PRIMARY)
                        } else {
                            color(TEXT_SECONDARY)
                        })
                        .child(self.label.clone()),
                )
            })
            .child(
                div()
                    .id(self.id.clone())
                    .track_focus(&self.focus_handle)
                    .on_hover(cx.listener(|this, hovered, _win, cx| {
                        if this.hovered != *hovered {
                            this.hovered = *hovered;
                            cx.notify();
                        }
                    }))
                    .on_key_down(cx.listener(Self::handle_key_down))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::handle_mouse_down))
                    .on_mouse_move(cx.listener(Self::handle_mouse_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::handle_mouse_up))
                    .h(px(if bare { 36.0 } else { 44.0 }))
                    .w_full()
                    .px(px(if bare { 0.0 } else { 14.0 }))
                    .rounded(px(10.0))
                    .border_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_text()
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_row()
                            .items_center()
                            .overflow_hidden()
                            .text_size(px(14.0))
                            .child(if display_chars.is_empty() {
                                let caret_id = SharedString::from(format!("{}-caret-empty", self.id));
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .when(is_focused, |el| {
                                        el.child(
                                            div()
                                                .relative()
                                                .w(px(0.0))
                                                .h(px(17.0))
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left(px(0.0))
                                                        .top_0()
                                                        .w(px(1.5))
                                                        .h(px(17.0))
                                                        .rounded_full()
                                                        .bg(color(BRAND_PRIMARY))
                                                        .with_animation(
                                                            caret_id,
                                                            Animation::new(Duration::from_millis(
                                                                1060,
                                                            ))
                                                            .repeat(),
                                                            |el, delta| {
                                                                let vis = if delta < 0.52 {
                                                                    1.0
                                                                } else if delta < 0.62 {
                                                                    1.0 - (delta - 0.52) / 0.10
                                                                } else if delta < 0.90 {
                                                                    0.0
                                                                } else {
                                                                    (delta - 0.90) / 0.10
                                                                };
                                                                el.opacity(vis)
                                                            },
                                                        ),
                                                ),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_color(color(TEXT_MUTED))
                                            .child(self.placeholder.clone()),
                                    )
                            } else if let Some((s_start, s_end)) = sel_range {
                                let before: String = display_chars[..s_start].iter().collect();
                                let selected: String = display_chars[s_start..s_end].iter().collect();
                                let after: String = display_chars[s_end..].iter().collect();
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .text_color(color(TEXT_PRIMARY))
                                    .when(!before.is_empty(), |el| el.child(before))
                                    .child(
                                        // Zero horizontal padding so selecting never shifts any letter
                                        div()
                                            .rounded(px(2.0))
                                            .bg(color(BRAND_PEACH))
                                            .text_color(color(TEXT_PRIMARY))
                                            .child(selected),
                                    )
                                    .when(!after.is_empty(), |el| el.child(after))
                            } else {
                                let caret_id = SharedString::from(format!("{}-caret", self.id));
                                let before: String = display_chars[..cursor].iter().collect();
                                let after: String = display_chars[cursor..].iter().collect();
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .text_color(color(TEXT_PRIMARY))
                                    .when(!before.is_empty(), |el| el.child(before))
                                    .when(is_focused, |el| {
                                        // Zero-width overlay anchor so caret never pushes letters
                                        el.child(
                                            div()
                                                .relative()
                                                .w(px(0.0))
                                                .h(px(17.0))
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left(px(-0.75))
                                                        .top_0()
                                                        .w(px(1.5))
                                                        .h(px(17.0))
                                                        .rounded_full()
                                                        .bg(color(BRAND_PRIMARY))
                                                        .with_animation(
                                                            caret_id,
                                                            Animation::new(Duration::from_millis(
                                                                1060,
                                                            ))
                                                            .repeat(),
                                                            |el, delta| {
                                                                let vis = if delta < 0.52 {
                                                                    1.0
                                                                } else if delta < 0.62 {
                                                                    1.0 - (delta - 0.52) / 0.10
                                                                } else if delta < 0.90 {
                                                                    0.0
                                                                } else {
                                                                    (delta - 0.90) / 0.10
                                                                };
                                                                el.opacity(vis)
                                                            },
                                                        ),
                                                ),
                                        )
                                    })
                                    .when(!after.is_empty(), |el| el.child(after))
                            })
                            .with_animation(
                                reveal_anim_id,
                                Animation::new(Duration::from_millis(190)),
                                move |el, delta| {
                                    if reveal_rev == 0 {
                                        el
                                    } else {
                                        let t = 1.0 - (1.0 - delta).powi(3);
                                        el.opacity(0.25 + 0.75 * t).mt(px((1.0 - t) * 4.0))
                                    }
                                },
                            ),
                    )
                    .when(self.is_password, |el| {
                        let toggle_id = SharedString::from(format!("{}-toggle", self.id));
                        let icon_path = if self.reveal_password {
                            "icons/eye-off.svg"
                        } else {
                            "icons/eye.svg"
                        };
                        el.child(
                            div()
                                .id(toggle_id)
                                .ml(px(6.0))
                                .size(px(28.0))
                                .rounded(px(8.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .on_hover(cx.listener(|this, hovered, _win, cx| {
                                    if this.eye_hovered != *hovered {
                                        this.eye_hovered = *hovered;
                                        cx.notify();
                                    }
                                }))
                                .on_mouse_down(MouseButton::Left, |_ev, _window, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.reveal_password = !this.reveal_password;
                                    this.reveal_revision = this.reveal_revision.wrapping_add(1);
                                    cx.notify();
                                }))
                                .child(
                                    svg()
                                        .path(icon_path)
                                        .size(px(16.0))
                                        .with_spring(
                                            eye_spring_id,
                                            SpringAnimation::new(SpringConfig::new(
                                                480.0, 26.0, 1.0,
                                            ))
                                            .to(eye_target),
                                            |el, v| {
                                                let t = v.clamp(0.0, 1.0);
                                                let scale = 1.0 + t * 0.14;
                                                let tilt = (t * std::f32::consts::PI).sin() * 0.18;
                                                el.text_color(lerp_rgb(
                                                    TEXT_MUTED,
                                                    BRAND_PRIMARY,
                                                    t,
                                                ))
                                                .with_transformation(
                                                    Transformation::rotate(radians(tilt))
                                                        .with_scaling(size(scale, scale)),
                                                )
                                            },
                                        ),
                                ),
                        )
                    })
                    .with_spring(
                        spring_id,
                        SpringAnimation::new(SpringConfig::new(420.0, 30.0, 1.0)).to(field_target),
                        move |el, v| {
                            if bare {
                                return el.border_color(color_alpha(0x00000000));
                            }
                            let t = v.clamp(0.0, 1.0);
                            let bg = lerp_rgb(BG_ALABASTER, BG_WHITE, t);
                            let bd = if t <= 0.45 {
                                lerp_rgb(BORDER_DEFAULT, BORDER_STRONG, t / 0.45)
                            } else {
                                lerp_rgb(BORDER_STRONG, BRAND_PRIMARY, (t - 0.45) / 0.55)
                            };
                            let glow_alpha = (t - 0.35).max(0.0) * 0.28;
                            let glow_blur = 4.0 + t * 10.0;
                            el.bg(bg).border_color(bd).shadow(vec![
                                make_inset_shadow(0x181512, 0.04 * (1.0 - t), 1.5, 3.0),
                                make_shadow(BRAND_PRIMARY, glow_alpha, 2.0 * t, glow_blur),
                            ])
                        },
                    ),
            )
    }
}
