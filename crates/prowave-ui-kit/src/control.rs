//! The controls. Each one is drawn from the values it is given and keeps none of them: it tells
//! its owner what the user did, and the owner changes its own state and renders again.
//!
//! A value control (knob, fader, slider, drag value) reports an [`Edit`] gesture, so that the
//! owner can make one undo step of it. A button, a toggle or a slot reports one event per
//! activation, which is a whole gesture by itself.
//!
//! All of them can be reached with Tab and worked from the keyboard. A mouse press never takes
//! the keyboard focus from where it is, so that the program's keys (Space above all) keep
//! working after a click.

pub(crate) mod button;
pub(crate) mod drag_value;
pub(crate) mod fader;
mod gesture;
pub(crate) mod knob;
pub(crate) mod meter;
pub(crate) mod node;
pub(crate) mod pad;
pub(crate) mod slot;
pub(crate) mod splitter;
mod typing;

pub use gesture::Grow;

use std::rc::Rc;

use gpui::{
    anchored, deferred, div, relative, Anchor, App, Div, FocusHandle, ParentElement, Rgba,
    SharedString, Styled, Window,
};

use crate::{dp, DpStyled, Theme};

/// What a value control tells its owner while the user changes its value.
///
/// A gesture is `Begin`, one or more `Change`, then `End`. A press that changes nothing reports
/// nothing. `End` always follows `Begin`, also when the control disappears during a drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    /// A gesture starts: the value the owner has now is the one an undo goes back to.
    Begin,
    /// The new value.
    Change(f32),
    /// The gesture is over and the last `Change` stands.
    End,
}

/// The owner's handler of a value control.
pub(crate) type OnEdit = Rc<dyn Fn(&Edit, &mut Window, &mut App)>;

/// How a control's value is laid along its travel, from 0 (its start) to 1.
#[derive(Clone)]
pub struct Taper(Curve);

#[derive(Clone)]
enum Curve {
    Linear {
        min: f32,
        max: f32,
    },
    Mapped {
        to_fraction: Rc<dyn Fn(f32) -> f32>,
        to_value: Rc<dyn Fn(f32) -> f32>,
    },
}

impl Taper {
    /// Even steps from `min` to `max`.
    pub fn linear(min: f32, max: f32) -> Self {
        Self(Curve::Linear { min, max })
    }

    /// A law of its own, such as a fader's in dB. `to_value` is the inverse of `to_fraction`.
    pub fn mapped(
        to_fraction: impl Fn(f32) -> f32 + 'static,
        to_value: impl Fn(f32) -> f32 + 'static,
    ) -> Self {
        Self(Curve::Mapped {
            to_fraction: Rc::new(to_fraction),
            to_value: Rc::new(to_value),
        })
    }

    /// Where `value` is along the travel, within 0 and 1.
    pub fn fraction(&self, value: f32) -> f32 {
        let fraction = match &self.0 {
            Curve::Linear { min, max } => (value - min) / (max - min),
            Curve::Mapped { to_fraction, .. } => to_fraction(value),
        };
        // A level of silence or a value that is not a number sits at the start.
        if fraction.is_nan() {
            0.0
        } else {
            fraction.clamp(0.0, 1.0)
        }
    }

    /// The value at `fraction` of the travel.
    pub fn value(&self, fraction: f32) -> f32 {
        let fraction = fraction.clamp(0.0, 1.0);
        match &self.0 {
            Curve::Linear { min, max } => min + (max - min) * fraction,
            Curve::Mapped { to_value, .. } => to_value(fraction),
        }
    }

    /// The least and the greatest value.
    pub fn range(&self) -> (f32, f32) {
        let (a, b) = (self.value(0.0), self.value(1.0));
        (a.min(b), a.max(b))
    }
}

/// Draws a control as if the pointer or the keyboard were on it, for the state gallery. The
/// program never asks for it: the real states come from GPUI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preview {
    #[default]
    Live,
    Hover,
    Pressed,
    Focused,
    /// A value control during a drag, with its value shown above it.
    Dragging,
}

/// `over` laid on `base` with `amount` (0 to 1) of its colour.
pub(crate) fn mix(base: Rgba, over: Rgba, amount: f32) -> Rgba {
    let blend = |a: f32, b: f32| a + (b - a) * amount;
    Rgba {
        r: blend(base.r, over.r),
        g: blend(base.g, over.g),
        b: blend(base.b, over.b),
        a: base.a,
    }
}

/// The face of a control under the pointer.
pub(crate) fn hovered(base: Rgba) -> Rgba {
    mix(base, crate::hex(0xffffff), 0.09)
}

/// The face of a control being pressed.
pub(crate) fn pressed(base: Rgba) -> Rgba {
    mix(base, crate::hex(0x000000), 0.28)
}

/// The ring round the control that has the keyboard focus, drawn over it so that nothing moves
/// when it appears. It follows corners of `radius` points.
pub(crate) fn focus_ring(color: Rgba, radius: f32) -> Div {
    div()
        .absolute()
        .top(dp(-1.5))
        .left(dp(-1.5))
        .right(dp(-1.5))
        .bottom(dp(-1.5))
        .rounded(dp(radius + 1.5))
        .border_dp(1.5)
        .border_color(color)
}

/// Whether to draw that ring: the focus is shown to those who got there with the keyboard.
pub(crate) fn shows_focus(handle: &FocusHandle, window: &Window) -> bool {
    handle.is_focused(window) && window.last_input_was_keyboard()
}

/// The value of a control, floating above it while it is dragged.
pub(crate) fn readout(text: SharedString, theme: &Theme) -> Div {
    let label = div()
        .px(dp(6.0))
        .py(dp(3.0))
        .rounded(dp(4.0))
        .bg(theme.drag_label)
        .text_color(theme.text)
        .text_size(dp(11.0))
        .line_height(dp(14.0))
        .whitespace_nowrap()
        .child(text);
    let floating = anchored()
        .anchor(Anchor::BottomCenter)
        .snap_to_window()
        .child(label);
    div()
        .absolute()
        .top(dp(-4.0))
        .left(relative(0.5))
        .child(deferred(floating).with_priority(1))
}

/// The pixels in one point, at the window's scale.
pub(crate) fn point_of(window: &Window) -> f32 {
    f32::from(window.rem_size()) / 16.0
}
