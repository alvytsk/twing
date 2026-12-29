use gpui::{Context, Entity, IntoElement, Render, Subscription, Window, div, prelude::*, px};
use twing_core::{ChargeLevel, Feature};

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
        let limit = snapshot.limit().filter(|limit| !limit.is_full());
        let (status, tone) = present::status(snapshot);
        let unsupported: Vec<_> = present::unsupported(snapshot).collect();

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
                        present::percent(battery),
                        status,
                        tone,
                    ))
                    .children(battery.percent.map(|percent| {
                        ProgressBar::new("Battery level", percent, tone)
                            .marker(limit.map(ChargeLevel::percent))
                    })),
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
                            .value(present::limit(snapshot)),
                    )
                    .child(
                        SettingRow::new("Full charge").value(
                            snapshot.policy().map_or_else(
                                || present::NOT_AVAILABLE.into(),
                                present::full_charge,
                            ),
                        ),
                    ),
            )
            .when(!unsupported.is_empty(), |el| {
                el.child(Section::new("Not supported on this device").children(
                    unsupported.into_iter().map(|(name, reason)| {
                        SettingRow::new(name)
                            .description(reason)
                            .value("Unsupported")
                    }),
                ))
            })
    }
}
