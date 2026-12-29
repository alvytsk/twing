use gpui::{Context, Entity, IntoElement, Render, Role, Subscription, Window, div, prelude::*, px};
use twing_core::{ChargeLevel, PowerSource, SimCommand, Speed};

use crate::{
    components::{Button, SegmentedControl, Switch},
    store::HardwareStore,
    theme::ActiveTheme,
};

const EXTERNAL_LIMIT: Option<ChargeLevel> = ChargeLevel::new(70);

/// Development controls for the simulated laptop. Not a product feature.
pub struct SimulatorPanel {
    store: Entity<HardwareStore>,
    _observe_store: Subscription,
}

impl SimulatorPanel {
    pub fn new(store: Entity<HardwareStore>, cx: &mut Context<Self>) -> Self {
        let observe_store = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            _observe_store: observe_store,
        }
    }

    fn send(&self, command: SimCommand, cx: &mut Context<Self>) {
        self.store
            .update(cx, |store, cx| store.control_simulator(command, cx));
    }
}

impl Render for SimulatorPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        let on_ac = store.snapshot().power_source == Some(PowerSource::Ac);
        let status = store.simulator().unwrap_or_default();
        let offline = !store.is_connected();
        let theme = cx.theme();
        let this = cx.weak_entity();
        let toggle = |label: &'static str, on, command: fn(bool) -> SimCommand| {
            let this = this.clone();
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    Switch::new(label, on)
                        .disabled(offline)
                        .on_toggle(move |on, _, cx| {
                            this.update(cx, |panel, cx| panel.send(command(on), cx))
                                .ok();
                        }),
                )
                .child(label)
        };

        div()
            .id("simulator-panel")
            .role(Role::Group)
            .aria_label("Simulator controls")
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(12.))
            .border_t_1()
            .border_color(theme.warn.opacity(0.5))
            .bg(theme.bg_surface)
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.warn)
                    .child("Simulator controls"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(16.))
                    .child(toggle("Adapter connected", on_ac, SimCommand::SetAc))
                    .child(toggle(
                        "Fail next write",
                        status.fail_next_write,
                        SimCommand::FailNextWrite,
                    ))
                    .child(
                        SegmentedControl::new(
                            "Speed",
                            ["1×".into(), "60×".into()],
                            Some(match status.speed {
                                Speed::Realtime => 0,
                                Speed::Fast => 1,
                            }),
                        )
                        .disabled(offline)
                        .on_select({
                            let this = this.clone();
                            move |index, _, cx| {
                                let speed = if index == 0 {
                                    Speed::Realtime
                                } else {
                                    Speed::Fast
                                };
                                this.update(cx, |panel, cx| {
                                    panel.send(SimCommand::SetSpeed(speed), cx);
                                })
                                .ok();
                            }
                        }),
                    )
                    .children(EXTERNAL_LIMIT.map(|level| {
                        Button::new(format!("Set {level} externally"))
                            .disabled(offline)
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                panel.send(SimCommand::SetLimitExternally(level), cx);
                            }))
                    }))
                    .child(
                        Button::new("Drop limit")
                            .disabled(offline)
                            .on_click(cx.listener(|panel, _, _, cx| {
                                panel.send(SimCommand::DropLimit, cx);
                            })),
                    ),
            )
    }
}
