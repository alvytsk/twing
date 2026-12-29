//! Reusable presentation components. They hold no hardware state.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, IntoElement, RenderOnce, Role, SharedString,
    Stateful, Toggled, Window, div, prelude::*, px, relative, svg,
};

use crate::theme::ActiveTheme;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type ToggleHandler = Box<dyn Fn(bool, &mut Window, &mut App)>;
type SelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A focusable control. Disabled controls keep their tab stop so that keyboard
/// focus is not lost while an operation is pending.
fn control(id: impl Into<ElementId>, name: SharedString, role: Role, cx: &App) -> Stateful<Div> {
    let accent = cx.theme().accent;
    let selector = name.clone();
    div()
        .id(id)
        .role(role)
        .aria_label(name)
        .debug_selector(move || selector.to_string())
        .focusable()
        .tab_stop(true)
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(move |style| style.border_color(accent))
}

#[derive(IntoElement)]
pub struct Button {
    label: SharedString,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            disabled: false,
            on_click: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (hover, pressed) = (theme.border, theme.bg_surface);
        control(self.label.clone(), self.label.clone(), Role::Button, cx)
            .flex_none()
            .h(px(28.))
            .px(px(12.))
            .flex()
            .items_center()
            .rounded(px(4.))
            .bg(theme.bg_elevated)
            .when(self.disabled, |el| {
                el.text_color(theme.text_secondary)
                    .aria_description("Unavailable")
            })
            .when(!self.disabled, |el| {
                el.cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .active(move |style| style.bg(pressed))
                    .when_some(self.on_click, |el, handler| el.on_click(handler))
            })
            .child(self.label)
    }
}

#[derive(IntoElement)]
pub struct Switch {
    label: SharedString,
    on: bool,
    disabled: bool,
    on_toggle: Option<ToggleHandler>,
}

impl Switch {
    pub fn new(label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            label: label.into(),
            on,
            disabled: false,
            on_toggle: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let on = self.on;
        control(self.label.clone(), self.label, Role::Switch, cx)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .flex_none()
            .w(px(36.))
            .h(px(20.))
            .p(px(2.))
            .flex()
            .items_center()
            .rounded_full()
            .bg(if on { theme.accent } else { theme.border })
            // Keeps the focus ring visible on the accent background.
            .focus_visible({
                let ring = theme.text_primary;
                move |style| style.border_color(ring)
            })
            .when(on, |el| el.justify_end())
            .when(self.disabled, |el| {
                el.opacity(0.5).aria_description("Unavailable")
            })
            .when(!self.disabled, |el| {
                el.cursor_pointer()
                    .when_some(self.on_toggle, |el, handler| {
                        el.on_click(move |_, window, cx| handler(!on, window, cx))
                    })
            })
            .child(div().size(px(14.)).rounded_full().bg(theme.text_primary))
    }
}

/// A row of exclusive choices. Each segment is its own tab stop: arrow keys do
/// not select, because a selection may write to hardware.
#[derive(IntoElement)]
pub struct SegmentedControl {
    label: SharedString,
    segments: Vec<SharedString>,
    selected: Option<usize>,
    pending: Option<usize>,
    disabled: bool,
    on_select: Option<SelectHandler>,
}

impl SegmentedControl {
    pub fn new(
        label: impl Into<SharedString>,
        segments: impl IntoIterator<Item = SharedString>,
        selected: Option<usize>,
    ) -> Self {
        Self {
            label: label.into(),
            segments: segments.into_iter().collect(),
            selected,
            pending: None,
            disabled: false,
            on_select: None,
        }
    }

    pub fn pending(mut self, pending: Option<usize>) -> Self {
        self.pending = pending;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SegmentedControl {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let segments = self.segments.iter().enumerate().map(|(index, text)| {
            let selected = self.selected == Some(index);
            let pending = self.pending == Some(index);
            let name = SharedString::from(format!("{} {text}", self.label));
            let hover = theme.bg_elevated;
            control(("segment", index), name, Role::RadioButton, cx)
                .aria_toggled(if selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .h(px(26.))
                .min_w(px(44.))
                .px(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .text_color(theme.text_secondary)
                .when(selected, |el| {
                    el.bg(theme.border).text_color(theme.text_primary)
                })
                .when(pending, |el| {
                    el.border_color(theme.warn)
                        .text_color(theme.warn)
                        .aria_description("Applying")
                })
                .when(self.disabled && !pending, |el| {
                    el.aria_description("Unavailable")
                        .when(!selected, |el| el.opacity(0.5))
                })
                .when(!self.disabled && !selected, |el| {
                    el.cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .when_some(self.on_select.clone(), |el, handler| {
                            el.on_click(move |_, window, cx| handler(index, window, cx))
                        })
                })
                .child(text.clone())
        });
        div()
            .id(self.label.clone())
            .role(Role::RadioGroup)
            .aria_label(self.label.clone())
            .flex_none()
            .flex()
            .flex_wrap()
            .gap(px(2.))
            .p(px(2.))
            .rounded(px(6.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.bg_surface)
            .children(segments)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Ok,
    Warn,
    Error,
}

impl Tone {
    pub fn color(self, cx: &App) -> Hsla {
        let theme = cx.theme();
        match self {
            Self::Neutral => theme.text_secondary,
            Self::Ok => theme.ok,
            Self::Warn => theme.warn,
            Self::Error => theme.error,
        }
    }
}

#[derive(IntoElement)]
pub struct Badge {
    text: SharedString,
    tone: Tone,
}

impl Badge {
    pub fn new(text: impl Into<SharedString>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
        }
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.tone.color(cx);
        let selector = self.text.clone();
        div()
            .id(self.text.clone())
            .role(Role::Status)
            .aria_label(self.text.clone())
            .debug_selector(move || selector.to_string())
            .flex_none()
            .px(px(8.))
            .py(px(2.))
            .rounded(px(4.))
            .border_1()
            .border_color(color.opacity(0.5))
            .text_size(px(12.))
            .text_color(color)
            .child(self.text)
    }
}

/// A battery bar with a marker at the charge limit.
#[derive(IntoElement)]
pub struct ProgressBar {
    label: SharedString,
    percent: u8,
    marker: Option<u8>,
    tone: Tone,
}

impl ProgressBar {
    pub fn new(label: impl Into<SharedString>, percent: u8, tone: Tone) -> Self {
        Self {
            label: label.into(),
            percent: percent.min(100),
            marker: None,
            tone,
        }
    }

    pub fn marker(mut self, percent: Option<u8>) -> Self {
        self.marker = percent;
        self
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let fraction = |percent: u8| relative(f32::from(percent) / 100.);
        let selector = self.label.clone();
        div()
            .id(self.label.clone())
            .role(Role::Meter)
            .aria_label(self.label)
            .debug_selector(move || selector.to_string())
            .aria_numeric_value(self.percent.into())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(100.)
            .relative()
            .w_full()
            .h(px(8.))
            .rounded(px(4.))
            .bg(theme.border)
            .child(
                div()
                    .h_full()
                    .w(fraction(self.percent))
                    .rounded(px(4.))
                    .bg(self.tone.color(cx)),
            )
            .when_some(self.marker, |el, percent| {
                el.child(
                    div()
                        .absolute()
                        .top(px(-3.))
                        .left(fraction(percent))
                        .w(px(2.))
                        .h(px(14.))
                        .bg(theme.text_primary),
                )
            })
    }
}

/// The key number of a screen.
#[derive(IntoElement)]
pub struct MetricValue {
    label: SharedString,
    value: SharedString,
    detail: SharedString,
    tone: Tone,
}

impl MetricValue {
    pub fn new(
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        tone: Tone,
    ) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            detail: detail.into(),
            tone,
        }
    }
}

impl RenderOnce for MetricValue {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .id(self.label.clone())
            .role(Role::Status)
            .aria_label(format!("{}: {}, {}", self.label, self.value, self.detail))
            .flex()
            .items_baseline()
            .gap(px(8.))
            .child(div().text_size(px(20.)).child(self.value))
            .child(div().text_color(self.tone.color(cx)).child(self.detail))
    }
}

/// One labelled row: a value, a control, or both.
#[derive(IntoElement)]
pub struct SettingRow {
    label: SharedString,
    description: Option<SharedString>,
    value: Option<SharedString>,
    control: Option<AnyElement>,
}

impl SettingRow {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            description: None,
            value: None,
            control: None,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }
}

impl RenderOnce for SettingRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let mut name = self.label.to_string();
        for part in [self.value.as_ref(), self.description.as_ref()]
            .into_iter()
            .flatten()
        {
            name.push_str(", ");
            name.push_str(part);
        }
        div()
            .id(self.label.clone())
            .role(Role::Group)
            .aria_label(name)
            .min_h(px(32.))
            .px(px(12.))
            .py(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .flex()
                    .flex_col()
                    .child(self.label)
                    .when_some(self.description, |el, description| {
                        el.child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.text_secondary)
                                .child(description),
                        )
                    }),
            )
            .when_some(self.value, |el, value| {
                el.child(div().text_color(theme.text_secondary).child(value))
            })
            .children(self.control)
    }
}

/// A titled group of rows.
#[derive(IntoElement)]
pub struct Section {
    title: SharedString,
    children: Vec<AnyElement>,
}

impl Section {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            children: Vec::new(),
        }
    }
}

impl ParentElement for Section {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Section {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .id(self.title.clone())
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(self.title.clone())
                    .text_size(px(12.))
                    .text_color(theme.text_secondary)
                    .child(self.title),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.bg_surface)
                    .children(self.children.into_iter().enumerate().map(|(index, child)| {
                        div()
                            .when(index > 0, |el| el.border_t_1().border_color(theme.border))
                            .child(child)
                    })),
            )
    }
}

/// A message next to the control it concerns, with an optional action.
#[derive(IntoElement)]
pub struct InlineMessage {
    text: SharedString,
    tone: Tone,
    action: Option<AnyElement>,
}

impl InlineMessage {
    pub fn new(text: impl Into<SharedString>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
            action: None,
        }
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for InlineMessage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.tone.color(cx);
        let selector = self.text.clone();
        div()
            .id(self.text.clone())
            .role(if self.tone == Tone::Error {
                Role::Alert
            } else {
                Role::Status
            })
            .aria_label(self.text.clone())
            .debug_selector(move || selector.to_string())
            .px(px(12.))
            .py(px(8.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .rounded(px(6.))
            .border_1()
            .border_color(color.opacity(0.5))
            .child(div().flex_1().text_color(color).child(self.text))
            .children(self.action)
    }
}

#[derive(IntoElement)]
pub struct NavigationItem {
    label: SharedString,
    icon: &'static str,
    selected: bool,
    compact: bool,
    on_click: ClickHandler,
}

impl NavigationItem {
    pub fn new(
        label: impl Into<SharedString>,
        icon: &'static str,
        selected: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon,
            selected,
            compact: false,
            on_click: Box::new(on_click),
        }
    }

    /// Shows the icon only.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
}

impl RenderOnce for NavigationItem {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let hover = theme.bg_elevated;
        let color = if self.selected {
            theme.text_primary
        } else {
            theme.text_secondary
        };
        control(self.label.clone(), self.label.clone(), Role::Tab, cx)
            .aria_selected(self.selected)
            .h(px(32.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(4.))
            .cursor_pointer()
            .text_color(color)
            .when(self.selected, |el| el.bg(theme.bg_elevated))
            .hover(move |style| style.bg(hover))
            .on_click(self.on_click)
            .child(
                svg()
                    .path(self.icon)
                    .size(px(16.))
                    .flex_none()
                    .text_color(color),
            )
            .when(!self.compact, |el| el.child(self.label))
    }
}
