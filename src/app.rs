use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div,
    prelude::FluentBuilder,
};

use crate::api::{self, UserProfile};
use crate::components::titlebar::WindowChrome;
use crate::theme::{BG_WHITE, TEXT_PRIMARY, color};
use crate::views::auth::{AuthView, AuthViewEvent};
use crate::views::home::{HomeView, HomeViewEvent};

pub struct LoomApp {
    window_chrome: Entity<WindowChrome>,
    auth_view: Entity<AuthView>,
    home_view: Option<Entity<HomeView>>,
    session_token: Option<String>,
}

impl LoomApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let window_chrome = cx.new(WindowChrome::new);
        let auth_view = cx.new(AuthView::new);

        cx.subscribe(&auth_view, |this, _view, event, cx| match event {
            AuthViewEvent::Authenticated { token, user } => {
                this.enter_authenticated(token.clone(), user.clone(), cx);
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
                        app.enter_authenticated(token, user, cx);
                    });
                }
            })
            .detach();
        }

        Self {
            window_chrome,
            auth_view,
            home_view: None,
            session_token: None,
        }
    }

    fn enter_authenticated(&mut self, token: String, user: UserProfile, cx: &mut Context<Self>) {
        self.session_token = Some(token.clone());
        if let Some(existing) = &self.home_view {
            existing.update(cx, |home, cx| home.set_session(token, user, cx));
        } else {
            let home = cx.new(|cx| HomeView::new(token, user, cx));
            cx.subscribe(&home, |this, _view, event, cx| match event {
                HomeViewEvent::SignOut => this.sign_out(cx),
            })
            .detach();
            self.home_view = Some(home);
        }
        cx.notify();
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
        self.home_view = None;
        cx.notify();
    }
}

impl Render for LoomApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if cx.reduce_motion() {
            cx.set_reduce_motion(false);
        }
        let show_auth = self.home_view.is_none();
        div()
            .relative()
            .size_full()
            .bg(color(BG_WHITE))
            .text_color(color(TEXT_PRIMARY))
            .child(
                div()
                    .size_full()
                    .flex()
                    .child(if let Some(home) = &self.home_view {
                        home.clone().into_any_element()
                    } else {
                        self.auth_view.clone().into_any_element()
                    }),
            )
            .when(show_auth, |d| d.child(self.window_chrome.clone()))
    }
}
