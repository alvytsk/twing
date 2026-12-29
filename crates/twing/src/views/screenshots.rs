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

fn headless() -> HeadlessAppContext {
    let mut cx = HeadlessAppContext::with_platform(
        Arc::new(CosmicTextSystem::new("IBM Plex Sans")),
        Arc::new(Assets),
        gpui_platform::current_headless_renderer,
    );
    cx.update(|cx| {
        Theme::install(cx);
        bind_keys(cx);
    });
    cx
}

fn capture(shot: &Shot, directory: &std::path::Path) {
    let mut cx = headless();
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

/// Shows this laptop. Reads UPower and `twingd` on the system bus, and changes
/// nothing:
///
/// `TWING_SCREENSHOTS=/some/dir cargo test -p twing -- --ignored real_laptop`
#[cfg(target_os = "linux")]
#[test]
#[ignore = "reads the system bus; needs a GPU driver and an output directory"]
fn real_laptop() {
    let directory =
        PathBuf::from(std::env::var_os("TWING_SCREENSHOTS").expect("TWING_SCREENSHOTS is not set"));
    // The backend waits for the bus, which the virtual clock knows nothing of.
    let (requests, request_rx) = futures::channel::mpsc::unbounded();
    let (update_tx, mut updates) = futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        futures::executor::block_on(crate::laptop::run(
            zbus::connection::Builder::system,
            request_rx,
            update_tx,
        ));
    });
    std::thread::sleep(Duration::from_secs(2));
    let mut snapshot = crate::laptop::unknown();
    while let Ok(crate::backend::Update::Backend(event)) = updates.try_recv() {
        if let twing_core::BackendEvent::Snapshot(new) = event {
            snapshot = new;
        }
    }
    drop(requests);
    println!("{snapshot:#?}");

    let mut cx = headless();
    let window = cx
        .open_window(size(px(880.), px(620.)), |window, cx| {
            let store = gpui::AppContext::new(cx, |cx| {
                HardwareStore::new(snapshot, None, cx, |_, _| std::future::pending())
            });
            gpui::AppContext::new(cx, |cx| Shell::new(store, window, cx))
        })
        .unwrap();
    for (key, name) in [("ctrl-1", "real-overview"), ("ctrl-2", "real-battery")] {
        cx.update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
            window.draw(cx).clear(cx);
        })
        .unwrap();
        cx.capture_screenshot(window.into())
            .unwrap()
            .save(directory.join(name).with_extension("png"))
            .unwrap();
    }
}
