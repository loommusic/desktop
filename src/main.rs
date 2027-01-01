#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod art;
mod assets;
mod audio;
mod audio_cache;
mod components;
mod connect;
mod discord;
mod media_controls;
mod mix_store;
mod mixes;
mod theme;
mod transitions;
mod updater;
mod views;
mod youtube;

use app::LoomApp;
use assets::LoomAssets;
use gpui::{
    App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, px,
    size,
};

fn main() {
    theme::load_appearance();
    gpui_platform::application()
        .with_assets(LoomAssets)
        .run(|cx: &mut App| {
            // Load bundled custom typography (Plus Jakarta Sans + Bricolage Grotesque)
            assets::load_custom_fonts(cx);
            // Always run Loom's GPU animations regardless of Windows' reduced-motion setting
            cx.set_reduce_motion(false);
            let bounds = Bounds::centered(None, size(px(1160.0), px(740.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(980.0), px(660.0))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Loom".into()),
                        appears_transparent: true,
                        traffic_light_position: None,
                    }),
                    window_decorations: Some(WindowDecorations::Client),
                    ..Default::default()
                },
                |_window, cx| cx.new(LoomApp::new),
            )
            .detach();

            cx.activate(true);
        });
}
