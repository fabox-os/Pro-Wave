//! The rotary knob: Logic's grey pan knob, and the small one beside a send.

use std::rc::Rc;

use gpui::{
    canvas, div, App, ElementId, HitboxBehavior, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Rgba, Role, SharedString, StatefulInteractiveElement, Styled, Window,
};

use super::gesture::{self, Drive, Motion, OnReset};
use super::{focus_ring, hovered, readout, shows_focus, Edit, OnEdit, Preview, Taper};
use crate::words::word;
use crate::{dp, Painter, Theme};

/// The pointer turns this far either side of 12 o'clock, in degrees.
const SWING: f32 = 135.0;
/// Points of drag across the whole travel unless the knob says otherwise: the egui app's knobs of
/// effect settings move 0.6 % of their range per point.
const TRAVEL: f32 = 1.0 / 0.006;

type Format = Rc<dyn Fn(f32) -> SharedString>;

#[derive(Clone, Copy, PartialEq)]
enum Face {
    /// A grey cap in a dark ring that lights from 12 o'clock to the value.
    Large,
    /// The small dot beside a send.
    Small,
    /// The ring of Stereo Pan under a pan knob: the arc from the left side of the image to the
    /// right one, around `pan`.
    Width { pan: f32 },
    /// A plug-in window's knob: a cap inside an arc of `accent` that lights up to the value.
    Arc {
        accent: Rgba,
        pointer: Option<Rgba>,
        /// The cap's colours from top to bottom, when not the theme's.
        cap: Option<(Rgba, Rgba)>,
    },
}

/// A rotary knob, turned by dragging up and down.
#[derive(IntoElement)]
pub struct Knob {
    id: ElementId,
    value: f32,
    taper: Taper,
    face: Face,
    size: f32,
    travel: f32,
    default: Option<f32>,
    step: Option<f32>,
    wheel: bool,
    bipolar: bool,
    disabled: bool,
    preview: Preview,
    label: SharedString,
    tooltip: Option<SharedString>,
    format: Option<Format>,
    on_edit: Option<OnEdit>,
    on_reset: Option<OnReset>,
}

impl Knob {
    /// A knob over `taper`. Give `id` the identity of what `value` belongs to: a gesture under
    /// way stays with the id.
    pub fn new(id: impl Into<ElementId>, value: f32, taper: Taper) -> Self {
        Self {
            id: id.into(),
            value,
            taper,
            face: Face::Large,
            size: 30.0,
            travel: TRAVEL,
            default: None,
            step: None,
            wheel: false,
            bipolar: false,
            disabled: false,
            preview: Preview::Live,
            label: SharedString::default(),
            tooltip: None,
            format: None,
            on_edit: None,
            on_reset: None,
        }
    }

    /// A pan knob: -1 (left) to 1 (right), 0.01 per point, double click for the centre.
    pub fn pan(id: impl Into<ElementId>, pan: f32) -> Self {
        Self::new(id, pan, Taper::linear(-1.0, 1.0))
            .travel(200.0)
            .default_value(0.0)
            .bipolar()
            .label(word("Pan"))
    }

    /// The level knob of a send: 0 to 1, 0.01 per point, double click for nothing.
    pub fn send(id: impl Into<ElementId>, level: f32) -> Self {
        let mut knob = Self::new(id, level, Taper::linear(0.0, 1.0))
            .travel(100.0)
            .default_value(0.0)
            .label(word("Send level"));
        knob.face = Face::Small;
        knob.size = 14.0;
        knob
    }

    /// The width ring of a track in Stereo Pan, around a knob at `pan`: 1 is the whole image,
    /// 0 mono and below 0 the sides swapped. Double click for the whole image. Draw the knob
    /// over its middle.
    pub fn width_ring(id: impl Into<ElementId>, width: f32, pan: f32) -> Self {
        let mut knob = Self::new(id, width, Taper::linear(-1.0, 1.0))
            .travel(200.0)
            .default_value(1.0)
            .label(word("Stereo width"));
        knob.face = Face::Width { pan };
        knob.size = 38.0;
        knob
    }

    /// The knob of a plug-in window, lit in `accent`.
    pub fn arc(mut self, accent: Rgba) -> Self {
        self.face = Face::Arc {
            accent,
            pointer: None,
            cap: None,
        };
        self.size = 40.0;
        self
    }

    /// The colour of the pointer of an [`arc`](Knob::arc) knob.
    pub fn pointer(mut self, color: Rgba) -> Self {
        if let Face::Arc { pointer, .. } = &mut self.face {
            *pointer = Some(color);
        }
        self
    }

    /// The colours, top to bottom, of the cap of an [`arc`](Knob::arc) knob: a light knob on a
    /// light panel.
    pub fn cap(mut self, top: Rgba, bottom: Rgba) -> Self {
        if let Face::Arc { cap, .. } = &mut self.face {
            *cap = Some((top, bottom));
        }
        self
    }

    /// Its diameter in points.
    pub fn size(mut self, points: f32) -> Self {
        self.size = points;
        self
    }

    /// The points of drag that cross the whole travel.
    pub fn travel(mut self, points: f32) -> Self {
        self.travel = points;
        self
    }

    pub fn default_value(mut self, value: f32) -> Self {
        self.default = Some(value);
        self
    }

    /// Changes are whole multiples of `step`.
    pub fn step(mut self, step: f32) -> Self {
        self.step = Some(step);
        self
    }

    /// Lets the wheel turn it. Leave it off where the knob sits in something that scrolls.
    pub fn wheel(mut self) -> Self {
        self.wheel = true;
        self
    }

    /// Lights the ring from the middle of the travel rather than from its start.
    pub fn bipolar(mut self) -> Self {
        self.bipolar = true;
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

    /// What the knob says while the pointer rests on it.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// How its value reads, shown above it while it is dragged.
    pub fn format<T: Into<SharedString>>(mut self, format: impl Fn(f32) -> T + 'static) -> Self {
        self.format = Some(Rc::new(move |value| format(value).into()));
        self
    }

    /// Called on a double click and on Backspace, in place of going to a default value.
    pub fn on_reset(mut self, on_reset: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_reset = Some(Rc::new(on_reset));
        self
    }

    pub fn on_edit(mut self, on_edit: impl Fn(&Edit, &mut Window, &mut App) + 'static) -> Self {
        self.on_edit = Some(Rc::new(on_edit));
        self
    }
}

/// What the painter of a knob needs.
#[derive(Clone, Copy)]
struct Art {
    face: Face,
    size: f32,
    /// Where the pointer and the lit arc's start are, in degrees from 12 o'clock.
    angle: f32,
    from: f32,
}

fn paint(p: &mut Painter, theme: &Theme, art: Art, lit: bool) {
    let c = art.size / 2.0;
    let shade = |color| if lit { hovered(color) } else { color };
    let body = shade(theme.knob_body);
    let (sin, cos) = art.angle.to_radians().sin_cos();
    let at = |r: f32| (c + sin * r, c - cos * r);
    match art.face {
        Face::Large => {
            let ring = art.size * 0.09;
            let radius = c - ring / 2.0;
            p.arc((c, c), radius, (-SWING, SWING), ring, theme.knob_ring);
            let (lo, hi) = (art.from.min(art.angle), art.from.max(art.angle));
            p.arc((c, c), radius, (lo, hi), ring, theme.pan_dot);
            let disc = c - ring - 0.5;
            p.shaded(
                c - disc,
                c - disc,
                2.0 * disc,
                2.0 * disc,
                disc,
                (shade(theme.knob_light), body),
            );
            p.line(at(disc * 0.5), at(disc * 0.95), 1.6, theme.knob_mark);
        }
        Face::Width { pan } => {
            let width = SWING.recip() * art.angle;
            let radius = c - 2.0;
            let color = shade(if width < 0.0 {
                theme.width_swapped
            } else {
                theme.pan_dot
            });
            p.arc((c, c), radius, (-SWING, SWING), 1.0, theme.knob_ring);
            let side = |x: f32| (pan + x).clamp(-1.0, 1.0) * SWING;
            let (lo, hi) = (side(-width.abs()), side(width.abs()));
            p.arc((c, c), radius, (lo, hi), 2.5, color);
            for end in [lo, hi] {
                let (sin, cos) = end.to_radians().sin_cos();
                p.disc(c + sin * radius, c - cos * radius, 2.0, color);
            }
        }
        Face::Arc {
            accent,
            pointer,
            cap: colours,
        } => {
            let width = (art.size * 0.07).max(2.0);
            let radius = c - width;
            p.arc((c, c), radius, (-SWING, SWING), width, theme.knob_ring);
            let (lo, hi) = (art.from.min(art.angle), art.from.max(art.angle));
            p.arc((c, c), radius, (lo, hi), width, accent);
            let cap = radius - width - 1.0;
            let (top, bottom) = colours.unwrap_or((theme.knob_light, theme.knob_body));
            p.disc(c, c, cap + 1.0, theme.knob_mark);
            p.shaded(
                c - cap,
                c - cap,
                2.0 * cap,
                2.0 * cap,
                cap,
                (shade(top), shade(bottom)),
            );
            let mark = pointer.unwrap_or(theme.knob_mark);
            p.line(at(cap * 0.2), at(cap * 0.92), width * 0.9, mark);
        }
        Face::Small => {
            p.disc(c, c, c, theme.knob_ring);
            p.disc(c, c, c - 1.5, body);
            p.line(at(c * 0.15), at(c - 1.5), 1.5, theme.text);
        }
    }
}

impl RenderOnce for Knob {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let state = gesture::state(self.id.clone(), window, cx);
        let grabbed = state.read(cx).grabbed() || self.preview == Preview::Dragging;
        let focused = !self.disabled && shows_focus(state.read(cx).focus(), window)
            || self.preview == Preview::Focused;
        let angle = |fraction: f32| SWING * (2.0 * fraction - 1.0);
        let art = Art {
            face: self.face,
            size: self.size,
            angle: angle(self.taper.fraction(self.value)),
            from: if self.bipolar { 0.0 } else { -SWING },
        };
        let (preview, disabled) = (self.preview, self.disabled);
        let picture = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let lit = !disabled && (preview == Preview::Hover || hitbox.is_hovered(window));
                paint(&mut Painter::new(window, bounds), &theme, art, lit);
            },
        )
        .size_full();
        let text = self
            .format
            .as_ref()
            .map(|format| format(self.value))
            .unwrap_or_else(|| SharedString::from(format!("{:.2}", self.value)));
        let (min, max) = self.taper.range();
        let selector = self.id.clone();
        let mut control = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .flex_shrink_0()
            .size(dp(self.size))
            // Asks GPUI to redraw when the pointer arrives or leaves.
            .hover(|style| style)
            .role(Role::Slider)
            .aria_label(self.label)
            .aria_value(text.clone())
            .aria_numeric_value(f64::from(self.value))
            .aria_min_numeric_value(f64::from(min))
            .aria_max_numeric_value(f64::from(max))
            .child(picture)
            .children(focused.then(|| focus_ring(theme.focus_line, self.size / 2.0)))
            .children((grabbed && self.format.is_some()).then(|| readout(text, &theme)));
        if let Some(text) = self.tooltip {
            control = control.tooltip(crate::tooltip(text));
        }
        if self.disabled {
            control = control.opacity(0.4);
        }
        let drive = Drive {
            value: self.value,
            taper: self.taper,
            motion: Motion::Vertical {
                points: self.travel,
            },
            default: self.default,
            step: self.step,
            wheel: self.wheel,
            disabled: self.disabled,
            on_edit: self.on_edit,
            reset: self.on_reset,
            click: None,
        };
        gesture::drive(control, &state, drive, cx)
    }
}
