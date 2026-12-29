use gpui::{
    App, Context, Entity, FocusHandle, Focusable, IntoElement, KeyBinding, Render, Role,
    Subscription, Window, actions, div, prelude::*, px,
};

use super::{battery::Battery, overview::Overview, simulator::SimulatorPanel};
use crate::{
    components::{Badge, Button, InlineMessage, NavigationItem, Tone},
    store::HardwareStore,
    theme::ActiveTheme,
};

actions!(
    twing,
    [
        ShowOverview,
        ShowBattery,
        ToggleSimulator,
        FocusNext,
        FocusPrevious,
        Quit
    ]
);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-1", ShowOverview, None),
        KeyBinding::new("ctrl-2", ShowBattery, None),
        KeyBinding::new("ctrl-j", ToggleSimulator, None),
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
        KeyBinding::new("ctrl-q", Quit, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
}

/// Below this width the sidebar shows icons only.
const COMPACT_WIDTH: f32 = 640.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Overview,
    Battery,
}

impl Screen {
    const ALL: [Self; 2] = [Self::Overview, Self::Battery];

    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Battery => "Battery",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Overview => "icons/overview.svg",
            Self::Battery => "icons/battery.svg",
        }
    }
}

/// The window's root view: navigation, status and the current screen.
pub struct Shell {
    screen: Screen,
    simulator_open: bool,
    store: Entity<HardwareStore>,
    overview: Entity<Overview>,
    battery: Entity<Battery>,
    simulator: Entity<SimulatorPanel>,
    focus_handle: FocusHandle,
    _subscriptions: [Subscription; 2],
}

impl Shell {
    pub fn new(store: Entity<HardwareStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let visibility = cx.observe_window_visibility(window, {
            let store = store.clone();
            move |_, visibility, _, cx| {
                store.update(cx, |store, cx| {
                    store.set_visible(visibility.is_visible(), cx);
                });
            }
        });
        // A focused control can disappear, such as Retry after it succeeds.
        // Without focus, key bindings would no longer reach the shell.
        let focus_lost = cx.on_focus_lost(window, |shell, window, cx| {
            shell.focus_handle.focus(window, cx);
        });

        Self {
            screen: Screen::Overview,
            simulator_open: false,
            overview: cx.new(|cx| Overview::new(store.clone(), cx)),
            battery: cx.new(|cx| Battery::new(store.clone(), cx)),
            simulator: cx.new(|cx| SimulatorPanel::new(store.clone(), cx)),
            store,
            focus_handle,
            _subscriptions: [visibility, focus_lost],
        }
    }

    #[cfg(test)]
    pub fn store(&self) -> Entity<HardwareStore> {
        self.store.clone()
    }

    fn show(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if self.screen != screen {
            self.screen = screen;
            cx.notify();
        }
    }

    fn toggle_simulator(&mut self, cx: &mut Context<Self>) {
        if self.store.read(cx).simulator().is_none() {
            return;
        }
        self.simulator_open = !self.simulator_open;
        cx.notify();
    }

    fn sidebar(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let items = Screen::ALL.map(|screen| {
            NavigationItem::new(
                screen.title(),
                screen.icon(),
                self.screen == screen,
                cx.listener(move |shell, _, _, cx| shell.show(screen, cx)),
            )
            .compact(compact)
        });
        let theme = cx.theme();
        div()
            .id("sidebar")
            .role(Role::TabList)
            .aria_label("Screens")
            .flex_none()
            .w(px(if compact { 50. } else { 200. }))
            .h_full()
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.bg_surface)
            .children(items)
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = self.screen.title();
        let simulated = self.store.read(cx).simulator().is_some();
        div()
            .flex_none()
            .min_h(px(44.))
            .px(px(16.))
            .py(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title)
                    .flex_1()
                    .child(title),
            )
            .when(simulated, |header| {
                header
                    .child(Badge::new("Simulated hardware", Tone::Warn))
                    .child(
                        Button::new("Simulator")
                            .on_click(cx.listener(|shell, _, _, cx| shell.toggle_simulator(cx))),
                    )
            })
    }
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reading the store while drawing also makes its `notify` redraw the window.
        let connected = self.store.read(cx).is_connected();
        let compact = window.viewport_size().width < px(COMPACT_WIDTH);
        let sidebar = self.sidebar(compact, cx);
        let header = self.header(cx);
        let screen = match self.screen {
            Screen::Overview => self.overview.clone().into_any_element(),
            Screen::Battery => self.battery.clone().into_any_element(),
        };
        let theme = cx.theme();

        div()
            .id("shell")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|shell, _: &ShowOverview, _, cx| {
                shell.show(Screen::Overview, cx);
            }))
            .on_action(cx.listener(|shell, _: &ShowBattery, _, cx| {
                shell.show(Screen::Battery, cx);
            }))
            .on_action(cx.listener(|shell, _: &ToggleSimulator, _, cx| {
                shell.toggle_simulator(cx);
            }))
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
            .size_full()
            .flex()
            .bg(theme.bg_app)
            .text_color(theme.text_primary)
            .text_size(px(13.))
            .line_height(px(20.))
            .font_family(theme.font_family.clone())
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(header)
                    .child(
                        div()
                            .id(self.screen.title())
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .p(px(16.))
                            .child(
                                div()
                                    .max_w(px(720.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(16.))
                                    .when(!connected, |el| {
                                        el.child(InlineMessage::new(
                                            "Backend unavailable",
                                            Tone::Error,
                                        ))
                                    })
                                    .child(screen),
                            ),
                    )
                    .when(self.simulator_open, |el| el.child(self.simulator.clone())),
            )
    }
}
