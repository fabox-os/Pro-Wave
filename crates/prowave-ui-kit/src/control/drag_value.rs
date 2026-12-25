//! A figure changed by dragging it up or down: the LCD's tempo, the inspector's fields.

use std::rc::Rc;

use gpui::{
    div, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Rgba, Role,
    SharedString, StatefulInteractiveElement, Styled, Window,
};

use super::gesture::{self, Drive, Motion, OnReset};
use super::typing;
use super::{focus_ring, hovered, shows_focus, Edit, OnEdit, Preview, Taper};
use crate::{dp, Metrics, Theme};

type Format = Rc<dyn Fn(f32) -> SharedString>;

/// A value field: drag up or down, double click for the default.
#[derive(IntoElement)]
pub struct DragValue {
    id: ElementId,
    value: f32,
    min: f32,
    max: f32,
    per_point: f32,
    step: Option<f32>,
    default: Option<f32>,
    /// A law of its own and the points of drag that cross it, instead of an even one.
    taper: Option<(Taper, f32)>,
    wheel: bool,
    bare: bool,
    width: f32,
    height: Option<f32>,
    text_size: Option<f32>,
    ink: Option<Rgba>,
    disabled: bool,
    preview: Preview,
    label: SharedString,
    format: Option<Format>,
    on_edit: Option<OnEdit>,
    on_reset: Option<OnReset>,
    typed: bool,
}

impl DragValue {
    /// A value from `min` to `max` that a point of drag moves by `per_point`. Give `id` the
    /// identity of what `value` belongs to.
    pub fn new(id: impl Into<ElementId>, value: f32, min: f32, max: f32, per_point: f32) -> Self {
        Self {
            id: id.into(),
            value,
            min,
            max,
            per_point,
            step: None,
            default: None,
            taper: None,
            wheel: false,
            bare: false,
            width: 48.0,
            height: None,
            text_size: None,
            ink: None,
            disabled: false,
            preview: Preview::Live,
            label: SharedString::default(),
            format: None,
            on_edit: None,
            on_reset: None,
            typed: false,
        }
    }

    /// Changes are whole multiples of `step`.
    pub fn step(mut self, step: f32) -> Self {
        self.step = Some(step);
        self
    }

    /// Lays the value along `taper`, `travel` points of drag crossing all of it.
    pub fn taper(mut self, taper: Taper, travel: f32) -> Self {
        self.taper = Some((taper, travel));
        self
    }

    /// Lets the wheel change it. Leave it off where the field sits in something that scrolls.
    pub fn wheel(mut self) -> Self {
        self.wheel = true;
        self
    }

    pub fn default_value(mut self, value: f32) -> Self {
        self.default = Some(value);
        self
    }

    /// No dark box behind the figure, as in the LCD.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// Its width in points.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    /// Its height in points.
    pub fn height(mut self, points: f32) -> Self {
        self.height = Some(points);
        self
    }

    pub fn text_size(mut self, points: f32) -> Self {
        self.text_size = Some(points);
        self
    }

    pub fn ink(mut self, color: Rgba) -> Self {
        self.ink = Some(color);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    /// Its name for screen readers.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn format<T: Into<SharedString>>(mut self, format: impl Fn(f32) -> T + 'static) -> Self {
        self.format = Some(Rc::new(move |value| format(value).into()));
        self
    }

    /// Called on a double click and on Backspace, in place of going to a default value: to
    /// type a figure, say.
    pub fn on_reset(mut self, on_reset: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_reset = Some(Rc::new(on_reset));
        self
    }

    /// A click that is no drag, or Return, opens a field over it to type the figure. Return,
    /// Tab and a press elsewhere take it, Escape leaves the value.
    pub fn typed(mut self) -> Self {
        self.typed = true;
        self
    }

    pub fn on_edit(mut self, on_edit: impl Fn(&Edit, &mut Window, &mut App) + 'static) -> Self {
        self.on_edit = Some(Rc::new(on_edit));
        self
    }
}

impl RenderOnce for DragValue {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let m = *cx.global::<Metrics>();
        let typing = (self.typed && !self.disabled).then(|| typing::state(&self.id, window, cx));
        let field = typing
            .as_ref()
            .and_then(|t| typing::open_field(t, window, cx));
        if let Some(field) = field {
            return div()
                .flex_shrink_0()
                .w(dp(self.width))
                .h(dp(self.height.unwrap_or(m.slot_h + 2.0)))
                .flex()
                .items_center()
                .child(field)
                .into_any_element();
        }
        let click = typing.map(|state| {
            typing::opener(typing::Spec {
                state,
                id: self.id.clone(),
                value: self.value,
                min: self.min,
                max: self.max,
                step: self.step,
                on_edit: self.on_edit.clone(),
            })
        });
        let state = gesture::state(self.id.clone(), window, cx);
        let grabbed = state.read(cx).grabbed() || self.preview == Preview::Dragging;
        let focused = !self.disabled && shows_focus(state.read(cx).focus(), window)
            || self.preview == Preview::Focused;
        let text = match &self.format {
            Some(format) => format(self.value),
            None => format!("{}", self.value).into(),
        };
        let rest = (!self.bare).then_some(theme.field);
        let over = rest.map_or(
            Rgba {
                a: 0.1,
                ..crate::hex(0xffffff)
            },
            hovered,
        );
        let selector = self.id.clone();
        let mut control = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(dp(self.width))
            .h(dp(self.height.unwrap_or(m.slot_h + 2.0)))
            .rounded(dp(m.radius - 1.0))
            .whitespace_nowrap()
            .role(Role::SpinButton)
            .aria_label(self.label)
            .aria_value(text.clone())
            .aria_numeric_value(f64::from(self.value))
            .aria_min_numeric_value(f64::from(self.min))
            .aria_max_numeric_value(f64::from(self.max))
            .child(text)
            .children(focused.then(|| focus_ring(theme.focus_line, m.radius - 1.0)));
        if let Some(size) = self.text_size {
            control = control.text_size(dp(size)).line_height(dp(size * 1.2));
        }
        if let Some(ink) = self.ink {
            control = control.text_color(ink);
        }
        let shown = match self.preview {
            Preview::Hover => Some(over),
            _ if grabbed => Some(over),
            _ => rest,
        };
        if let Some(color) = shown {
            control = control.bg(color);
        }
        if self.disabled {
            control = control.opacity(0.4);
        } else {
            control = control.hover(move |style| style.bg(over));
        }
        let (taper, points) = self.taper.unwrap_or_else(|| {
            let points = (self.max - self.min) / self.per_point;
            (Taper::linear(self.min, self.max), points)
        });
        let drive = Drive {
            value: self.value,
            taper,
            motion: Motion::Vertical { points },
            default: self.default,
            step: self.step,
            wheel: self.wheel,
            disabled: self.disabled,
            on_edit: self.on_edit,
            reset: self.on_reset,
            click,
        };
        gesture::drive(control, &state, drive, cx).into_any_element()
    }
}
