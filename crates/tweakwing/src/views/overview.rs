use gpui::{Context, Entity, IntoElement, Render, Subscription, Window, div, prelude::*, px};
use tweakwing_core::Feature;

use crate::{
    components::{MetricValue, ProgressBar, Section, SettingRow},
    present,
    store::HardwareStore,
};

pub struct Overview {
    store: Entity<HardwareStore>,
    _observe_store: Subscription,
}

impl Overview {
    pub fn new(store: Entity<HardwareStore>, cx: &mut Context<Self>) -> Self {
        let observe_store = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            _observe_store: observe_store,
        }
    }
}

impl Render for Overview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.store.read(cx).snapshot();
        let battery = &snapshot.battery;
        let limit = snapshot.charge_limit.current;
        let (status, tone) = present::status(snapshot);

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
            .child(
                Section::new("Power")
                    .child(
                        SettingRow::new("Power source")
                            .value(present::power_source(snapshot.power_source)),
                    )
                    .child(SettingRow::new("Battery power").value(present::power(battery)))
                    .child(
                        SettingRow::new(present::feature(Feature::ChargeLimit))
                            .value(limit.to_string()),
                    )
                    .child(
                        SettingRow::new("Full charge")
                            .value(present::full_charge(&snapshot.policy)),
                    ),
            )
            .child(Section::new("Not supported on this device").children(
                present::unsupported(snapshot).map(|(name, reason)| {
                    SettingRow::new(name)
                        .description(reason)
                        .value("Unsupported")
                }),
            ))
    }
}
