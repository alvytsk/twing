mod assets;
mod backend;
mod components;
mod present;
mod store;
mod theme;
mod views;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use tweakwing_core::Simulator;

use crate::{theme::Theme, views::Shell};

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(|cx: &mut App| {
            Theme::install(cx);
            views::bind_keys(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            cx.open_window(window_options(cx), |window, cx| {
                cx.new(|cx| Shell::new(Simulator::default(), window, cx))
            })
            .detach_and_log_err(cx);
        });
}

fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(880.), px(620.)),
            cx,
        ))),
        window_min_size: Some(size(px(480.), px(480.))),
        titlebar: Some(TitlebarOptions {
            title: Some("Tweakwing".into()),
            ..Default::default()
        }),
        app_id: Some("tweakwing".into()),
        ..Default::default()
    }
}
