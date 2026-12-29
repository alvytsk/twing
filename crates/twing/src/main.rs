mod assets;
mod backend;
mod components;
#[cfg(target_os = "linux")]
mod laptop;
mod present;
mod store;
mod theme;
mod views;

use gpui::{
    App, Bounds, Context, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use twing_core::Simulator;

use crate::{store::HardwareStore, theme::Theme, views::Shell};

const USAGE: &str = "\
Usage: twing [--simulate]

  --simulate  Show a simulated laptop instead of the real one";

fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let simulate = match arguments.as_slice() {
        [] => false,
        [option] if option == "--simulate" => true,
        [option] if option == "--help" => {
            println!("{USAGE}");
            return;
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };

    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            Theme::install(cx);
            views::bind_keys(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            cx.open_window(window_options(cx), move |window, cx| {
                let store = cx.new(|cx| store(simulate, cx));
                cx.new(|cx| Shell::new(store, window, cx))
            })
            .detach_and_log_err(cx);
        });
}

#[cfg(target_os = "linux")]
fn store(simulate: bool, cx: &mut Context<HardwareStore>) -> HardwareStore {
    if simulate {
        HardwareStore::simulated(Simulator::default(), cx)
    } else {
        HardwareStore::real(cx)
    }
}

/// There is no real backend for other systems.
#[cfg(not(target_os = "linux"))]
fn store(_simulate: bool, cx: &mut Context<HardwareStore>) -> HardwareStore {
    HardwareStore::simulated(Simulator::default(), cx)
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
            title: Some("Twing".into()),
            ..Default::default()
        }),
        app_id: Some("twing".into()),
        ..Default::default()
    }
}
