//! A face drawn on a design grid, as the pedals and faceplates are: where a design point falls
//! in the face, the shapes their painters share, and the controls laid over the picture.

use gpui::{
    div, AnyElement, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, Window,
};
use prowave_document::i18n::tr;
use prowave_ui_kit::{dp, tooltip, Button, ButtonLook, Knob};

use super::super::face::Face;
use crate::shell::canvas::{Area, Canvas};

/// The design grid of a face: its top left and bottom right in design units, and how many
/// points a unit is.
#[derive(Clone, Copy)]
pub(super) struct Grid {
    pub s: f32,
    pub from: (f32, f32),
    pub to: (f32, f32),
}

impl Grid {
    /// The size of the face in points.
    pub fn size(&self) -> (f32, f32) {
        self.at(self.to.0, self.to.1)
    }

    pub fn x(&self, x: f32) -> f32 {
        (x - self.from.0) * self.s
    }

    pub fn y(&self, y: f32) -> f32 {
        (y - self.from.1) * self.s
    }

    pub fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x(x), self.y(y))
    }

    pub fn span(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Area {
        let (x, y) = self.at(x0, y0);
        Area::new(x, y, self.x(x1) - x, self.y(y1) - y)
    }
}

/// `rgb` at `a` of 255.
pub(super) fn tint(rgb: u32, a: u8) -> Rgba {
    crate::shell::canvas::alpha(prowave_ui_kit::hex(rgb), f32::from(a) / 255.0)
}

pub(super) fn disc(c: &mut Canvas, (x, y): (f32, f32), r: f32, color: Rgba) {
    c.round(Area::new(x - r, y - r, 2.0 * r, 2.0 * r), r, color);
}

/// Part of a circle, its angles in degrees clockwise from 3 o'clock.
pub(super) fn arc(
    c: &mut Canvas,
    (x, y): (f32, f32),
    r: f32,
    (from, to): (f32, f32),
    width: f32,
    color: Rgba,
) {
    let steps = 48;
    let points: Vec<(f32, f32)> = (0..=steps)
        .map(|k| {
            let a = (from + (to - from) * k as f32 / steps as f32).to_radians();
            (x + a.cos() * r, y + a.sin() * r)
        })
        .collect();
    c.line(&points, width, color);
}

/// The outline of `a` with corners of radius `r`, to fill with a gradient.
pub(super) fn rounded(a: Area, r: f32) -> Vec<(f32, f32)> {
    let r = r.min(a.w / 2.0).min(a.h / 2.0);
    let corners = [
        (a.right() - r, a.y + r, -90.0f32),
        (a.right() - r, a.bottom() - r, 0.0),
        (a.x + r, a.bottom() - r, 90.0),
        (a.x + r, a.y + r, 180.0),
    ];
    corners
        .iter()
        .flat_map(|&(x, y, start)| {
            (0..=8).map(move |k| {
                let a = (start + 90.0 * k as f32 / 8.0).to_radians();
                (x + a.cos() * r, y + a.sin() * r)
            })
        })
        .collect()
}

/// A line of text whose middle is at `x`, `y`.
pub(super) fn centred(c: &mut Canvas, (x, y): (f32, f32), size: f32, color: Rgba, text: &str) {
    let width = c.width_of(text, size);
    c.text(x - width / 2.0, y, size, color, text);
}

/// `child`, `w` by `h` points, with its middle at `x`, `y`.
pub(super) fn place((x, y): (f32, f32), (w, h): (f32, f32), child: impl IntoElement) -> gpui::Div {
    div()
        .absolute()
        .left(dp(x - w / 2.0))
        .top(dp(y - h / 2.0))
        .w(dp(w))
        .h(dp(h))
        .child(child)
}

/// A knob of `param`, `size` points across, with its middle at `at`.
pub(super) fn knob_at(knob: Knob, size: f32, at: (f32, f32)) -> AnyElement {
    place(at, (size, size), knob.size(size)).into_any_element()
}

/// The dot beside a control whose parameter has automation.
pub(super) fn dot(face: &Face, param: usize, at: (f32, f32), color: Rgba) -> Option<AnyElement> {
    face.values.automated(param).then(|| {
        let name = face.id(format!("auto{param}"));
        let selector = name.clone();
        place(at, (5.0, 5.0), {
            div()
                .id(name)
                .debug_selector(move || selector.to_string())
                .size_full()
                .rounded(dp(2.5))
                .bg(color)
                .tooltip(tooltip(tr("Automated")))
        })
        .into_any_element()
    })
}

/// A part of the picture that is clicked: nothing but its highlight under the pointer is drawn.
/// With `tip`, its `label` shows when the pointer rests on it.
pub(super) fn hit(
    face: &Face,
    what: impl std::fmt::Display,
    a: Area,
    label: &str,
    tip: bool,
    run: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> gpui::Div {
    let mut button = Button::new(face.id(what))
        .look(ButtonLook::Plain)
        .width(a.w)
        .height(a.h)
        .label(label.to_string())
        .on_click(move |window, cx| run(window, cx));
    if tip {
        button = button.tooltip(label.to_string());
    }
    div().absolute().left(dp(a.x)).top(dp(a.y)).child(button)
}
