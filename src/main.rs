mod api;
mod app;
mod assets;
mod components;
mod theme;
mod views;

use app::LoomApp;
use assets::LoomAssets;
use gpui::{
    App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, px,
    size,
};

fn main() {
    gpui_platform::application()
        .with_assets(LoomAssets)
        .run(|cx: &mut App| {
            // Always run Loom's GPU animations regardless of Windows' reduced-motion setting
            cx.set_reduce_motion(false);
            let bounds = Bounds::centered(None, size(px(1060.0), px(680.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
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
