//! The fader of a channel strip, and the horizontal slider of track headers, toolbars and the
//! master volume.

use std::rc::Rc;

use gpui::{
    canvas, div, App, ElementId, HitboxBehavior, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window,
};

use super::gesture::{self, Drive, Motion};
use super::meter::stretches;
use super::{focus_ring, hovered, readout, shows_focus, Edit, OnEdit, Preview, Taper};
use crate::{dp, Metrics, Painter, Theme};

type Format = Rc<dyn Fn(f32) -> SharedString>;

/// What a fader and a slider share.
struct Common {
    id: ElementId,
    value: f32,
    taper: Taper,
    default: Option<f32>,
    disabled: bool,
    preview: Preview,
    label: SharedString,
    format: Option<Format>,
    on_edit: Option<OnEdit>,
}

impl Common {
    fn new(id: ElementId, value: f32, taper: Taper) -> Self {
        Self {
            id,
            value,
            taper,
            default: None,
            disabled: false,
            preview: Preview::Live,
            label: SharedString::default(),
            format: None,
            on_edit: None,
        }
    }

    /// The control's element with `picture` in it, made to work.
    fn finish(
        self,
        picture: impl IntoElement,
        motion: Motion,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = *cx.global::<Theme>();
        let radius = cx.global::<Metrics>().radius;
        let state = gesture::state(self.id.clone(), window, cx);
        let grabbed = state.read(cx).grabbed() || self.preview == Preview::Dragging;
        let focused = !self.disabled && shows_focus(state.read(cx).focus(), window)
            || self.preview == Preview::Focused;
        let text = self.format.as_ref().map(|format| format(self.value));
        let (min, max) = self.taper.range();
        let selector = self.id.clone();
        let mut control = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            // Asks GPUI to redraw when the pointer arrives or leaves.
            .hover(|style| style)
            .role(Role::Slider)
            .aria_label(self.label)
            .aria_numeric_value(f64::from(self.value))
            .aria_min_numeric_value(f64::from(min))
            .aria_max_numeric_value(f64::from(max))
            .child(picture)
            .children(focused.then(|| focus_ring(theme.focus_line, radius)))
            .children(
                text.clone()
                    .filter(|_| grabbed)
                    .map(|text| readout(text, &theme)),
            );
        if let Some(text) = text {
            control = control.aria_value(text);
        }
        if self.disabled {
            control = control.opacity(0.4);
        }
        let drive = Drive {
            value: self.value,
            taper: self.taper,
            motion,
            default: self.default,
            step: None,
            wheel: false,
            disabled: self.disabled,
            on_edit: self.on_edit,
            reset: None,
            click: None,
        };
        gesture::drive(control, &state, drive, cx)
    }
}

/// The builder methods of both.
macro_rules! common_builders {
    () => {
        pub fn default_value(mut self, value: f32) -> Self {
            self.common.default = Some(value);
            self
        }

        pub fn disabled(mut self, disabled: bool) -> Self {
            self.common.disabled = disabled;
            self
        }

        pub fn preview(mut self, preview: Preview) -> Self {
            self.common.preview = preview;
            self
        }

        /// Its name for screen readers.
        pub fn label(mut self, label: impl Into<SharedString>) -> Self {
            self.common.label = label.into();
            self
        }

        /// How its value reads, shown above it while it is dragged.
        pub fn format<T: Into<SharedString>>(
            mut self,
            format: impl Fn(f32) -> T + 'static,
        ) -> Self {
            self.common.format = Some(Rc::new(move |value| format(value).into()));
            self
        }

        pub fn on_edit(mut self, on_edit: impl Fn(&Edit, &mut Window, &mut App) + 'static) -> Self {
            self.common.on_edit = Some(Rc::new(on_edit));
            self
        }
    };
}

/// A fader standing upright, filling its parent. The drag moves the cap by as far as the pointer
/// goes, wherever in the column it was grabbed; a click alone changes nothing.
#[derive(IntoElement)]
pub struct Fader {
    common: Common,
    marks: Vec<f32>,
}

impl Fader {
    /// A fader over `taper`. Give `id` the identity of what `value` belongs to: a gesture under
    /// way stays with the id.
    pub fn new(id: impl Into<ElementId>, value: f32, taper: Taper) -> Self {
        Self {
            common: Common::new(id.into(), value, taper),
            marks: Vec::new(),
        }
    }

    /// The values that get a long tick beside the travel; short ticks fall between them.
    pub fn marks(mut self, values: &[f32]) -> Self {
        self.marks = values.to_vec();
        self
    }

    common_builders!();
}

/// Logic's cap, a narrow metal block `w` by `h` with its top left at (`x`, `y`): light along the
/// top, a groove across the middle and a darker foot.
fn cap(p: &mut Painter, theme: &Theme, x: f32, y: f32, w: f32, h: f32, lit: bool) {
    let shade = |color| if lit { hovered(color) } else { color };
    let half = h / 2.0;
    p.round(x + 0.5, y + 2.0, w, h, 2.5, theme.fader_edge);
    p.round(x, y, w, h, 2.0, theme.fader_edge);
    let (x, w) = (x + 0.5, w - 1.0);
    let dark = shade(theme.fader_cap_dark);
    let light = shade(theme.fader_cap);
    p.shaded(x, y + 0.5, w, half - 0.5, 1.5, (dark, light));
    p.shaded(
        x,
        y + half,
        w,
        half - 0.5,
        1.5,
        (shade(theme.fader_shine), dark),
    );
    p.rect(x, y + 1.0, w, 3.0, shade(theme.fader_shine));
    p.rect(x, y + half - 1.0, w, 1.5, theme.fader_edge);
    p.rect(x, y + half + 0.5, w, 1.0, shade(theme.fader_shine));
    p.rect(x, y + h - 4.0, w, 1.0, theme.thumb);
}

impl RenderOnce for Fader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let m = *cx.global::<Metrics>();
        let (cap_w, cap_h) = (m.fader_cap_w, m.fader_cap_h);
        let at = self.common.taper.fraction(self.common.value);
        let unity = self
            .common
            .default
            .map(|value| self.common.taper.fraction(value));
        let marks: Vec<f32> = self
            .marks
            .iter()
            .map(|&value| self.common.taper.fraction(value))
            .collect();
        let (preview, disabled) = (self.common.preview, self.common.disabled);
        let picture = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let lit = !disabled && (preview == Preview::Hover || hitbox.is_hovered(window));
                let mut p = Painter::new(window, bounds);
                let (w, h) = p.size();
                let travel = (h - cap_h).max(0.0);
                let middle = (w / 2.0).round();
                let y = |fraction: f32| (cap_h / 2.0 + (1.0 - fraction) * travel).round();
                p.rect(middle - 1.0, cap_h / 2.0, 3.0, travel, theme.fader_track);
                for pair in marks.windows(2) {
                    let halfway = y((pair[0] + pair[1]) / 2.0);
                    p.rect(middle - 6.0, halfway, 3.5, 1.0, theme.ruler_tick);
                }
                for &mark in &marks {
                    let color = if unity == Some(mark) {
                        theme.text
                    } else {
                        theme.text_dim
                    };
                    p.rect(middle - 11.0, y(mark), 8.5, 1.0, color);
                }
                let top = y(at) - cap_h / 2.0;
                cap(&mut p, &theme, middle - cap_w / 2.0, top, cap_w, cap_h, lit);
            },
        )
        .size_full();
        self.common
            .finish(picture, Motion::Column { inset: cap_h }, window, cx)
            .size_full()
    }
}

/// How a slider looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SliderLook {
    /// A thin groove and a round knob, as the zoom sliders of a toolbar.
    #[default]
    Thin,
    /// A dark pill with the thumb inside and, given [`Slider::meter`], level bars, as a track
    /// header's volume and the control bar's master volume.
    Pill,
}

/// A horizontal slider. The value goes where the pointer presses and follows it; with Shift it
/// moves by the pointer's travel, five times finer.
#[derive(IntoElement)]
pub struct Slider {
    common: Common,
    look: SliderLook,
    width: f32,
    height: f32,
    meter: Option<([f32; 2], Taper)>,
    tooltip: Option<SharedString>,
}

impl Slider {
    pub fn new(id: impl Into<ElementId>, value: f32, taper: Taper) -> Self {
        Self {
            common: Common::new(id.into(), value, taper),
            look: SliderLook::Thin,
            width: 60.0,
            height: 12.0,
            meter: None,
            tooltip: None,
        }
    }

    /// The pill look, `height` points high.
    pub fn pill(mut self, height: f32) -> Self {
        self.look = SliderLook::Pill;
        self.height = height;
        self
    }

    /// Its width in points.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    /// Stereo level bars inside a pill: the levels in dB and the law that places them.
    pub fn meter(mut self, levels: [f32; 2], taper: Taper) -> Self {
        self.meter = Some((levels, taper));
        self
    }

    /// What it says while the pointer rests on it.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    common_builders!();
}

/// From the slider's end to the middle of its thumb at rest there, in points.
fn thumb_inset(look: SliderLook, height: f32) -> f32 {
    match look {
        SliderLook::Thin => 5.0,
        SliderLook::Pill => height / 2.0,
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let (look, width, height) = (self.look, self.width, self.height);
        let inset = thumb_inset(look, height);
        let at = self.common.taper.fraction(self.common.value);
        let meter = self.meter;
        let (preview, disabled) = (self.common.preview, self.common.disabled);
        let picture = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let lit = !disabled && (preview == Preview::Hover || hitbox.is_hovered(window));
                let mut p = Painter::new(window, bounds);
                let (w, h) = p.size();
                let x = inset + at * (w - 2.0 * inset);
                let thumb = if lit {
                    hovered(theme.thumb)
                } else {
                    theme.thumb
                };
                match look {
                    SliderLook::Thin => {
                        p.round(0.0, h / 2.0 - 1.0, w, 2.0, 1.0, theme.fader_edge);
                        p.disc(x, h / 2.0, 5.5, theme.fader_edge);
                        p.disc(x, h / 2.0, 4.5, thumb);
                    }
                    SliderLook::Pill => {
                        p.round(0.0, 0.0, w, h, h / 2.0, theme.fader_track);
                        if let Some((levels, taper)) = &meter {
                            let (from_x, span) = (3.0, w - 6.0);
                            let bar = ((h - 6.0) / 2.0).max(1.5).floor();
                            for (side, &level) in levels.iter().enumerate() {
                                let y = h / 2.0 - bar - 0.5 + side as f32 * (bar + 1.0);
                                p.round(from_x, y, span, bar, 1.0, theme.fader_edge);
                                for (from, to, color) in stretches(level, taper, &theme, false) {
                                    p.rect(from_x + from * span, y, (to - from) * span, bar, color);
                                }
                            }
                        }
                        // Over the bars the thumb lets them show through.
                        let glass = gpui::Rgba {
                            a: if meter.is_some() { 0.75 } else { 1.0 },
                            ..thumb
                        };
                        p.disc(x, h / 2.0, h / 2.0 - 1.0, glass);
                    }
                }
            },
        )
        .size_full();
        let control = self
            .common
            .finish(picture, Motion::Along { inset }, window, cx)
            .flex_shrink_0()
            .w(dp(width))
            .h(dp(height));
        match self.tooltip {
            Some(text) => control.tooltip(crate::tooltip(text)),
            None => control,
        }
    }
}
