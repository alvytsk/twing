//! Renders screens to PNG files without a display. Run on demand:
//!
//! `TWING_SCREENSHOTS=/some/dir cargo test -p twing -- --ignored screenshots`

use std::{path::PathBuf, sync::Arc, time::Duration};

use gpui::{HeadlessAppContext, Keystroke, px, size};
use gpui_renderer_wgpu::CosmicTextSystem;
use twing_core::{ChargeLevel, Command, SimCommand, Simulator};

use super::{Shell, bind_keys};
use crate::{assets::Assets, store::HardwareStore, theme::Theme};

const WRITE_TIME: Duration = Duration::from_millis(400);

struct Shot {
    name: &'static str,
    size: (f32, f32),
    keys: &'static [&'static str],
    simulator: &'static [SimCommand],
    commands: &'static [Command],
    /// Whether to wait until the last command is confirmed.
    finish: bool,
}

#[test]
#[ignore = "needs a GPU driver and an output directory"]
fn screenshots() {
    let directory =
        PathBuf::from(std::env::var_os("TWING_SCREENSHOTS").expect("TWING_SCREENSHOTS is not set"));
    let sixty = Command::SetLimit(ChargeLevel::new(60).unwrap());
    let base = Shot {
        name: "",
        size: (880., 620.),
        keys: &["ctrl-2"],
        simulator: &[],
        commands: &[],
        finish: true,
    };
    let sixty_only: &'static [Command] = Box::leak(Box::new([sixty]));
    for shot in [
        Shot {
            name: "overview",
            keys: &["ctrl-1"],
            ..base
        },
        Shot {
            name: "battery",
            ..base
        },
        Shot {
            name: "pending",
            commands: sixty_only,
            finish: false,
            ..base
        },
        Shot {
            name: "failed",
            keys: &["ctrl-2", "ctrl-j", "tab"],
            simulator: &[SimCommand::FailNextWrite(true)],
            commands: sixty_only,
            ..base
        },
        Shot {
            name: "travel-narrow",
            size: (480., 700.),
            keys: &["ctrl-2", "ctrl-j"],
            commands: &[Command::StartTopUp],
            ..base
        },
    ] {
        capture(&shot, &directory);
    }
}

fn capture(shot: &Shot, directory: &std::path::Path) {
    let mut cx = HeadlessAppContext::with_platform(
        Arc::new(CosmicTextSystem::new("IBM Plex Sans")),
        Arc::new(Assets),
        gpui_platform::current_headless_renderer,
    );
    cx.update(|cx| {
        Theme::install(cx);
        bind_keys(cx);
    });
    let window = cx
        .open_window(size(px(shot.size.0), px(shot.size.1)), |window, cx| {
            let store =
                gpui::AppContext::new(cx, |cx| HardwareStore::simulated(Simulator::default(), cx));
            gpui::AppContext::new(cx, |cx| Shell::new(store, window, cx))
        })
        .unwrap();
    let handle = window.into();
    cx.simulate_window_scale_factor_change(handle, 1.7);
    cx.update_window(handle, |_, window, cx| {
        window.draw(cx).clear(cx);
        for key in shot.keys {
            window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
            window.draw(cx).clear(cx);
        }
    })
    .unwrap();
    let store = cx.update(|cx| window.read(cx).unwrap().store());
    cx.update(|cx| {
        store.update(cx, |store, cx| {
            for command in shot.simulator {
                store.control_simulator(*command, cx);
            }
            for command in shot.commands {
                store.submit(*command, cx);
            }
        });
    });
    cx.run_until_parked();
    if shot.finish {
        cx.advance_clock(WRITE_TIME);
        cx.run_until_parked();
    }
    cx.update_window(handle, |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    cx.capture_screenshot(handle)
        .unwrap()
        .save(directory.join(shot.name).with_extension("png"))
        .unwrap();
}
