use gpui::{
    AnyElement, Context, Entity, IntoElement, Render, Subscription, Window, div, prelude::*, px,
};
use tweakwing_core::{Command, Evidence, Feature, PolicyState};

use crate::{
    components::{
        Badge, Button, InlineMessage, MetricValue, ProgressBar, Section, SegmentedControl,
        SettingRow, Switch, Tone,
    },
    present,
    store::HardwareStore,
};

pub struct Battery {
    store: Entity<HardwareStore>,
    _observe_store: Subscription,
}

impl Battery {
    pub fn new(store: Entity<HardwareStore>, cx: &mut Context<Self>) -> Self {
        let observe_store = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            _observe_store: observe_store,
        }
    }

    fn limit_control(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let store = self.store.read(cx);
        let snapshot = store.snapshot();
        let current = snapshot.charge_limit.current;
        let pending = match store.pending().map(|pending| pending.command) {
            Some(Command::SetLimit(level)) => Some(level),
            _ => None,
        };
        let levels = snapshot.charge_limit.supported.clone();
        let description = match pending {
            Some(level) => format!("Applying {level}. The current limit is {current}."),
            None => "Charging stops at this level".into(),
        };
        let handle = self.store.clone();

        SettingRow::new("Stop charging at")
            .description(description)
            .control(
                SegmentedControl::new(
                    "Charge limit",
                    levels.iter().map(|level| level.to_string().into()),
                    present::level_index(snapshot, current),
                )
                .pending(pending.and_then(|level| present::level_index(snapshot, level)))
                .disabled(!store.can_submit())
                .on_select(move |index, _, cx| {
                    let command = Command::SetLimit(levels[index]);
                    handle.update(cx, |store, cx| store.submit(command, cx));
                }),
            )
    }

    fn full_charge_control(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let store = self.store.read(cx);
        let snapshot = store.snapshot();
        let active = matches!(snapshot.policy, PolicyState::TopUp { .. });
        let no_limit = snapshot.policy == PolicyState::Limited
            && snapshot.charge_limit.current.is_full()
            && store.can_submit();
        let description = match (&snapshot.policy, no_limit) {
            (_, true) => "Set a limit below 100% to use this".into(),
            (PolicyState::Limited, _) => {
                "For travel. The limit returns after you unplug the adapter.".into()
            }
            (policy, _) => present::full_charge(policy),
        };
        let handle = self.store.clone();

        SettingRow::new("Charge to 100% once")
            .description(description)
            .control(
                Switch::new("Full charge", active)
                    .disabled(!store.can_submit() || no_limit)
                    .on_toggle(move |on, _, cx| {
                        let command = if on {
                            Command::StartTopUp
                        } else {
                            Command::CancelTopUp
                        };
                        handle.update(cx, |store, cx| store.submit(command, cx));
                    }),
            )
    }

    /// The most relevant problem, at most one at a time.
    fn problem(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let store = self.store.read(cx);
        let handle = self.store.clone();
        let (text, command) = match (&store.snapshot().policy, store.failure()) {
            (PolicyState::RestoreFailed { target, error }, _) => (
                format!("Could not restore the {target} limit: {error}"),
                Some(Command::RetryRestore),
            ),
            (_, Some(failure)) => (present::failure(failure), None),
            _ => return None,
        };
        let retry = Button::new("Retry")
            .disabled(!store.can_submit())
            .on_click(move |_, _, cx| {
                handle.update(cx, |store, cx| match command {
                    Some(command) => store.submit(command, cx),
                    None => store.retry(cx),
                });
            });
        Some(
            InlineMessage::new(text, Tone::Error)
                .action(retry)
                .into_any_element(),
        )
    }
}

impl Render for Battery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.store.read(cx).snapshot();
        let battery = &snapshot.battery;
        let limit = snapshot.charge_limit.current;
        let (status, tone) = present::status(snapshot);
        let unverified = present::capability(snapshot, Feature::ChargeLimit)
            .is_some_and(|capability| capability.evidence == Evidence::Unverified);

        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(MetricValue::new(
                        "Battery",
                        format!("{}%", battery.percent),
                        status,
                        tone,
                    ))
                    .child(
                        ProgressBar::new("Battery level", battery.percent, tone)
                            .marker((!limit.is_full()).then_some(limit.percent())),
                    ),
            )
            .children(self.problem(cx))
            .child(
                Section::new("Charging")
                    .child(self.limit_control(cx))
                    .child(self.full_charge_control(cx))
                    .when(unverified, |section| {
                        section.child(
                            SettingRow::new("Charge limit support")
                                .description("Not yet confirmed on physical hardware")
                                .control(Badge::new("Unverified", Tone::Warn)),
                        )
                    }),
            )
            .child(
                Section::new("Health")
                    .child(SettingRow::new("Battery health").value(present::health(battery)))
                    .child(
                        SettingRow::new("Energy now")
                            .value(present::energy(battery.energy_now_mwh)),
                    )
                    .child(
                        SettingRow::new("Full capacity")
                            .value(present::energy(battery.energy_full_mwh)),
                    )
                    .child(
                        SettingRow::new("Design capacity")
                            .value(present::energy(battery.energy_design_mwh)),
                    )
                    .child(
                        SettingRow::new(present::feature(Feature::CycleCount))
                            .value(present::cycles(battery)),
                    )
                    .child(SettingRow::new("Battery power").value(present::power(battery))),
            )
    }
}
