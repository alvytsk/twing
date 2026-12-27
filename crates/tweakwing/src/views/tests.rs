use std::time::Duration;

use gpui::{
    Entity, Focusable, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext,
    WindowVisibility, px, size,
};
use tweakwing_core::{ChargeLevel, ChargeStatus, PolicyState, SimCommand, Simulator, Snapshot};

use super::{Shell, bind_keys};
use crate::{store::HardwareStore, theme::Theme};

const WRITE_TIME: Duration = Duration::from_millis(400);

/// Tab stops on the Battery screen, in order.
const SEGMENT_60: usize = 6;
const FULL_CHARGE: usize = 10;
const ADAPTER: usize = 11;
const FAIL_NEXT_WRITE: usize = 12;
const SPEED_FAST: usize = 14;

struct Ui<'a> {
    cx: &'a mut VisualTestContext,
    shell: Entity<Shell>,
    store: Entity<HardwareStore>,
}

impl<'a> Ui<'a> {
    fn open(simulator: Simulator, cx: &'a mut TestAppContext) -> Self {
        cx.update(|cx| {
            Theme::install(cx);
            bind_keys(cx);
        });
        let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(simulator, window, cx));
        cx.simulate_resize(size(px(880.), px(900.)));
        let store = shell.read_with(cx, |shell, _| shell.store());
        Self { cx, shell, store }
    }

    fn at_80(cx: &'a mut TestAppContext) -> Self {
        Self::open(Simulator::new(80, level(80), true), cx)
    }

    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.settle();
    }

    /// Activates the nth tab stop, counted from the window's initial focus.
    fn activate(&mut self, tab_stop: usize) {
        let shell = self.shell.clone();
        self.cx
            .update(|window, cx| shell.focus_handle(cx).focus(window, cx));
        for _ in 0..tab_stop {
            self.keys("tab");
        }
        self.keys("enter");
        // GPUI clicks on release, which 0.3.0 does not simulate.
        self.cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
        });
        self.settle();
    }

    fn click(&mut self, name: &'static str) {
        let bounds = self.cx.debug_bounds(name).expect(name);
        self.cx.simulate_click(bounds.center(), Modifiers::none());
        self.settle();
    }

    fn settle(&mut self) {
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn pass(&mut self, time: Duration) {
        self.cx.executor().advance_clock(time);
        self.settle();
    }

    fn shows(&mut self, name: &'static str) -> bool {
        self.settle();
        self.cx.debug_bounds(name).is_some()
    }

    fn snapshot(&mut self) -> Snapshot {
        self.store
            .read_with(self.cx, |store, _| store.snapshot().clone())
    }

    fn limit(&mut self) -> u8 {
        self.snapshot().charge_limit.current.percent()
    }
}

fn level(percent: u8) -> ChargeLevel {
    ChargeLevel::new(percent).unwrap()
}

#[gpui::test]
fn ui_002_and_003_navigation_keeps_the_simulated_badge(cx: &mut TestAppContext) {
    let mut ui = Ui::at_80(cx);
    assert!(ui.shows("Simulated hardware"));
    assert!(!ui.shows("Charge limit 60%"));

    ui.keys("ctrl-2");
    assert!(ui.shows("Charge limit 60%"));
    assert!(ui.shows("Simulated hardware"));

    ui.click("Overview");
    assert!(!ui.shows("Charge limit 60%"));
    ui.click("Battery");
    assert!(ui.shows("Charge limit 60%"));
}

#[gpui::test]
fn sim_004_controls_are_hidden_until_requested(cx: &mut TestAppContext) {
    let mut ui = Ui::at_80(cx);
    assert!(!ui.shows("Drop limit"));
    ui.keys("ctrl-j");
    assert!(ui.shows("Drop limit"));
    ui.click("Simulator");
    assert!(!ui.shows("Drop limit"));
}

#[gpui::test]
fn acceptance_1_and_6_change_the_limit_by_keyboard(cx: &mut TestAppContext) {
    let mut ui = Ui::at_80(cx);
    ui.keys("ctrl-2");
    ui.activate(SEGMENT_60);
    assert_eq!(ui.limit(), 80, "not applied before confirmation");
    ui.pass(WRITE_TIME);
    assert_eq!(ui.limit(), 60);
}

#[gpui::test]
fn acceptance_2_and_6_failure_and_retry_by_keyboard(cx: &mut TestAppContext) {
    const ERROR: &str = "Could not set the limit to 60%: the hardware rejected the change";
    let mut ui = Ui::at_80(cx);
    ui.keys("ctrl-2 ctrl-j");
    ui.activate(FAIL_NEXT_WRITE);
    ui.activate(SEGMENT_60);
    ui.pass(WRITE_TIME);
    assert_eq!(ui.limit(), 80);
    assert!(ui.shows(ERROR));

    // The message and its button come before the segments.
    ui.activate(4);
    ui.pass(WRITE_TIME);
    assert_eq!(ui.limit(), 60);
    assert!(!ui.shows(ERROR));

    // Retry had focus and is gone; shortcuts must still work.
    ui.keys("ctrl-1");
    assert!(!ui.shows("Charge limit 60%"));
}

#[gpui::test]
fn acceptance_3_and_6_travel_charge_by_keyboard(cx: &mut TestAppContext) {
    let mut ui = Ui::at_80(cx);
    ui.keys("ctrl-2 ctrl-j");
    ui.activate(SPEED_FAST);
    ui.activate(FULL_CHARGE);
    ui.pass(WRITE_TIME);
    for _ in 0..90 {
        ui.pass(Duration::from_secs(1));
    }
    assert_eq!(ui.snapshot().battery.status, ChargeStatus::Full);

    ui.activate(ADAPTER);
    ui.pass(WRITE_TIME);
    assert_eq!(ui.snapshot().policy, PolicyState::Limited);
    assert_eq!(ui.limit(), 80);
}

#[gpui::test]
fn bat_005_controls_ignore_input_while_pending(cx: &mut TestAppContext) {
    let mut ui = Ui::at_80(cx);
    ui.keys("ctrl-2");
    ui.click("Charge limit 60%");
    ui.click("Charge limit 40%");
    ui.pass(WRITE_TIME);
    ui.pass(WRITE_TIME);
    assert_eq!(ui.limit(), 60);
}

#[gpui::test]
fn bat_010_failed_restore_offers_retry(cx: &mut TestAppContext) {
    const ERROR: &str = "Could not restore the 80% limit: the hardware rejected the change";
    let mut ui = Ui::at_80(cx);
    ui.keys("ctrl-2");
    ui.click("Full charge");
    ui.pass(WRITE_TIME);
    ui.store.clone().update(ui.cx, |store, cx| {
        store.control_simulator(SimCommand::FailNextWrite(true), cx);
        store.control_simulator(SimCommand::SetAc(false), cx);
    });
    ui.settle();
    ui.pass(WRITE_TIME);
    assert!(ui.shows(ERROR));
    ui.click("Retry");
    ui.pass(WRITE_TIME);
    assert!(!ui.shows(ERROR));
    assert_eq!(ui.limit(), 80);
}

#[gpui::test]
fn bat_012_full_charge_is_unavailable_without_a_limit(cx: &mut TestAppContext) {
    let mut ui = Ui::open(Simulator::new(80, ChargeLevel::FULL, true), cx);
    ui.keys("ctrl-2");
    ui.click("Full charge");
    ui.pass(WRITE_TIME);
    assert_eq!(ui.snapshot().policy, PolicyState::Limited);
}

#[gpui::test]
fn ui_006_everything_fits_at_the_minimum_size(cx: &mut TestAppContext) {
    let mut ui = Ui::at_80(cx);
    ui.keys("ctrl-2 ctrl-j");
    ui.cx.simulate_resize(size(px(480.), px(480.)));
    ui.settle();
    for name in ["Simulated hardware", "Charge limit 100%", "Drop limit"] {
        let bounds = ui.cx.debug_bounds(name).expect(name);
        assert!(bounds.right() <= px(480.), "{name} is cut off: {bounds:?}");
    }
    let last_control = ui.cx.debug_bounds("Drop limit").unwrap();
    assert!(last_control.bottom() <= px(480.));
}

#[gpui::test]
fn perf_011_visibility_reaches_the_backend(cx: &mut TestAppContext) {
    let mut ui = Ui::open(Simulator::new(64, level(80), false), cx);
    ui.cx.simulate_visibility_change(WindowVisibility::Hidden);
    ui.settle();
    let before = ui.snapshot().revision;
    ui.pass(Duration::from_secs(3600));
    assert_eq!(ui.snapshot().revision, before);
    ui.cx.simulate_visibility_change(WindowVisibility::Visible);
    ui.settle();
    assert!(ui.snapshot().battery.percent < 64);
}

#[gpui::test]
fn stopped_backend_is_reported(cx: &mut TestAppContext) {
    let mut ui = Ui::at_80(cx);
    assert!(!ui.shows("Backend unavailable"));
    ui.store
        .clone()
        .update(ui.cx, |store, _| store.stop_backend());
    assert!(ui.shows("Backend unavailable"));
}
