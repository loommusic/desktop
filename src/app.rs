use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AppContext, Context, ElementId, Entity, IntoElement, ParentElement,
    Render, Styled, Window, div, prelude::FluentBuilder, px, svg,
};

use crate::api::{self, SessionCheck, UserProfile};
use crate::components::titlebar::WindowChrome;
use crate::theme::{BG_WHITE, BRAND_PRIMARY, FONT_DISPLAY, FONT_UI, TEXT_MUTED, TEXT_PRIMARY, color};
use crate::views::auth::{AuthView, AuthViewEvent};
use crate::views::home::{HomeView, HomeViewEvent};

pub struct LoomApp {
    window_chrome: Entity<WindowChrome>,
    auth_view: Entity<AuthView>,
    home_view: Option<Entity<HomeView>>,
    session_token: Option<String>,
    /// True while verifying a stored session token at launch (prevents flashing AuthView).
    restoring_session: bool,
    /// The server could not be reached yet.
    offline: bool,
    /// True while HomeView is loading its initial playlists/history/recommendations
    /// (prevents flashing an empty Home screen).
    home_hydrating: bool,
    reveal_rev: u64,
}

impl LoomApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let window_chrome = cx.new(|cx| {
            let mut wc = WindowChrome::new(cx);
            if crate::theme::is_dark_mode() {
                wc.set_dark(true, cx);
            }
            wc
        });
        let auth_view = cx.new(AuthView::new);

        cx.subscribe(&auth_view, |this, _view, event, cx| match event {
            AuthViewEvent::Authenticated { token, user } => {
                this.enter_authenticated(token.clone(), user.clone(), cx);
            }
        })
        .detach();

        let stored_session = api::load_session();
        let restoring_session = stored_session.is_some();

        cx.background_executor().spawn(async { api::trim_covers() }).detach();

        let mut this = Self {
            window_chrome,
            auth_view,
            home_view: None,
            session_token: None,
            restoring_session,
            offline: false,
            home_hydrating: false,
            reveal_rev: 0,
        };

        if let Some(stored) = stored_session {
            // Opens on what was there last time. The session is checked while it is already in use.
            if let Some(user) = crate::mixes::load_home().user {
                this.restoring_session = false;
                this.enter_authenticated(stored.token.clone(), user, cx);
                this.home_hydrating = false;
            }
            this.check_session(stored.token, cx);
        }
        this
    }

    fn check_session(&mut self, token: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut wait = 2;
            loop {
                let t = token.clone();
                let check = cx.background_executor().spawn(async move { api::check_session(&t) }).await;
                let retry = this.update(cx, |app, cx| {
                    // Signed out, or signed in again, in the meantime.
                    if !app.restoring_session && app.session_token.as_ref() != Some(&token) {
                        return false;
                    }
                    match check {
                        SessionCheck::Valid(user) => {
                            app.restoring_session = false;
                            match &app.home_view {
                                Some(home) => home.update(cx, |h, cx| h.session_confirmed(user, app.offline, cx)),
                                None => app.enter_authenticated(token.clone(), user, cx),
                            }
                            app.offline = false;
                            false
                        }
                        SessionCheck::Refused => {
                            app.sign_out(cx);
                            false
                        }
                        SessionCheck::Offline => {
                            app.offline = true;
                            cx.notify();
                            true
                        }
                    }
                });
                if !matches!(retry, Ok(true)) {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(wait)).await;
                wait = (wait * 2).min(30);
            }
        })
        .detach();
    }

    fn enter_authenticated(&mut self, token: String, user: UserProfile, cx: &mut Context<Self>) {
        self.session_token = Some(token.clone());
        self.home_hydrating = true;
        if let Some(existing) = &self.home_view {
            existing.update(cx, |home, cx| home.set_session(token, user, cx));
        } else {
            let home = cx.new(|cx| HomeView::new(token, user, cx));
            cx.subscribe(&home, |this, _view, event, cx| match event {
                HomeViewEvent::SignOut => this.sign_out(cx),
                HomeViewEvent::InitialDataLoaded => {
                    if this.home_hydrating {
                        this.home_hydrating = false;
                        this.reveal_rev = this.reveal_rev.wrapping_add(1);
                        cx.notify();
                    }
                }
            })
            .detach();
            self.home_view = Some(home);
        }

        // Safety timeout: never stay stuck on splash if the network is slow or offline
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |app, cx| {
                if app.home_hydrating {
                    app.home_hydrating = false;
                    app.reveal_rev = app.reveal_rev.wrapping_add(1);
                    cx.notify();
                }
            });
        })
        .detach();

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
        self.restoring_session = false;
        self.home_hydrating = false;
        self.reveal_rev = self.reveal_rev.wrapping_add(1);
        cx.notify();
    }

    fn render_splash(&self) -> impl IntoElement {
        let status = if self.offline {
            "No connection. Trying again..."
        } else if self.restoring_session {
            "Restoring your session..."
        } else {
            "Loading your library..."
        };

        div()
            .size_full()
            .bg(color(BG_WHITE))
            .font_family(FONT_UI)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(18.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        svg()
                            .path("icons/loom.svg")
                            .size(px(62.0))
                            .text_color(color(BRAND_PRIMARY))
                            .with_animation(
                                "splash-logo-pulse",
                                Animation::new(Duration::from_millis(1400)).repeat(),
                                |el, delta| {
                                    let wave = (delta * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                                    el.opacity(0.62 + wave * 0.38)
                                },
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_DISPLAY)
                            .text_size(px(26.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child("Loom"),
                    ),
            )
            // Sleek animated 3-dot peach loading indicator
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .children((0..3).map(|i| {
                        div()
                            .size(px(7.0))
                            .rounded_full()
                            .bg(color(BRAND_PRIMARY))
                            .with_animation(
                                ElementId::Name(format!("splash-dot-{i}").into()),
                                Animation::new(Duration::from_millis(950)).repeat(),
                                move |el, delta| {
                                    let phase = (delta + (i as f32) * 0.22) % 1.0;
                                    let wave = (phase * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                                    el.opacity(0.25 + wave * 0.75)
                                        .mt(px((1.0 - wave) * 4.0))
                                },
                            )
                    })),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(color(TEXT_MUTED))
                    .child(status),
            )
    }
}

impl Render for LoomApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if cx.reduce_motion() {
            cx.set_reduce_motion(false);
        }
        let show_splash = self.restoring_session || self.home_hydrating;
        let show_chrome = show_splash || self.home_view.is_none();
        let rev = self.reveal_rev;

        div()
            .relative()
            .size_full()
            .bg(color(BG_WHITE))
            .text_color(color(TEXT_PRIMARY))
            .child(
                div()
                    .size_full()
                    .flex()
                    .child(if show_splash {
                        self.render_splash().into_any_element()
                    } else if let Some(home) = &self.home_view {
                        div()
                            .size_full()
                            .child(home.clone())
                            .with_animation(
                                ElementId::Name(format!("app-reveal-{rev}").into()),
                                Animation::new(Duration::from_millis(260)),
                                |el, delta| {
                                    let ease = 1.0 - (1.0 - delta).powi(3);
                                    el.opacity(ease)
                                },
                            )
                            .into_any_element()
                    } else {
                        self.auth_view.clone().into_any_element()
                    }),
            )
            .when(show_chrome, |d| d.child(self.window_chrome.clone()))
    }
}
