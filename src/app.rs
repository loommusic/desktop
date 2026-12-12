use gpui::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px, svg,
};

use crate::api::{self, UserProfile};
use crate::components::titlebar::WindowChrome;
use crate::theme::{
    BG_ALABASTER, BG_SUBTLE, BG_WHITE, BORDER_DEFAULT, BORDER_SUBTLE, BRAND_PRIMARY, BRAND_TINT,
    SUCCESS, SUCCESS_BG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, color,
};
use crate::views::auth::{AuthView, AuthViewEvent};

pub struct LoomApp {
    window_chrome: Entity<WindowChrome>,
    auth_view: Entity<AuthView>,
    session_token: Option<String>,
    current_user: Option<UserProfile>,
}

impl LoomApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let window_chrome = cx.new(WindowChrome::new);
        let auth_view = cx.new(AuthView::new);

        cx.subscribe(&auth_view, |this, _view, event, cx| match event {
            AuthViewEvent::Authenticated { token, user } => {
                this.session_token = Some(token.clone());
                this.current_user = Some(user.clone());
                cx.notify();
            }
        })
        .detach();

        // Restore existing local session if still valid
        if let Some(stored) = api::load_session() {
            let token = stored.token.clone();
            let task = cx
                .background_executor()
                .spawn(async move { api::fetch_me(&token).map(|user| (token, user)) });

            cx.spawn(async move |this, cx| {
                if let Ok((token, user)) = task.await {
                    let _ = this.update(cx, |app, cx| {
                        app.session_token = Some(token);
                        app.current_user = Some(user);
                        cx.notify();
                    });
                }
            })
            .detach();
        }

        Self {
            window_chrome,
            auth_view,
            session_token: None,
            current_user: None,
        }
    }

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        if let Some(token) = self.session_token.take() {
            cx.background_executor()
                .spawn(async move {
                    api::logout_remote(&token);
                })
                .detach();
        } else {
            api::clear_session();
        }
        self.current_user = None;
        cx.notify();
    }

    fn render_signed_in(&self, user: &UserProfile, cx: &mut Context<Self>) -> impl IntoElement {
        let handle = SharedString::from(format!("@{}", user.username));
        let display = SharedString::from(
            user.display_name
                .clone()
                .unwrap_or_else(|| user.username.clone()),
        );
        let email = user
            .email
            .clone()
            .unwrap_or_else(|| "No email on file".to_string());

        div()
            .flex_1()
            .size_full()
            .bg(color(BG_ALABASTER))
            .flex()
            .items_center()
            .justify_center()
            .p(px(32.0))
            .child(
                div()
                    .w(px(460.0))
                    .p(px(32.0))
                    .rounded(px(18.0))
                    .bg(color(BG_WHITE))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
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
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .size(px(44.0))
                                            .rounded(px(12.0))
                                            .bg(color(BRAND_TINT))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                svg()
                                                    .path("icons/loom.svg")
                                                    .size(px(26.0))
                                                    .text_color(color(BRAND_PRIMARY)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(px(17.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child(display),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .text_color(color(TEXT_SECONDARY))
                                                    .child(handle),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .rounded_full()
                                    .bg(color(SUCCESS_BG))
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color(SUCCESS))
                                    .child("Connected"),
                            ),
                    )
                    .child(div().h(px(1.0)).w_full().bg(color(BORDER_SUBTLE)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(color(TEXT_MUTED))
                                    .child("Account"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .text_color(color(TEXT_PRIMARY))
                                    .child(email),
                            ),
                    )
                    .child(
                        div()
                            .id("sign-out-btn")
                            .h(px(40.0))
                            .px(px(16.0))
                            .rounded(px(10.0))
                            .bg(color(BG_SUBTLE))
                            .border_1()
                            .border_color(color(BORDER_DEFAULT))
                            .hover(|s| s.bg(color(BG_ALABASTER)))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color(TEXT_PRIMARY))
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.sign_out(cx);
                            }))
                            .child("Sign out"),
                    ),
            )
    }
}

impl Render for LoomApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if cx.reduce_motion() {
            cx.set_reduce_motion(false);
        }
        div()
            .relative()
            .size_full()
            .bg(color(BG_WHITE))
            .text_color(color(TEXT_PRIMARY))
            .child(
                div()
                    .size_full()
                    .flex()
                    .child(if let Some(user) = &self.current_user {
                        self.render_signed_in(user, cx).into_any_element()
                    } else {
                        self.auth_view.clone().into_any_element()
                    }),
            )
            .child(self.window_chrome.clone())
    }
}
