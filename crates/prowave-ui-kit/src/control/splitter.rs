//! The divider between two panes: dragged, or moved with the arrow keys, between the least and
//! greatest size its owner allows. It reports an [`Edit`] gesture like the value controls, and a
//! double click goes back to the default size.

use std::rc::Rc;

use gpui::{
    div, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window,
};

use super::gesture::{self, Drive, Motion};
use super::{shows_focus, Edit, Grow, OnEdit, Taper};
use crate::{dp, Theme};

/// How far the pointer takes the divider from, before its line, in points.
const HIT: f32 = 6.0;

/// The line between a pane and what follows it. Put it after the first of the two and before the
/// second: it takes the pointer on a strip reaching back over the first.
#[derive(IntoElement)]
pub struct Splitter {
    id: ElementId,
    value: f32,
    min: f32,
    max: f32,
    grows: Grow,
    default: Option<f32>,
    label: SharedString,
    on_edit: Option<OnEdit>,
}

impl Splitter {
    /// A divider whose pane is `value` points across, within `min` and `max`, and grows as the
    /// divider moves `grows`. [`Grow::Left`] and [`Grow::Right`] make an upright line.
    pub fn new(id: impl Into<ElementId>, value: f32, min: f32, max: f32, grows: Grow) -> Self {
        Self {
            id: id.into(),
            value,
            min,
            // A window too small for both panes leaves the divider where the least is.
            max: max.max(min),
            grows,
            default: None,
            label: SharedString::default(),
            on_edit: None,
        }
    }

    pub fn default_value(mut self, points: f32) -> Self {
        self.default = Some(points);
        self
    }

    /// Its name for screen readers.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn on_edit(mut self, on_edit: impl Fn(&Edit, &mut Window, &mut App) + 'static) -> Self {
        self.on_edit = Some(Rc::new(on_edit));
        self
    }
}

impl RenderOnce for Splitter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let state = gesture::state(self.id.clone(), window, cx);
        let grabbed = state.read(cx).grabbed();
        let focused = shows_focus(state.read(cx).focus(), window);
        let sideways = self.grows.sideways();
        let selector = self.id.clone();
        let mut handle = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .size_full()
            .role(Role::Splitter)
            .aria_label(self.label)
            .aria_numeric_value(f64::from(self.value))
            .aria_min_numeric_value(f64::from(self.min))
            .aria_max_numeric_value(f64::from(self.max));
        if grabbed || focused {
            handle = handle.bg(gpui::Rgba {
                a: 0.45,
                ..theme.focus_line
            });
        }
        let drive = Drive {
            value: self.value.clamp(self.min, self.max),
            taper: Taper::linear(self.min, self.max),
            motion: Motion::Split { grows: self.grows },
            default: self.default,
            step: None,
            wheel: false,
            disabled: false,
            on_edit: self.on_edit,
            reset: None,
            click: None,
        };
        let mut hit = div()
            .absolute()
            .child(gesture::drive(handle, &state, drive, cx));
        hit = if sideways {
            hit.top_0().bottom_0().right_0().w(dp(HIT))
        } else {
            hit.left_0().right_0().bottom_0().h(dp(HIT))
        };
        let line = div().relative().flex_shrink_0().bg(theme.split).child(hit);
        if sideways {
            line.w(dp(1.0)).h_full()
        } else {
            line.h(dp(1.0)).w_full()
        }
    }
}
