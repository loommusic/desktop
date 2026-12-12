use gpui::{
    Animation, AnimationExt, AppContext, Context, Entity, EventEmitter, FontWeight,
    InteractiveElement, IntoElement, ObjectFit, ParentElement, Render, SharedString,
    SpringAnimation, SpringConfig, StatefulInteractiveElement, Styled, StyledImage, Transformation,
    Window, div, img, linear_color_stop, linear_gradient, prelude::FluentBuilder, px, radians,
    size, svg,
};
use std::f32::consts::TAU;
use std::time::Duration;

use crate::api::{self, UserProfile};
use crate::components::text_input::{TextInput, TextInputEvent};
use crate::theme::{
    BG_SUBTLE, BG_WHITE, BORDER_SUBTLE, BRAND_HOVER, BRAND_PRIMARY, BRAND_TINT, DANGER, DANGER_BG,
    DANGER_BORDER, DISCORD_BG, TEXT_MUTED, TEXT_ON_BRAND, TEXT_PRIMARY, TEXT_SECONDARY, color,
    color_alpha, lerp_rgb, make_inset_shadow, make_shadow,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMode {
    SignIn,
    Register,
}

pub enum AuthViewEvent {
    Authenticated { token: String, user: UserProfile },
}

#[derive(Debug, Clone, Copy, Default)]
struct ButtonAnimState {
    hovered: bool,
    pressed: bool,
}

impl ButtonAnimState {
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

    /// Spring target: 0.0 idle, 1.0 hovered, -0.7 pressed
    fn target(&self) -> f32 {
        if self.pressed {
            -0.7
        } else if self.hovered {
            1.0
        } else {
            0.0
        }
    }
}

pub struct AuthView {
    mode: AuthMode,
    mode_revision: u64,
    identifier_input: Entity<TextInput>,
    email_input: Entity<TextInput>,
    username_input: Entity<TextInput>,
    password_input: Entity<TextInput>,
    loading: bool,
    status_note: Option<SharedString>,
    error_message: Option<SharedString>,
    google_btn: ButtonAnimState,
    discord_btn: ButtonAnimState,
    submit_btn: ButtonAnimState,
}

impl EventEmitter<AuthViewEvent> for AuthView {}

impl AuthView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let identifier_input = cx.new(|cx| {
            TextInput::new(
                "auth-identifier",
                "Email or username",
                "you@example.com",
                false,
                cx,
            )
        });
        let email_input = cx.new(|cx| {
            TextInput::new("auth-email", "Email", "you@example.com", false, cx)
        });
        let username_input = cx.new(|cx| {
            TextInput::new("auth-username", "Username", "yourhandle", false, cx)
        });
        let password_input = cx.new(|cx| {
            TextInput::new("auth-password", "Password", "••••••••", true, cx)
        });

        // Subscribe to Enter / Tab on inputs
        cx.subscribe(&identifier_input, |this, _input, event, cx| match event {
            TextInputEvent::Submit => this.submit_credentials(cx),
            TextInputEvent::Tab => {}
        })
        .detach();

        cx.subscribe(&email_input, |this, _input, event, cx| match event {
            TextInputEvent::Submit => this.submit_credentials(cx),
            TextInputEvent::Tab => {}
        })
        .detach();

        cx.subscribe(&username_input, |this, _input, event, cx| match event {
            TextInputEvent::Submit => this.submit_credentials(cx),
            TextInputEvent::Tab => {}
        })
        .detach();

        cx.subscribe(&password_input, |this, _input, event, cx| match event {
            TextInputEvent::Submit => this.submit_credentials(cx),
            TextInputEvent::Tab => {}
        })
        .detach();

        Self {
            mode: AuthMode::SignIn,
            mode_revision: 0,
            identifier_input,
            email_input,
            username_input,
            password_input,
            loading: false,
            status_note: None,
            error_message: None,
            google_btn: ButtonAnimState::default(),
            discord_btn: ButtonAnimState::default(),
            submit_btn: ButtonAnimState::default(),
        }
    }

    fn set_mode(&mut self, mode: AuthMode, cx: &mut Context<Self>) {
        if self.mode == mode || self.loading {
            return;
        }
        self.mode = mode;
        self.mode_revision = self.mode_revision.wrapping_add(1);
        self.error_message = None;
        self.status_note = None;
        self.password_input.update(cx, |input, cx| input.clear(cx));
        cx.notify();
    }

    fn submit_credentials(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }

        let mode = self.mode;
        let identifier = self.identifier_input.read(cx).value().trim().to_string();
        let email = self.email_input.read(cx).value().trim().to_string();
        let username = self.username_input.read(cx).value().trim().to_string();
        let password = self.password_input.read(cx).value().to_string();

        match mode {
            AuthMode::SignIn => {
                if identifier.is_empty() || password.is_empty() {
                    self.error_message = Some("Please enter your email/username and password.".into());
                    cx.notify();
                    return;
                }
            }
            AuthMode::Register => {
                if email.is_empty() || username.is_empty() || password.len() < 8 {
                    self.error_message =
                        Some("Fill in email, username, and a password (8+ characters).".into());
                    cx.notify();
                    return;
                }
            }
        }

        self.loading = true;
        self.error_message = None;
        self.status_note = Some(
            if mode == AuthMode::SignIn {
                "Signing in..."
            } else {
                "Creating your account..."
            }
            .into(),
        );
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            match mode {
                AuthMode::SignIn => api::login_with_password(&identifier, &password),
                AuthMode::Register => api::register_with_password(&email, &username, &password),
            }
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.loading = false;
                view.status_note = None;
                match result {
                    Ok((token, user)) => {
                        view.error_message = None;
                        cx.emit(AuthViewEvent::Authenticated { token, user });
                    }
                    Err(err) => {
                        view.error_message = Some(err.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_oauth(&mut self, provider: &'static str, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error_message = None;
        let label = if provider == "discord" {
            "Discord"
        } else {
            "Google"
        };
        self.status_note = Some(format!("Continue with {label} in your browser...").into());
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { api::login_with_oauth(provider) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.loading = false;
                view.status_note = None;
                match result {
                    Ok((token, user)) => {
                        view.error_message = None;
                        cx.emit(AuthViewEvent::Authenticated { token, user });
                    }
                    Err(err) => {
                        view.error_message = Some(err.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_google_icon() -> impl IntoElement {
        div()
            .relative()
            .size(px(17.0))
            .flex_shrink_0()
            .child(
                svg()
                    .path("icons/google-blue.svg")
                    .absolute()
                    .inset_0()
                    .size(px(17.0))
                    .text_color(color(0x4285F4)),
            )
            .child(
                svg()
                    .path("icons/google-green.svg")
                    .absolute()
                    .inset_0()
                    .size(px(17.0))
                    .text_color(color(0x34A853)),
            )
            .child(
                svg()
                    .path("icons/google-yellow.svg")
                    .absolute()
                    .inset_0()
                    .size(px(17.0))
                    .text_color(color(0xFBBC05)),
            )
            .child(
                svg()
                    .path("icons/google-red.svg")
                    .absolute()
                    .inset_0()
                    .size(px(17.0))
                    .text_color(color(0xEA4335)),
            )
    }

    fn render_animated_logo() -> impl IntoElement {
        let harmonic_bars = (0..9).map(|i| {
            let center_weight = 1.0 - ((i as f32 - 4.0).abs() / 4.5) * 0.55;
            let bar_phase = i as f32 * 0.11;
            div()
                .w(px(3.5))
                .rounded_full()
                .with_animation(
                    SharedString::from(format!("loom-wave-bar-{i}")),
                    Animation::new(Duration::from_millis(2400)).repeat(),
                    move |el, delta| {
                        let wave = ((delta + bar_phase) * TAU).sin() * 0.5 + 0.5;
                        let h = 6.0 + wave * 18.0 * center_weight;
                        let alpha = 0.32 + wave * 0.58;
                        let a_byte = (alpha.clamp(0.0, 1.0) * 255.0) as u32;
                        el.h(px(h)).bg(color_alpha(0xFFFFFF00 | a_byte))
                    },
                )
        });

        div()
            .flex_1()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(18.0))
            .child(
                // Pure sculptural animated Loom logo — no rings, no circles around it
                div()
                    .relative()
                    .size(px(210.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        // Subtle kinetic echo of the logo trailing slightly behind
                        svg()
                            .path("icons/loom-white.svg")
                            .absolute()
                            .size(px(186.0))
                            .text_color(color(TEXT_ON_BRAND))
                            .with_animation(
                                "loom-logo-echo",
                                Animation::new(Duration::from_millis(4800)).repeat(),
                                |el, delta| {
                                    let t = (delta - 0.08).rem_euclid(1.0) * TAU;
                                    let sway = t.sin() * 0.095;
                                    let pulse = 1.04 + (t * 2.0).sin() * 0.045;
                                    let float_y = t.cos() * 7.0;
                                    let alpha = 0.14 + (t.sin() * 0.5 + 0.5) * 0.10;
                                    el.mt(px(float_y))
                                        .with_transformation(
                                            Transformation::rotate(radians(sway))
                                                .with_scaling(size(pulse, pulse))
                                                .with_alpha(alpha),
                                        )
                                },
                            ),
                    )
                    .child(
                        // Upper woven crown stroke — organic sway + breathing + float
                        svg()
                            .path("icons/loom-top-white.svg")
                            .absolute()
                            .size(px(186.0))
                            .text_color(color(TEXT_ON_BRAND))
                            .with_animation(
                                "loom-logo-top",
                                Animation::new(Duration::from_millis(4800)).repeat(),
                                |el, delta| {
                                    let t = delta * TAU;
                                    let sway = t.sin() * 0.075;
                                    let scale_x = 1.0 + (t * 2.0).sin() * 0.032;
                                    let scale_y = 1.0 + (t * 2.0 + 0.6).sin() * 0.036;
                                    let float_y = t.cos() * 7.5;
                                    el.mt(px(float_y))
                                        .with_transformation(
                                            Transformation::rotate(radians(sway))
                                                .with_scaling(size(scale_x, scale_y)),
                                        )
                                },
                            ),
                    )
                    .child(
                        // Lower woven loop stroke — subtle phase-shifted harmony
                        svg()
                            .path("icons/loom-bottom-white.svg")
                            .absolute()
                            .size(px(186.0))
                            .text_color(color(TEXT_ON_BRAND))
                            .with_animation(
                                "loom-logo-bottom",
                                Animation::new(Duration::from_millis(4800)).repeat(),
                                |el, delta| {
                                    let t = (delta + 0.06) * TAU;
                                    let sway = t.sin() * 0.055;
                                    let scale = 1.0 + (t * 2.0 - 0.5).sin() * 0.04;
                                    let float_y = t.cos() * 6.0;
                                    el.mt(px(float_y))
                                        .with_transformation(
                                            Transformation::rotate(radians(sway))
                                                .with_scaling(size(scale, scale)),
                                        )
                                },
                            ),
                    ),
            )
            .child(
                // Subtle flowing harmonic wave bars below
                div()
                    .h(px(26.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(5.0))
                    .children(harmonic_bars),
            )
    }

    fn render_brand_panel(&self) -> impl IntoElement {
        div()
            .relative()
            .w(px(460.0))
            .h_full()
            .overflow_hidden()
            .bg(color(BRAND_PRIMARY))
            .child(
                img("images/gradient.jpeg")
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .child(
                // Full-bleed editorial overlay content
                div()
                    .absolute()
                    .inset_0()
                    .p(px(36.0))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(
                        // Clean, bare white wordmark
                        div()
                            .text_size(px(24.0))
                            .line_height(px(26.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(color(TEXT_ON_BRAND))
                            .child("Loom"),
                    )
                    .child(Self::render_animated_logo())
                    .child(
                        // Bottom editorial headline & subtitle
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(28.0))
                                    .line_height(px(34.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(color(TEXT_ON_BRAND))
                                    .child("Music, woven together."),
                            )
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .line_height(px(20.0))
                                    .text_color(color_alpha(0xFFFFFFDC))
                                    .child("Multi-source streaming, syllable-synced lyrics, and effortless playback across every device."),
                            ),
                    ),
            )
    }

    fn render_form_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_signin = self.mode == AuthMode::SignIn;

        div()
            .flex_1()
            .h_full()
            .bg(color(BG_WHITE))
            .flex()
            .items_center()
            .justify_center()
            .px(px(40.0))
            .child(
                div()
                    .w(px(372.0))
                    .flex()
                    .flex_col()
                    .gap(px(18.0))
                    .child(
                        // Segmented switcher with domed spring-gliding active squircle pill
                        div()
                            .relative()
                            .h(px(46.0))
                            .w(px(372.0))
                            .p(px(4.0))
                            .rounded(px(17.0))
                            .bg(color(BG_SUBTLE))
                            .shadow(vec![make_inset_shadow(0x181512, 0.05, 1.5, 3.0)])
                            .flex()
                            .flex_row()
                            .items_center()
                            .child(
                                // Sliding domed porcelain pill driven by spring physics
                                div()
                                    .absolute()
                                    .top(px(4.0))
                                    .h(px(38.0))
                                    .w(px(180.0))
                                    .rounded(px(14.0))
                                    .bg(linear_gradient(
                                        180.0,
                                        linear_color_stop(color(0xFFFFFF), 0.0),
                                        linear_color_stop(color(0xF7F4F0), 1.0),
                                    ))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .shadow(vec![
                                        make_inset_shadow(0xFFFFFF, 0.95, 1.5, 2.0),
                                        make_inset_shadow(0x181512, 0.05, -1.5, 2.5),
                                        make_shadow(0x181512, 0.08, 2.5, 8.0),
                                    ])
                                    .with_spring(
                                        "auth-tab-pill",
                                        SpringAnimation::new(SpringConfig::new(420.0, 30.0, 1.0))
                                            .to(if is_signin { 4.0 } else { 188.0 }),
                                        |el, x| el.left(px(x)),
                                    ),
                            )
                            .child(
                                div()
                                    .id("tab-signin")
                                    .relative()
                                    .flex_1()
                                    .h(px(36.0))
                                    .rounded(px(12.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_size(px(13.0))
                                    .line_height(px(13.0))
                                    .font_weight(if is_signin {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if is_signin {
                                        color(TEXT_PRIMARY)
                                    } else {
                                        color(TEXT_SECONDARY)
                                    })
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.set_mode(AuthMode::SignIn, cx);
                                    }))
                                    .child("Sign in"),
                            )
                            .child(
                                div()
                                    .id("tab-register")
                                    .relative()
                                    .flex_1()
                                    .h(px(36.0))
                                    .rounded(px(12.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_size(px(13.0))
                                    .line_height(px(13.0))
                                    .font_weight(if !is_signin {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if !is_signin {
                                        color(TEXT_PRIMARY)
                                    } else {
                                        color(TEXT_SECONDARY)
                                    })
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.set_mode(AuthMode::Register, cx);
                                    }))
                                    .child("Create account"),
                            ),
                    )
                    .child(
                        // Title + subtitle (smooth slide & fade on mode switch)
                        {
                            let rev = self.mode_revision;
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(24.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child(if is_signin {
                                            "Welcome back"
                                        } else {
                                            "Create your account"
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .text_color(color(TEXT_SECONDARY))
                                        .child(if is_signin {
                                            "Sign in to sync your library, playlists, and devices."
                                        } else {
                                            "Join Loom in seconds with OAuth or email."
                                        }),
                                )
                                .with_animation(
                                    SharedString::from(format!("auth-heading-{rev}")),
                                    Animation::new(Duration::from_millis(240)),
                                    move |el, delta| {
                                        if rev == 0 {
                                            el
                                        } else {
                                            let t = 1.0 - (1.0 - delta).powi(3);
                                            el.mt(px((1.0 - t) * 8.0)).opacity(0.2 + 0.8 * t)
                                        }
                                    },
                                )
                        }
                    )
                    .child(
                        // Squircle OAuth Buttons with true physics springs (interruptible hover lift + press squish)
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(10.0))
                            .child({
                                let target = self.google_btn.target();
                                div()
                                    .flex_1()
                                    .h(px(48.0))
                                    .flex()
                                    .items_center()
                                    .child(
                                        div()
                                            .id("oauth-google")
                                            .flex_1()
                                            .h(px(46.0))
                                            .rounded(px(16.0))
                                            .border_1()
                                            .cursor_pointer()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_center()
                                            .gap(px(10.0))
                                            .on_hover(cx.listener(|this, hovered, _win, cx| {
                                                if this.google_btn.set_hover(*hovered) {
                                                    cx.notify();
                                                }
                                            }))
                                            .on_mouse_down(
                                                gpui::MouseButton::Left,
                                                cx.listener(|this, _ev, _win, cx| {
                                                    if this.google_btn.set_pressed(true) {
                                                        cx.notify();
                                                    }
                                                }),
                                            )
                                            .on_mouse_up(
                                                gpui::MouseButton::Left,
                                                cx.listener(|this, _ev, _win, cx| {
                                                    if this.google_btn.set_pressed(false) {
                                                        cx.notify();
                                                    }
                                                }),
                                            )
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.google_btn.set_pressed(false);
                                                this.start_oauth("google", cx);
                                            }))
                                            .child(Self::render_google_icon())
                                            .child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .line_height(px(14.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child("Google"),
                                            )
                                            .with_spring(
                                                "google-btn-spring",
                                                SpringAnimation::new(SpringConfig::new(
                                                    480.0, 28.0, 1.0,
                                                ))
                                                .to(target),
                                                |el, v| {
                                                    let h = v.clamp(0.0, 1.2);
                                                    let p = (-v).clamp(0.0, 1.0);
                                                    let top_col = if p > 0.01 {
                                                        lerp_rgb(0xFFFFFF, 0xF3EEE8, p)
                                                    } else {
                                                        lerp_rgb(0xFFFFFF, 0xFFFFFF, h)
                                                    };
                                                    let bot_col = if p > 0.01 {
                                                        lerp_rgb(0xF4EFEA, 0xFAF7F4, p)
                                                    } else {
                                                        lerp_rgb(0xF4EFEA, 0xFAF3EC, h)
                                                    };
                                                    let bd = if p > 0.01 {
                                                        lerp_rgb(0xE4DDD5, 0xD96A40, p)
                                                    } else {
                                                        lerp_rgb(0xE4DDD5, BRAND_PRIMARY, h * 0.75)
                                                    };
                                                    let lift = -1.6 * h + 1.2 * p;
                                                    let sh_a = (0.07 + 0.06 * h - 0.04 * p).max(0.02);
                                                    let sh_y = (3.5 + 4.5 * h - 2.0 * p).max(1.0);
                                                    let sh_b = (10.0 + 10.0 * h - 5.0 * p).max(4.0);
                                                    let top_shine = (0.95 - 0.45 * p).max(0.3);
                                                    let bot_shade = (0.07 + 0.03 * h - 0.04 * p).max(0.02);
                                                    el.bg(linear_gradient(
                                                        180.0,
                                                        linear_color_stop(top_col, 0.0),
                                                        linear_color_stop(bot_col, 1.0),
                                                    ))
                                                    .border_color(bd)
                                                    .mt(px(lift))
                                                    .shadow(vec![
                                                        make_inset_shadow(0xFFFFFF, top_shine, 2.0, 2.5),
                                                        make_inset_shadow(0x181512, bot_shade, -2.0, 3.5),
                                                        make_shadow(0x181512, sh_a, sh_y, sh_b),
                                                    ])
                                                },
                                            ),
                                    )
                            })
                            .child({
                                let target = self.discord_btn.target();
                                div()
                                    .flex_1()
                                    .h(px(48.0))
                                    .flex()
                                    .items_center()
                                    .child(
                                        div()
                                            .id("oauth-discord")
                                            .flex_1()
                                            .h(px(46.0))
                                            .rounded(px(16.0))
                                            .border_1()
                                            .cursor_pointer()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_center()
                                            .gap(px(10.0))
                                            .on_hover(cx.listener(|this, hovered, _win, cx| {
                                                if this.discord_btn.set_hover(*hovered) {
                                                    cx.notify();
                                                }
                                            }))
                                            .on_mouse_down(
                                                gpui::MouseButton::Left,
                                                cx.listener(|this, _ev, _win, cx| {
                                                    if this.discord_btn.set_pressed(true) {
                                                        cx.notify();
                                                    }
                                                }),
                                            )
                                            .on_mouse_up(
                                                gpui::MouseButton::Left,
                                                cx.listener(|this, _ev, _win, cx| {
                                                    if this.discord_btn.set_pressed(false) {
                                                        cx.notify();
                                                    }
                                                }),
                                            )
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.discord_btn.set_pressed(false);
                                                this.start_oauth("discord", cx);
                                            }))
                                            .child(
                                                svg()
                                                    .path("icons/discord.svg")
                                                    .size(px(18.0))
                                                    .flex_shrink_0()
                                                    .text_color(color(DISCORD_BG)),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .line_height(px(14.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child("Discord"),
                                            )
                                            .with_spring(
                                                "discord-btn-spring",
                                                SpringAnimation::new(SpringConfig::new(
                                                    480.0, 28.0, 1.0,
                                                ))
                                                .to(target),
                                                |el, v| {
                                                    let h = v.clamp(0.0, 1.2);
                                                    let p = (-v).clamp(0.0, 1.0);
                                                    let top_col = if p > 0.01 {
                                                        lerp_rgb(0xFFFFFF, 0xECEEFE, p)
                                                    } else {
                                                        lerp_rgb(0xFFFFFF, 0xFFFFFF, h)
                                                    };
                                                    let bot_col = if p > 0.01 {
                                                        lerp_rgb(0xF4EFEA, 0xF5F6FF, p)
                                                    } else {
                                                        lerp_rgb(0xF4EFEA, 0xF1F3FF, h)
                                                    };
                                                    let bd = if p > 0.01 {
                                                        lerp_rgb(0xE4DDD5, 0x4752C4, p)
                                                    } else {
                                                        lerp_rgb(0xE4DDD5, DISCORD_BG, h * 0.75)
                                                    };
                                                    let lift = -1.6 * h + 1.2 * p;
                                                    let sh_a = (0.07 + 0.10 * h - 0.04 * p).max(0.02);
                                                    let sh_y = (3.5 + 4.5 * h - 2.0 * p).max(1.0);
                                                    let sh_b = (10.0 + 10.0 * h - 5.0 * p).max(4.0);
                                                    let top_shine = (0.95 - 0.45 * p).max(0.3);
                                                    let bot_shade = (0.07 + 0.03 * h - 0.04 * p).max(0.02);
                                                    el.bg(linear_gradient(
                                                        180.0,
                                                        linear_color_stop(top_col, 0.0),
                                                        linear_color_stop(bot_col, 1.0),
                                                    ))
                                                    .border_color(bd)
                                                    .mt(px(lift))
                                                    .shadow(vec![
                                                        make_inset_shadow(0xFFFFFF, top_shine, 2.0, 2.5),
                                                        make_inset_shadow(0x181512, bot_shade, -2.0, 3.5),
                                                        make_shadow(DISCORD_BG, sh_a, sh_y, sh_b),
                                                    ])
                                                },
                                            ),
                                    )
                            }),
                    )
                    .child(
                        // Divider
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(div().flex_1().h(px(1.0)).bg(color(BORDER_SUBTLE)))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(color(TEXT_MUTED))
                                    .child("or continue with email"),
                            )
                            .child(div().flex_1().h(px(1.0)).bg(color(BORDER_SUBTLE))),
                    )
                    .child(
                        // Input fields (smooth slide & fade on mode switch)
                        {
                            let rev = self.mode_revision;
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .when(is_signin, |el| el.child(self.identifier_input.clone()))
                                .when(!is_signin, |el| {
                                    el.child(self.email_input.clone())
                                        .child(self.username_input.clone())
                                })
                                .child(self.password_input.clone())
                                .with_animation(
                                    SharedString::from(format!("auth-fields-{rev}")),
                                    Animation::new(Duration::from_millis(260)),
                                    move |el, delta| {
                                        if rev == 0 {
                                            el
                                        } else {
                                            let t = 1.0 - (1.0 - delta).powi(3);
                                            el.mt(px((1.0 - t) * 10.0)).opacity(0.2 + 0.8 * t)
                                        }
                                    },
                                )
                        }
                    )
                    .when_some(self.error_message.clone(), |el, err| {
                        el.child(
                            div()
                                .px(px(12.0))
                                .py(px(9.0))
                                .rounded(px(9.0))
                                .bg(color(DANGER_BG))
                                .border_1()
                                .border_color(color(DANGER_BORDER))
                                .text_size(px(12.5))
                                .text_color(color(DANGER))
                                .child(err),
                        )
                    })
                    .when_some(self.status_note.clone(), |el, note| {
                        el.child(
                            div()
                                .px(px(12.0))
                                .py(px(9.0))
                                .rounded(px(9.0))
                                .bg(color(BRAND_TINT))
                                .border_1()
                                .border_color(color(crate::theme::BRAND_PEACH))
                                .text_size(px(12.5))
                                .text_color(color(BRAND_PRIMARY))
                                .child(note),
                        )
                    })
                    .child(
                        // Primary Submit CTA (physics spring terracotta glow, lift & tactile press)
                        {
                            let target = self.submit_btn.target();
                            div()
                                .h(px(50.0))
                                .w_full()
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .id("auth-submit")
                                        .h(px(48.0))
                                        .w_full()
                                        .rounded(px(16.0))
                                        .border_1()
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(14.0))
                                        .line_height(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_ON_BRAND))
                                        .on_hover(cx.listener(|this, hovered, _win, cx| {
                                            if this.submit_btn.set_hover(*hovered) {
                                                cx.notify();
                                            }
                                        }))
                                        .on_mouse_down(
                                            gpui::MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                if this.submit_btn.set_pressed(true) {
                                                    cx.notify();
                                                }
                                            }),
                                        )
                                        .on_mouse_up(
                                            gpui::MouseButton::Left,
                                            cx.listener(|this, _ev, _win, cx| {
                                                if this.submit_btn.set_pressed(false) {
                                                    cx.notify();
                                                }
                                            }),
                                        )
                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                            this.submit_btn.set_pressed(false);
                                            this.submit_credentials(cx);
                                        }))
                                        .child(if self.loading {
                                            "Please wait..."
                                        } else if is_signin {
                                            "Sign in"
                                        } else {
                                            "Create account"
                                        })
                                        .with_spring(
                                            "submit-btn-spring",
                                            SpringAnimation::new(SpringConfig::new(
                                                480.0, 27.0, 1.0,
                                            ))
                                            .to(target),
                                            |el, v| {
                                                let h = v.clamp(0.0, 1.2);
                                                let p = (-v).clamp(0.0, 1.0);
                                                let top_col = if p > 0.01 {
                                                    lerp_rgb(0xF6946C, 0xDF6A3E, p)
                                                } else {
                                                    lerp_rgb(0xF6946C, 0xFA9F7A, h)
                                                };
                                                let bot_col = if p > 0.01 {
                                                    lerp_rgb(0xE36B3F, 0xD25B2F, p)
                                                } else {
                                                    lerp_rgb(0xE36B3F, 0xDC6235, h)
                                                };
                                                let lift = -1.8 * h + 1.2 * p;
                                                let sh_a = (0.26 + 0.16 * h - 0.12 * p).max(0.10);
                                                let sh_y = (5.0 + 5.0 * h - 3.0 * p).max(1.5);
                                                let sh_b = (14.0 + 10.0 * h - 7.0 * p).max(5.0);
                                                let top_shine = (0.46 + 0.14 * h - 0.28 * p).max(0.15);
                                                let bot_shade = (0.22 - 0.08 * p).max(0.10);
                                                el.bg(linear_gradient(
                                                    180.0,
                                                    linear_color_stop(top_col, 0.0),
                                                    linear_color_stop(bot_col, 1.0),
                                                ))
                                                .border_color(color(0xDF6C40))
                                                .mt(px(lift))
                                                .shadow(vec![
                                                    make_inset_shadow(0xFFFFFF, top_shine, 2.0, 3.0),
                                                    make_inset_shadow(0x8A2E0E, bot_shade, -2.5, 4.0),
                                                    make_shadow(
                                                        BRAND_PRIMARY,
                                                        sh_a,
                                                        sh_y,
                                                        sh_b,
                                                    ),
                                                ])
                                            },
                                        ),
                                )
                        }
                    )
                    .child(
                        // Bottom toggle link
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(5.0))
                            .text_size(px(12.5))
                            .child(
                                div()
                                    .text_color(color(TEXT_MUTED))
                                    .child(if is_signin {
                                        "New to Loom?"
                                    } else {
                                        "Already have an account?"
                                    }),
                            )
                            .child(
                                div()
                                    .id("auth-switch-link")
                                    .cursor_pointer()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .hover(|s| s.text_color(color(BRAND_HOVER)))
                                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                                        let next = if is_signin {
                                            AuthMode::Register
                                        } else {
                                            AuthMode::SignIn
                                        };
                                        this.set_mode(next, cx);
                                    }))
                                    .child(if is_signin {
                                        "Create an account"
                                    } else {
                                        "Sign in"
                                    }),
                            ),
                    ),
            )
    }
}

impl Render for AuthView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_row()
            .bg(color(BG_WHITE))
            .child(self.render_brand_panel())
            .child(self.render_form_panel(cx))
    }
}
