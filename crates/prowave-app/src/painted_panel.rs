//! The painting and the controls shared by the effect windows that are drawn after a design
//! (the Amp Designer, the Tape Delay and the Overdrive): places are given in the design's own units and
//! scaled to the screen.

use crate::automation;
use crate::fx_ui::Edit;
use crate::i18n::tr;
use crate::model::{AutoTarget, Insert, Track};
use egui::epaint::{Mesh, PathStroke};
use egui::{
    vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};
use prowave_engine::ParamInfo;
use std::f32::consts::{PI, TAU};

/// How large a design unit is drawn when the screen has room.
const SCALE: f32 = 0.5;
/// How far a drag of one point turns a knob, and how much finer with Shift held.
const DRAG: f32 = 0.006;
const FINE: f32 = 0.2;

pub(crate) const WHITE: Color32 = Color32::from_rgb(0xf6, 0xf6, 0xf6);

/// The size of a design unit for a window of `design` size on a screen of `screen`: [`SCALE`],
/// less when it would not fit.
pub(crate) fn scale_for(screen: Rect, design: egui::Vec2) -> f32 {
    SCALE
        .min((screen.width() - 16.0) / design.x)
        .min((screen.height() - 16.0) / design.y)
        .max(0.2)
}

/// Opens the window `id` of `design` size in the middle of the screen, without egui's own title
/// bar, and lets `paint` draw it.
pub(crate) fn window(
    ctx: &egui::Context,
    id: &str,
    title: String,
    design: egui::Vec2,
    paint: impl FnOnce(&mut Ui, &Canvas),
) {
    let screen = ctx.content_rect();
    let k = scale_for(screen, design);
    egui::Window::new(title)
        .id(egui::Id::unique(id))
        .title_bar(false)
        .resizable(false)
        .frame(egui::Frame::NONE)
        .default_pos(screen.center() - design * k / 2.0)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(design * k, Sense::hover());
            let cv = Canvas {
                // Room for the light around the rim is inside the window.
                g: ui.painter_at(rect),
                at: rect.min,
                k,
            };
            paint(ui, &cv);
        });
}

pub(crate) fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub(crate) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Paints in design units.
#[derive(Clone)]
pub(crate) struct Canvas {
    pub(crate) g: Painter,
    pub(crate) at: Pos2,
    pub(crate) k: f32,
}

impl Canvas {
    pub(crate) fn p(&self, x: f32, y: f32) -> Pos2 {
        self.at + vec2(x, y) * self.k
    }

    pub(crate) fn r(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(self.p(x0, y0), self.p(x1, y1))
    }

    pub(crate) fn round(&self, radius: f32) -> CornerRadius {
        CornerRadius::same((radius * self.k).round().clamp(0.0, 255.0) as u8)
    }

    pub(crate) fn fill(&self, rect: Rect, radius: f32, color: Color32) {
        self.g.rect_filled(rect, self.round(radius), color);
    }

    pub(crate) fn outline(&self, rect: Rect, radius: f32, width: f32, color: Color32) {
        self.g.rect_stroke(
            rect,
            self.round(radius),
            Stroke::new(width * self.k, color),
            StrokeKind::Middle,
        );
    }

    /// A soft light around a rounded rectangle.
    pub(crate) fn halo(&self, rect: Rect, radius: f32, color: Color32, strength: u8) {
        for i in 1..=7u8 {
            let grow = f32::from(i) * 2.2;
            self.outline(
                rect.expand(grow * self.k),
                radius + grow,
                2.6,
                alpha(color, strength / i),
            );
        }
    }

    pub(crate) fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, color: Color32) {
        self.g.line_segment(
            [self.p(a.0, a.1), self.p(b.0, b.1)],
            Stroke::new(width * self.k, color),
        );
    }

    /// Writes `text` at a place, `heavy` for the design's bolder words. Returns its width in
    /// design units.
    pub(crate) fn text(
        &self,
        (x, y): (f32, f32),
        align: Align2,
        size: f32,
        color: Color32,
        text: &str,
        heavy: bool,
    ) -> f32 {
        let font = FontId::proportional(size * self.k);
        let at = self.p(x, y);
        let rect = self.g.text(at, align, text, font.clone(), color);
        // The interface font has one weight: a second pass one screen pixel over thickens a
        // bold word. (A part of a pixel would round differently from word to word.)
        if heavy {
            let pixel = 1.0 / self.g.ctx().pixels_per_point();
            self.g.text(at + vec2(pixel, 0.0), align, text, font, color);
        }
        rect.width() / self.k
    }

    pub(crate) fn width_of(&self, text: &str, size: f32) -> f32 {
        let font = FontId::proportional(size * self.k);
        self.g
            .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
            .size()
            .x
            / self.k
    }

    /// A disc whose colour is `shade(angle, distance)`: the angle clockwise from the top, the
    /// distance 0 at the centre and 1 at the rim.
    pub(crate) fn disc(
        &self,
        centre: (f32, f32),
        radius: f32,
        shade: impl Fn(f32, f32) -> Color32,
    ) {
        const SLICES: u32 = 72;
        const RINGS: u32 = 6;
        let c = self.p(centre.0, centre.1);
        let mut mesh = Mesh::default();
        for ring in 0..=RINGS {
            let f = ring as f32 / RINGS as f32;
            for i in 0..SLICES {
                let a = i as f32 / SLICES as f32 * TAU;
                let at = c + vec2(a.sin(), -a.cos()) * (radius * self.k * f);
                mesh.colored_vertex(at, shade(a, f));
            }
        }
        for ring in 0..RINGS {
            for i in 0..SLICES {
                let (a, b) = (ring * SLICES + i, ring * SLICES + (i + 1) % SLICES);
                mesh.add_triangle(a, b, a + SLICES);
                mesh.add_triangle(b, b + SLICES, a + SLICES);
            }
        }
        self.g.add(Shape::mesh(mesh));
    }

    pub(crate) fn circle(&self, centre: (f32, f32), radius: f32, width: f32, color: Color32) {
        self.g.circle_stroke(
            self.p(centre.0, centre.1),
            radius * self.k,
            Stroke::new(width * self.k, color),
        );
    }

    pub(crate) fn dot(&self, centre: (f32, f32), radius: f32, color: Color32) {
        self.g
            .circle_filled(self.p(centre.0, centre.1), radius * self.k, color);
    }

    /// Part of a circle, angles clockwise from the top.
    pub(crate) fn arc(
        &self,
        centre: (f32, f32),
        radius: f32,
        from: f32,
        to: f32,
        width: f32,
        c: Color32,
    ) {
        let points: Vec<Pos2> = (0..=40)
            .map(|i| {
                let a = from + (to - from) * i as f32 / 40.0;
                self.p(centre.0 + radius * a.sin(), centre.1 - radius * a.cos())
            })
            .collect();
        self.g
            .add(Shape::line(points, Stroke::new(width * self.k, c)));
    }

    /// A ribbon of light along joined Bezier curves, brightest about `peak` (a design x) and
    /// fading over `spread` to each side.
    pub(crate) fn light(&self, curves: &[[(f32, f32); 4]], peak: f32, spread: f32, strength: f32) {
        let mut points = Vec::new();
        for c in curves {
            for i in 0..=40 {
                let t = i as f32 / 40.0;
                let u = 1.0 - t;
                let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                let x: f32 = (0..4).map(|n| w[n] * c[n].0).sum();
                let y: f32 = (0..4).map(|n| w[n] * c[n].1).sum();
                points.push(self.p(x, y));
            }
        }
        let peak = self.p(peak, 0.0).x;
        let spread = (spread * self.k).max(1.0);
        for (width, a) in [
            (36.0, 4.0),
            (15.0, 12.0),
            (7.5, 30.0),
            (3.4, 115.0),
            (1.5, 250.0),
        ] {
            let stroke = PathStroke::new_uv(width * self.k, move |_, pos| {
                let d = (pos.x - peak) / spread;
                let glow = (-d * d).exp();
                let warm = mix(
                    Color32::from_rgb(0xb0, 0x76, 0x28),
                    Color32::from_rgb(0xff, 0xe2, 0x9a),
                    glow * glow,
                );
                alpha(warm, (a * strength * (0.3 + 0.7 * glow)).min(255.0) as u8)
            });
            self.g.add(Shape::line(points.clone(), stroke));
        }
    }
}

/// The angle of a knob turned to `turn` (0 to 1), clockwise from the top: three quarters of a
/// turn in all. The pointer stands there and the ring is lit up to it.
pub(crate) fn lit_to(turn: f32) -> f32 {
    (turn.clamp(0.0, 1.0) - 0.5) * 1.5 * PI
}

/// What a control of the effect shows at `beat`: its lane's value while the strip plays
/// one, else the setting the user made.
pub(crate) fn shown(insert: &Insert, track: &Track, slot: usize, param: usize, beat: f64) -> f32 {
    let info = &insert.kind.params()[param];
    let target = AutoTarget::Fx {
        slot: slot as u8,
        param: param as u8,
    };
    track
        .auto
        .played(target, beat)
        .map(|n| info.from_norm(n))
        .unwrap_or(insert.params[param])
}

pub(crate) fn editable(track: &Track, slot: usize, param: usize) -> bool {
    let target = AutoTarget::Fx {
        slot: slot as u8,
        param: param as u8,
    };
    automation::editable(track, target)
}

/// The mouse on a knob: drag up or down to turn it (slowly with Shift), double-click for the
/// default. `value` is what the knob shows now.
#[allow(clippy::too_many_arguments)]
pub(crate) fn turn_knob(
    ui: &mut Ui,
    area: Rect,
    id: (&str, usize, usize),
    info: &ParamInfo,
    value: f32,
    edits: &mut Vec<Edit>,
) {
    let param = id.2;
    let resp = ui.interact(area, ui.scope_id().with(id), Sense::click_and_drag());
    let mut push = |value, ended| {
        edits.push(Edit {
            param,
            value,
            ended,
        })
    };
    if resp.dragged() {
        let fine = if ui.input(|i| i.modifiers.shift) {
            FINE
        } else {
            1.0
        };
        let n = info.to_norm(value) - resp.drag_delta().y * DRAG * fine;
        push(info.from_norm(n), false);
    }
    if resp.drag_stopped() {
        push(value, true);
    }
    if resp.double_clicked() {
        push(info.default, true);
    }
}

/// Where the title and the buttons of a window's two bars go, and their colours.
pub(crate) struct Bars {
    /// Where the title starts.
    pub(crate) title_x: f32,
    pub(crate) title_size: f32,
    /// The close button's middle.
    pub(crate) close_x: f32,
    /// The effect's family, in its colour, and where its word starts.
    pub(crate) family: &'static str,
    pub(crate) family_x: f32,
    pub(crate) family_y: f32,
    pub(crate) accent: Color32,
    /// The right edge of Reset, and the top and bottom of the two buttons.
    pub(crate) reset_right: f32,
    /// The least widths of Reset and Bypass, and the space between them.
    pub(crate) reset_width: f32,
    pub(crate) bypass_width: f32,
    pub(crate) gap: f32,
    pub(crate) button_top: f32,
    pub(crate) button_bottom: f32,
    /// Reset's fill (and under the pointer) and ring.
    pub(crate) reset_fill: [Color32; 2],
    pub(crate) reset_ring: Color32,
    /// Bypass's fill (and under the pointer) and ring.
    pub(crate) bypass_fill: [Color32; 2],
    pub(crate) bypass_ring: Color32,
}

/// The title with the strip's name and the close button, then the family and name with Bypass
/// and Reset. Returns whether the close button was clicked.
pub(crate) fn bars(
    ui: &mut Ui,
    cv: &Canvas,
    edited: &mut Insert,
    owner: &str,
    look: &Bars,
) -> bool {
    let title = edited.label();
    let w = cv.text(
        (look.title_x, 42.0),
        Align2::LEFT_CENTER,
        look.title_size,
        WHITE,
        &title,
        true,
    );
    let divider = look.title_x + w + 37.0;
    cv.line(
        (divider, 20.0),
        (divider, 68.0),
        2.0,
        Color32::from_rgb(0x55, 0x58, 0x5f),
    );
    let pill_w = (cv.width_of(owner, 31.0) + 44.0).clamp(111.0, 420.0);
    let pill = cv.r(divider + 27.0, 20.0, divider + 27.0 + pill_w, 66.0);
    cv.fill(pill, 23.0, Color32::from_rgb(0x25, 0x27, 0x2c));
    cv.outline(pill, 23.0, 2.0, Color32::from_rgb(0x48, 0x4b, 0x52));
    cv.g.with_clip_rect(pill).text(
        pill.center(),
        Align2::CENTER_CENTER,
        owner,
        FontId::proportional(31.0 * cv.k),
        WHITE,
    );

    // Close.
    let x = look.close_x;
    let close = ui.interact(
        cv.r(x - 29.0, 14.0, x + 29.0, 72.0),
        ui.scope_id().with("panel_close"),
        Sense::click(),
    );
    let ink = if close.hovered() {
        look.reset_ring
    } else {
        WHITE
    };
    cv.line((x - 12.0, 30.0), (x + 13.0, 55.0), 3.6, ink);
    cv.line((x + 13.0, 30.0), (x - 12.0, 55.0), 3.6, ink);

    // Family and name.
    let w = cv.text(
        (look.family_x, look.family_y),
        Align2::LEFT_CENTER,
        33.0,
        look.accent,
        look.family,
        true,
    );
    let dot = look.family_x + w + 29.0;
    cv.dot(
        (dot, look.family_y + 1.0),
        3.4,
        Color32::from_rgb(0x9a, 0x9b, 0x9e),
    );
    cv.text(
        (dot + 30.0, look.family_y),
        Align2::LEFT_CENTER,
        33.0,
        WHITE,
        &title,
        false,
    );

    // Reset, ringed in light, and Bypass, lit while the effect is bypassed. A longer
    // translation widens its button to the left.
    let (top, bottom) = (look.button_top, look.button_bottom);
    let right = look.reset_right;
    let reset_w = (cv.width_of(tr("Reset"), 32.0) + 60.0).max(look.reset_width);
    let reset = cv.r(right - reset_w, top, right, bottom);
    let resp = ui.interact(reset, ui.scope_id().with("panel_reset"), Sense::click());
    cv.halo(reset, 24.0, look.accent, 70);
    let fill = look.reset_fill[usize::from(resp.hovered())];
    cv.fill(reset, 24.0, fill);
    cv.outline(reset, 24.0, 3.0, look.reset_ring);
    cv.g.text(
        reset.center(),
        Align2::CENTER_CENTER,
        tr("Reset"),
        FontId::proportional(32.0 * cv.k),
        WHITE,
    );
    if resp.clicked() {
        edited.params = edited.kind.defaults();
    }

    let right = right - reset_w - look.gap;
    let bypass_w = (cv.width_of(tr("Bypass"), 32.0) + 60.0).max(look.bypass_width);
    let bypass = cv.r(right - bypass_w, top + 1.0, right, bottom);
    let resp = ui.interact(bypass, ui.scope_id().with("panel_bypass"), Sense::click());
    let (fill, ink) = if edited.bypass {
        (look.accent, Color32::BLACK)
    } else {
        (look.bypass_fill[usize::from(resp.hovered())], WHITE)
    };
    cv.fill(bypass, 24.0, fill);
    cv.outline(bypass, 24.0, 2.0, look.bypass_ring);
    cv.g.text(
        bypass.center(),
        Align2::CENTER_CENTER,
        tr("Bypass"),
        FontId::proportional(32.0 * cv.k),
        ink,
    );
    if resp.clicked() {
        edited.bypass = !edited.bypass;
    }
    close.clicked()
}
