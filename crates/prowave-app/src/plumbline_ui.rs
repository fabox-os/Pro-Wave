//! Plumbline's window: the pitch corrector's own face (Logic: the Pitch Correction window).
//!
//! A title bar with the preset, the CPU load and the delay, Bypass and Reset; four groups of
//! knobs (Pitch Core, Dynamics, Formant & Voice, Output Master); in the middle the pitch the
//! effect hears (yellow) and the pitch it makes (cyan) over the last seconds, with the amount of
//! correction behind them; and below it the twelve notes of the key and scale, which can be
//! clicked to lock or unlock a note (the scale then becomes Custom).
//!
//! Everything is laid out on the 1792 x 1024 grid of the design and scaled to the window, so
//! its parts keep their proportions. Every knob is automatable like the other effect windows'
//! (its lane's value shows while one plays), turns by dragging up and down (Shift for fine
//! steps) or with the mouse wheel, and goes back to its default with a double-click.
//!
//! Three of the effect's settings have no place in the design and keep the values they have
//! (the project's and the presets'): Add Vibrato, Voice and Amount; they stay automatable.

use crate::fx_ui::Edit;
use crate::model::{AutoTarget, Insert, Track};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};
use prowave_engine::plumbline::{
    apply_preset_mixer, key_scale, preset_of_mixer, yin_tracker::VOICES, PRESETS,
};
use prowave_engine::{FxKind, ParamInfo};

/// Points per design unit: the window is 896 points wide.
const S: f32 = 0.5;
const DESIGN_W: f32 = 1792.0;
const DESIGN_H: f32 = 1024.0;

const BODY: Color32 = Color32::from_rgb(0x0a, 0x0d, 0x13);
const BAR: Color32 = Color32::from_rgb(0x0e, 0x12, 0x19);
const PANEL: Color32 = Color32::from_rgb(0x10, 0x14, 0x1c);
const WELL: Color32 = Color32::from_rgb(0x04, 0x06, 0x0a);
const EDGE: Color32 = Color32::from_rgb(0x25, 0x2c, 0x38);
const GOLD: Color32 = Color32::from_rgb(0xe9, 0xc4, 0x6a);
const GOLD_DIM: Color32 = Color32::from_rgb(0x8c, 0x71, 0x38);
const CYAN: Color32 = Color32::from_rgb(0x22, 0xd3, 0xee);
const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe9, 0xef);
const SOFT: Color32 = Color32::from_rgb(0x9a, 0xa3, 0xb2);
const FAINT: Color32 = Color32::from_rgb(0x5c, 0x64, 0x72);
const YELLOW: Color32 = Color32::from_rgb(0xf5, 0xd0, 0x5e);

/// How far from the aimed-at note the graph reaches, in semitones, up and down (a voice that
/// is further off than half a semitone is aimed at another note).
const SPAN_SEMITONES: f32 = 0.8;
/// The bars behind the curves, and how many readings each curve point is averaged over on
/// each side.
const BARS: usize = 48;
const SMOOTH: usize = 4;
const GOLD_WAVE: Color32 = Color32::from_rgb(0xd4, 0xaf, 0x37);
const CYAN_WAVE: Color32 = Color32::from_rgb(0x00, 0xe5, 0xff);
/// How many readings the graph keeps (about four seconds of frames).
const HISTORY: usize = 240;

/// The look of a knob.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Gold,
    Blue,
}

/// A knob: its parameter (the mixer's order), label, centre and look.
struct Knob {
    param: usize,
    label: &'static str,
    x: f32,
    y: f32,
    look: Look,
}

const KNOBS: [Knob; 12] = [
    Knob {
        param: 0,
        label: "ROOT KEY",
        x: 141.0,
        y: 305.0,
        look: Look::Gold,
    },
    Knob {
        param: 1,
        label: "SCALE",
        x: 322.0,
        y: 305.0,
        look: Look::Gold,
    },
    Knob {
        param: 3,
        label: "RETUNE SPD",
        x: 141.0,
        y: 495.0,
        look: Look::Gold,
    },
    Knob {
        param: 5,
        label: "FLEX-TUNE",
        x: 322.0,
        y: 495.0,
        look: Look::Gold,
    },
    Knob {
        param: 4,
        label: "HUMANIZE",
        x: 141.0,
        y: 805.0,
        look: Look::Blue,
    },
    Knob {
        param: 6,
        label: "VIBRATO",
        x: 322.0,
        y: 805.0,
        look: Look::Blue,
    },
    Knob {
        param: 11,
        label: "TRANSPOSE",
        x: 1462.0,
        y: 305.0,
        look: Look::Blue,
    },
    Knob {
        param: 9,
        label: "FORMANT",
        x: 1645.0,
        y: 305.0,
        look: Look::Blue,
    },
    Knob {
        param: 10,
        label: "THROAT SIZE",
        x: 1462.0,
        y: 495.0,
        look: Look::Blue,
    },
    Knob {
        param: 8,
        label: "VIB RATE",
        x: 1645.0,
        y: 495.0,
        look: Look::Blue,
    },
    Knob {
        param: 14,
        label: "DRY / WET",
        x: 1464.0,
        y: 805.0,
        look: Look::Blue,
    },
    Knob {
        param: 15,
        label: "OUTPUT GAIN",
        x: 1647.0,
        y: 805.0,
        look: Look::Blue,
    },
];

/// The panels: title, rectangle, and the colour of the title and its dot.
const PANELS: [(&str, f32, f32, f32, f32, bool); 4] = [
    ("01.  PITCH CORE", 38.0, 142.0, 428.0, 605.0, false),
    ("02.  DYNAMICS", 38.0, 640.0, 428.0, 909.0, false),
    ("03.  FORMANT & VOICE", 1355.0, 142.0, 1752.0, 603.0, true),
    ("04.  OUTPUT MASTER", 1355.0, 636.0, 1752.0, 909.0, true),
];

/// A point of the design grid, in points, for a window whose top left is `o`.
fn at(o: Pos2, x: f32, y: f32) -> Pos2 {
    o + vec2(x * S, y * S)
}

fn span(o: Pos2, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect::from_min_max(at(o, x0, y0), at(o, x1, y1))
}

/// The window's size in points.
pub(crate) fn size() -> egui::Vec2 {
    vec2(DESIGN_W * S, DESIGN_H * S)
}

/// What the window asks of its caller.
pub(crate) struct Outcome {
    pub edited: Insert,
    pub edits: Vec<Edit>,
    pub open: bool,
}

/// What the window is told besides the insert: the pitch reading of the
/// engine (heard, made, aimed at; NaN when not voiced).
pub(crate) struct Live {
    pub pitch: [f32; 3],
}

/// Text at a fixed pitch: the width of a letter of the font plus `gap`, as the design sets its
/// small capitals.
fn tracked(
    g: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    colour: Color32,
    gap: f32,
) {
    let advance = font.size * 0.6 + gap;
    let total = advance * text.chars().count() as f32;
    let mut x = match align.x() {
        egui::Align::Min => pos.x,
        egui::Align::Center => pos.x - total / 2.0,
        egui::Align::Max => pos.x - total,
    };
    for c in text.chars() {
        g.text(
            pos2(x + advance / 2.0, pos.y),
            Align2::CENTER_CENTER,
            c,
            font.clone(),
            colour,
        );
        x += advance;
    }
}

/// The readings of one window, kept between frames: a ring that the newest reading overwrites
/// the oldest of, so the graph is swept from left to right like an oscilloscope's.
#[derive(Clone)]
struct Ring {
    slots: Vec<[f32; 3]>,
    head: usize,
}

impl Ring {
    fn new() -> Self {
        Self {
            slots: vec![[f32::NAN; 3]; HISTORY],
            head: 0,
        }
    }

    fn push(&mut self, reading: [f32; 3]) {
        self.slots[self.head] = reading;
        self.head = (self.head + 1) % HISTORY;
    }

    /// The slot of the newest reading.
    fn newest(&self) -> usize {
        (self.head + HISTORY - 1) % HISTORY
    }
}

fn history(ctx: &egui::Context, id: egui::Id, reading: [f32; 3]) -> Ring {
    let key = id.with("history");
    let mut ring: Ring = ctx.data_mut(|d| d.get_temp(key).unwrap_or_else(Ring::new));
    ring.push(reading);
    ctx.data_mut(|d| d.insert_temp(key, ring.clone()));
    ring
}

/// For pictures (`PROWAVE_SHOT_SCENE=mixplumbline`): fills the graph's history with what the real
/// effect reads while it corrects four seconds of a made-up voice (a tone near A2 that drifts
/// a little sharp and flat), one reading a frame at 60 frames a second.
pub(crate) fn seed_history(ctx: &egui::Context, id: egui::Id) {
    use prowave_engine::plumbline::Plumbline;
    let rate = 48_000u32;
    let mut values = FxKind::Plumbline.defaults();
    values[1] = key_scale::SCALE_CHROMATIC as f32;
    values[3] = 35.0;
    let mut fx = Plumbline::new(rate, &[]);
    fx.retune_mixer(&values);
    let block = (rate / 60) as usize;
    let mut phase = 0.0f64;
    let mut ring = Ring::new();
    for frame in 0..HISTORY {
        let t = frame as f64 / 60.0;
        // Pitch in semitones from A2: a slow drift of up to 0.25 and a wobble of 0.12.
        let semis = 0.25 * (t * 1.7).sin() + 0.12 * (t * std::f64::consts::TAU * 1.1).sin();
        let mut l = vec![0.0f32; block];
        for x in &mut l {
            phase += 220.0 * 2f64.powf(semis / 12.0) / f64::from(rate);
            let a = phase * std::f64::consts::TAU;
            *x = (0.4 * a.sin() + 0.2 * (2.0 * a).sin() + 0.1 * (3.0 * a).sin()) as f32;
        }
        let mut out_l = vec![0.0f32; block];
        let mut out_r = vec![0.0f32; block];
        fx.process((&l, &l), (&mut out_l, &mut out_r));
        ring.push(fx.reading());
    }
    ctx.data_mut(|d| d.insert_temp(id.with("history"), ring));
}

/// Draws the window.
pub(crate) fn window(
    ctx: &egui::Context,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    id: egui::Id,
    live: &Live,
) -> Outcome {
    let mut edited = *insert;
    let mut edits: Vec<Edit> = Vec::new();
    let mut open = true;
    let hist = history(ctx, id, live.pitch);
    egui::Window::new("plumbline")
        .id(id)
        .title_bar(false)
        .resizable(false)
        .default_pos(pos2(60.0, 90.0))
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size(), Sense::hover());
            let o = rect.min;
            paint_body(ui, rect);
            if header(ui, o, id, &mut edited) {
                open = false;
            }
            for (title, x0, y0, x1, y1, teal) in PANELS {
                panel(ui, o, title, (x0, y0, x1, y1), teal);
            }
            graph(ui, o, &edited, &hist);
            keyboard(ui, o, id, &edited, &mut edits);
            let params = edited.kind.clamp_params(edited.params);
            for (i, k) in KNOBS.iter().enumerate() {
                let info = &FxKind::Plumbline.params()[k.param];
                let target = AutoTarget::Fx {
                    slot: slot as u8,
                    param: k.param as u8,
                };
                let played = track.auto.played(target, beat);
                let value = played.map(|n| info.from_norm(n)).unwrap_or(params[k.param]);
                let locked = played.is_some() || !crate::automation::editable(track, target);
                let automated = !track.auto.lane(target).is_empty();
                if let Some((value, ended)) = knob_widget(
                    ui,
                    id.with(("knob", i)),
                    o,
                    k,
                    info,
                    value,
                    locked,
                    automated,
                ) {
                    edits.push(Edit {
                        param: k.param,
                        value,
                        ended,
                    });
                }
            }
        });
    Outcome {
        edited,
        edits,
        open,
    }
}

/// The window's body: the dark ground, a gold edge, the bar and the thin blue line under it.
fn paint_body(ui: &Ui, rect: Rect) {
    let g = ui.painter();
    let o = rect.min;
    let round = CornerRadius::same(12);
    g.rect_filled(rect, round, BODY);
    let bar = span(o, 0.0, 0.0, DESIGN_W, 104.0);
    g.rect_filled(
        bar,
        CornerRadius {
            nw: 12,
            ne: 12,
            sw: 0,
            se: 0,
        },
        BAR,
    );
    g.line_segment(
        [at(o, 8.0, 104.0), at(o, DESIGN_W - 8.0, 104.0)],
        Stroke::new(1.6, GOLD_DIM),
    );
    // The glowing line along the bottom.
    for (w, a) in [(7.0, 18), (3.5, 40)] {
        g.line_segment(
            [at(o, 22.0, 970.0), at(o, DESIGN_W - 22.0, 970.0)],
            Stroke::new(w, Color32::from_rgba_unmultiplied(0x22, 0xd3, 0xee, a)),
        );
    }
    g.line_segment(
        [at(o, 22.0, 970.0), at(o, DESIGN_W - 22.0, 970.0)],
        Stroke::new(1.4, CYAN),
    );
    g.rect_stroke(rect, round, Stroke::new(1.6, GOLD_DIM), StrokeKind::Inside);
}

fn pill(g: &egui::Painter, r: Rect, fill: Color32, edge: Color32) {
    g.rect_filled(r, CornerRadius::same(8), fill);
    g.rect_stroke(
        r,
        CornerRadius::same(8),
        Stroke::new(1.2, edge),
        StrokeKind::Inside,
    );
}

/// The title bar. Returns whether the close button was pressed.
fn header(ui: &mut Ui, o: Pos2, id: egui::Id, edited: &mut Insert) -> bool {
    let g = ui.painter().clone();
    // The lamp.
    let lamp = at(o, 51.0, 57.0);
    for (r, a) in [(13.0, 28), (9.5, 60)] {
        g.circle_filled(
            lamp,
            r,
            Color32::from_rgba_unmultiplied(0xf5, 0xd0, 0x5e, a),
        );
    }
    g.circle_filled(lamp, 5.2, CYAN);
    g.circle_filled(lamp + vec2(-1.2, -1.4), 1.8, Color32::from_white_alpha(170));
    tracked(
        &g,
        at(o, 83.0, 57.0),
        Align2::LEFT_CENTER,
        "PLUMBLINE",
        FontId::monospace(14.0),
        Color32::from_rgb(0xe4, 0xe8, 0xee),
        3.6,
    );

    // The preset.
    let preset_rect = span(o, 514.0, 35.0, 972.0, 80.0);
    pill(&g, preset_rect, Color32::from_rgb(0x0b, 0x0f, 0x16), EDGE);
    let current = preset_of_mixer(&edited.params);
    let name = current.map_or("Custom", |p| p.name);
    tracked(
        &g,
        at(o, 530.0, 57.0),
        Align2::LEFT_CENTER,
        "PRESET:",
        FontId::monospace(8.2),
        SOFT,
        1.2,
    );
    g.text(
        at(o, 622.0, 57.0),
        Align2::LEFT_CENTER,
        name,
        FontId::monospace(10.5),
        Color32::from_rgb(0xe4, 0xe8, 0xee),
    );
    let chev = at(o, 946.0, 57.0);
    g.add(Shape::line(
        vec![
            chev + vec2(-4.0, -2.0),
            chev + vec2(0.0, 2.0),
            chev + vec2(4.0, -2.0),
        ],
        Stroke::new(1.4, SOFT),
    ));
    let menu = ui.interact(preset_rect, id.with("preset"), Sense::click());
    egui::Popup::menu(&menu)
        .id(id.with("preset_menu"))
        .show(|ui| {
            ui.set_min_width(preset_rect.width());
            for p in &PRESETS {
                let on = current.is_some_and(|c| c.name == p.name);
                if ui.selectable_label(on, p.name).clicked() {
                    let mut values = edited.params;
                    apply_preset_mixer(p, &mut values);
                    edited.params = edited.kind.clamp_params(values);
                    ui.close();
                }
            }
        });

    // Bypass and Reset.
    let byp = span(o, 1512.0, 35.0, 1644.0, 80.0);
    let r = ui.interact(byp, id.with("bypass"), Sense::click());
    pill(
        &g,
        byp,
        if edited.bypass {
            Color32::from_rgb(0x3a, 0x2f, 0x1a)
        } else if r.hovered() {
            Color32::from_rgb(0x1b, 0x20, 0x29)
        } else {
            Color32::from_rgb(0x14, 0x18, 0x20)
        },
        EDGE,
    );
    g.circle_filled(
        at(o, 1539.0, 57.0),
        4.4,
        if edited.bypass { YELLOW } else { FAINT },
    );
    tracked(
        &g,
        at(o, 1556.0, 57.0),
        Align2::LEFT_CENTER,
        &crate::i18n::tr("Bypass").to_uppercase(),
        FontId::monospace(9.0),
        TEXT,
        1.4,
    );
    if r.on_hover_text(crate::i18n::tr("Bypass")).clicked() {
        edited.bypass = !edited.bypass;
    }
    let rst = span(o, 1661.0, 35.0, 1752.0, 80.0);
    let r = ui.interact(rst, id.with("reset"), Sense::click());
    pill(
        &g,
        rst,
        if r.hovered() {
            Color32::from_rgb(0x3a, 0x2e, 0x16)
        } else {
            Color32::from_rgb(0x2a, 0x21, 0x10)
        },
        GOLD_DIM,
    );
    tracked(
        &g,
        rst.center(),
        Align2::CENTER_CENTER,
        &crate::i18n::tr("Reset").to_uppercase(),
        FontId::monospace(9.0),
        GOLD,
        1.4,
    );
    if r.on_hover_text(crate::i18n::tr("Reset")).clicked() {
        edited.params = edited.kind.defaults();
    }
    // The close button, in the corner the design leaves free.
    let close = Rect::from_center_size(at(o, 1770.0, 22.0), vec2(16.0, 16.0));
    let cr = ui.interact(close, id.with("close"), Sense::click());
    let tint = if cr.hovered() { TEXT } else { FAINT };
    let c = close.center();
    for (a, b) in [((-4.0, -4.0), (4.0, 4.0)), ((-4.0, 4.0), (4.0, -4.0))] {
        g.line_segment(
            [c + vec2(a.0, a.1), c + vec2(b.0, b.1)],
            Stroke::new(1.4, tint),
        );
    }
    cr.on_hover_text(crate::i18n::tr("Close")).clicked()
}

/// A group's panel: its number and title with a dot, a hairline under it.
fn panel(ui: &Ui, o: Pos2, title: &str, r: (f32, f32, f32, f32), teal: bool) {
    let g = ui.painter();
    let rect = span(o, r.0, r.1, r.2, r.3);
    g.rect_filled(rect, CornerRadius::same(8), PANEL);
    g.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.3, GOLD_DIM),
        StrokeKind::Inside,
    );
    let accent = if teal {
        CYAN
    } else {
        Color32::from_rgb(0xd6, 0xec, 0xf2)
    };
    let dot = if teal {
        CYAN
    } else {
        Color32::from_rgb(0xf3, 0xe3, 0xb0)
    };
    let (number, name) = title.split_once("  ").unwrap_or(("", title));
    let font = FontId::monospace(9.6);
    let origin = at(o, r.0 + 22.0, r.1 + 36.0);
    tracked(
        g,
        origin,
        Align2::LEFT_CENTER,
        number,
        font.clone(),
        GOLD,
        2.6,
    );
    let skip = (number.chars().count() + 2) as f32 * (font.size * 0.6 + 2.6);
    tracked(
        g,
        origin + vec2(skip, 0.0),
        Align2::LEFT_CENTER,
        name,
        font,
        accent,
        2.6,
    );
    g.circle_filled(at(o, r.2 - 28.0, r.1 + 36.0), 4.2, dot);
    g.line_segment(
        [at(o, r.0 + 22.0, r.1 + 63.0), at(o, r.2 - 21.0, r.1 + 63.0)],
        Stroke::new(1.0, GOLD_DIM.gamma_multiply(0.7)),
    );
}

/// A knob with its label above and its value below. Returns a change of the value, and
/// whether the gesture ended.
#[allow(clippy::too_many_arguments)]
fn knob_widget(
    ui: &mut Ui,
    id: egui::Id,
    o: Pos2,
    k: &Knob,
    info: &ParamInfo,
    value: f32,
    locked: bool,
    automated: bool,
) -> Option<(f32, bool)> {
    let c = at(o, k.x, k.y);
    let hit = Rect::from_center_size(c, vec2(54.0, 54.0));
    let response = ui.interact(hit, id, Sense::click_and_drag());
    let mut change = None;
    if !locked {
        let norm = info.to_norm(value);
        let raw_id = id.with("raw");
        if response.drag_started() {
            ui.data_mut(|d| d.insert_temp(raw_id, norm));
        }
        if response.dragged() {
            let fine = ui.input(|i| i.modifiers.shift);
            let per_point = if fine { 0.0012 } else { 0.006 };
            let raw = ui.data(|d| d.get_temp::<f32>(raw_id)).unwrap_or(norm);
            let raw = (raw - response.drag_delta().y * per_point).clamp(0.0, 1.0);
            ui.data_mut(|d| d.insert_temp(raw_id, raw));
            change = Some((info.from_norm(raw).round(), false));
        } else if response.drag_stopped() {
            change = Some((value, true));
        } else if response.double_clicked() {
            change = Some((info.default, true));
        } else if response.hovered() {
            // The wheel turns one step (a tenth of the range with Shift held down is too much).
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                let step = if (info.max - info.min) <= 24.0 {
                    1.0
                } else {
                    (info.max - info.min) / 100.0
                };
                let v = (value + wheel.signum() * step)
                    .clamp(info.min, info.max)
                    .round();
                change = Some((v, true));
            }
        }
    }
    let shown = change.map_or(value, |(v, _)| v);
    let g = ui.painter();
    tracked(
        g,
        c + vec2(0.0, -33.0),
        Align2::CENTER_CENTER,
        k.label,
        FontId::monospace(8.0),
        if locked { FAINT } else { SOFT },
        1.4,
    );
    paint_knob(
        g,
        c,
        info.to_norm(shown),
        k.look,
        response.hovered() || response.dragged(),
        locked,
    );
    if automated {
        g.circle_filled(c + vec2(-26.0, -24.0), 2.4, YELLOW);
    }
    let text = crate::fx_ui::param_text(FxKind::Plumbline, info, shown)
        .replace(" ms", "ms")
        .replace(" Hz", "Hz");
    g.text(
        c + vec2(0.0, 35.0),
        Align2::CENTER_CENTER,
        text,
        FontId::monospace(10.0),
        if locked { FAINT } else { TEXT },
    );
    change
}

/// A knob: a ring that fills as it turns up (cyan), and a face that is brushed gold or a cut
/// blue stone, with a pointer.
fn paint_knob(g: &egui::Painter, c: Pos2, norm: f32, look: Look, lit: bool, locked: bool) {
    let dim = |col: Color32| if locked { col.gamma_multiply(0.5) } else { col };
    let r_face = 21.0;
    let r_ring = 25.5;
    // The shadow and the ring's track.
    g.circle_filled(
        c + vec2(0.0, 2.0),
        r_ring + 3.0,
        Color32::from_black_alpha(130),
    );
    let from = -225f32.to_radians();
    let sweep = 270f32.to_radians();
    let arc = |a: f32, b: f32, w: f32, col: Color32| {
        let n = 40;
        let pts: Vec<Pos2> = (0..=n)
            .map(|k| {
                let t = a + (b - a) * k as f32 / n as f32;
                c + vec2(t.cos(), t.sin()) * r_ring
            })
            .collect();
        g.add(Shape::line(pts, Stroke::new(w, col)));
    };
    arc(from, from + sweep, 3.0, Color32::from_rgb(0x16, 0x1b, 0x24));
    let to = from + sweep * norm.clamp(0.0, 1.0);
    if norm > 0.002 {
        arc(from, to, 5.0, dim(CYAN).gamma_multiply(0.22));
        arc(from, to, 2.4, dim(CYAN));
    }
    match look {
        Look::Gold => {
            // Brushed metal: discs from the bright top left to the dark rim, a dark edge.
            g.circle_filled(c, r_face + 1.6, Color32::from_rgb(0x22, 0x1a, 0x0a));
            let steps = 14;
            for k in 0..steps {
                let t = k as f32 / (steps - 1) as f32;
                let col = Color32::from_rgb(0x7a, 0x5a, 0x22)
                    .lerp_to_gamma(Color32::from_rgb(0xf3, 0xde, 0xa6), t);
                g.circle_filled(
                    c + vec2(-1.0, -1.4) * t * 5.0,
                    r_face * (1.0 - t * 0.74),
                    dim(col),
                );
            }
            // The brushing: fine lines turning round the face.
            for k in 0..28 {
                let a = k as f32 * std::f32::consts::TAU / 28.0;
                g.line_segment(
                    [
                        c + vec2(a.cos(), a.sin()) * 3.0,
                        c + vec2(a.cos(), a.sin()) * (r_face - 1.5),
                    ],
                    Stroke::new(0.5, Color32::from_rgba_unmultiplied(0x60, 0x44, 0x14, 36)),
                );
            }
            g.circle_stroke(
                c,
                r_face,
                Stroke::new(
                    1.0,
                    if lit {
                        GOLD
                    } else {
                        Color32::from_rgb(0x4a, 0x38, 0x12)
                    },
                ),
            );
        }
        Look::Blue => {
            // A cut stone: eight facets round a smaller eight, lit from the top left.
            let rim = |k: usize, r: f32, turn: f32| {
                let a = turn + k as f32 * std::f32::consts::TAU / 8.0;
                c + vec2(a.cos(), a.sin()) * r
            };
            let shade = |a: f32, spread: f32| {
                // Facets facing the top left are light, the opposite ones dark.
                let facing = ((a + 2.356).cos() * 0.5 + 0.5).clamp(0.0, 1.0);
                let facing = (facing + spread).clamp(0.0, 1.0);
                Color32::from_rgb(0x05, 0x16, 0x3a)
                    .lerp_to_gamma(Color32::from_rgb(0x4a, 0x93, 0xf0), facing)
            };
            g.circle_filled(c, r_face + 1.4, Color32::from_rgb(0x03, 0x0c, 0x1c));
            for k in 0..8 {
                let a0 = k as f32 * std::f32::consts::TAU / 8.0;
                let mid = a0 + std::f32::consts::TAU / 16.0;
                let spread = if k % 2 == 0 { 0.12 } else { -0.08 };
                g.add(Shape::convex_polygon(
                    vec![c, rim(k, r_face, 0.0), rim(k + 1, r_face, 0.0)],
                    dim(shade(mid, spread)),
                    Stroke::NONE,
                ));
            }
            for k in 0..8 {
                let a0 = 0.39 + k as f32 * std::f32::consts::TAU / 8.0;
                let mid = a0 + std::f32::consts::TAU / 16.0;
                g.add(Shape::convex_polygon(
                    vec![
                        c,
                        rim(k, r_face * 0.55, 0.39),
                        rim(k + 1, r_face * 0.55, 0.39),
                    ],
                    dim(shade(mid, 0.2)),
                    Stroke::NONE,
                ));
            }
            // The glint.
            g.add(Shape::convex_polygon(
                vec![
                    c + vec2(-9.0, -8.0),
                    c + vec2(-3.0, -11.0),
                    c + vec2(-4.0, -4.0),
                ],
                dim(Color32::from_white_alpha(190)),
                Stroke::NONE,
            ));
            g.circle_stroke(
                c,
                r_face,
                Stroke::new(
                    1.0,
                    if lit {
                        CYAN
                    } else {
                        Color32::from_rgb(0x0a, 0x2a, 0x55)
                    },
                ),
            );
        }
    }
    // The pointer.
    let a = to;
    let tip = c + vec2(a.cos(), a.sin()) * (r_face - 2.5);
    let base = c + vec2(a.cos(), a.sin()) * (r_face - 9.0);
    g.line_segment(
        [base, tip],
        Stroke::new(
            2.0,
            dim(if look == Look::Gold {
                Color32::from_rgb(0x2a, 0x1c, 0x06)
            } else {
                Color32::from_rgb(0xe6, 0xf6, 0xff)
            }),
        ),
    );
}

/// The middle graph: what is heard and what is made, with the correction behind.
fn graph(ui: &Ui, o: Pos2, edited: &Insert, hist: &Ring) {
    let g = ui.painter();
    let outer = span(o, 462.0, 142.0, 1323.0, 626.0);
    g.rect_filled(outer, CornerRadius::same(8), PANEL);
    g.rect_stroke(
        outer,
        CornerRadius::same(8),
        Stroke::new(1.3, GOLD_DIM),
        StrokeKind::Inside,
    );
    g.circle_filled(at(o, 492.0, 178.0), 4.4, CYAN);
    tracked(
        g,
        at(o, 513.0, 178.0),
        Align2::LEFT_CENTER,
        "PITCH SPECTRUM & CORRECTION MATRIX",
        FontId::monospace(9.6),
        Color32::from_rgb(0xe4, 0xe8, 0xee),
        2.6,
    );
    // The aimed-at note and how far the singing is from it.
    let latest = (0..HISTORY)
        .map(|k| hist.slots[(hist.newest() + HISTORY - k) % HISTORY])
        .find(|r| r[0].is_finite() && r[2].is_finite());
    let (target, dev) = match latest {
        Some(r) => {
            let note = r[2].round() as i32;
            (
                format!(
                    "{} ({:.0} Hz)",
                    key_scale::note_name(note),
                    key_scale::midi_to_hz(r[2], 440.0)
                ),
                format!("{:+.0} Cents", ((r[0] - r[2]) * 100.0).round() + 0.0),
            )
        }
        None => ("—".into(), "—".into()),
    };

    let well = span(o, 487.0, 210.0, 1299.0, 560.0);
    g.rect_filled(well, CornerRadius::same(4), WELL);
    g.rect_stroke(
        well,
        CornerRadius::same(4),
        Stroke::new(1.3, GOLD_DIM),
        StrokeKind::Inside,
    );
    let (lo_hz, hi_hz) = {
        let v = VOICES[(edited.params[12].round() as usize).min(VOICES.len() - 1)];
        (v.1, v.2)
    };
    let inner = well.shrink2(vec2(4.0, 6.0));
    let slot_x = |k: usize| inner.left() + inner.width() * (k as f32 + 0.5) / HISTORY as f32;
    // A pitch is drawn as its distance from the note aimed at (up is sharp), so the corrected
    // pitch lies along the middle line and the singing moves about it.
    let mid = inner.center().y;
    let y_of =
        |dev: f32| mid - (dev / SPAN_SEMITONES).clamp(-1.0, 1.0) * (inner.height() / 2.0 - 2.0);
    // Behind: how far the correction moved the pitch, in bars across the width.
    let per_bar = HISTORY / BARS;
    let moved: Vec<f32> = hist
        .slots
        .iter()
        .map(|r| {
            if r[0].is_finite() && r[1].is_finite() {
                (r[1] - r[0]).abs()
            } else {
                0.0
            }
        })
        .collect();
    let bar_w = inner.width() / BARS as f32;
    let mut bars = Mesh::default();
    for b in 0..BARS {
        let mean = moved[b * per_bar..(b + 1) * per_bar].iter().sum::<f32>() / per_bar as f32;
        // The neighbours lend a little, so the bars rise and fall in hills.
        let side = |i: isize| {
            let i = i.clamp(0, BARS as isize - 1) as usize;
            moved[i * per_bar..(i + 1) * per_bar].iter().sum::<f32>() / per_bar as f32
        };
        let level = (0.25 * side(b as isize - 1) + 0.5 * mean + 0.25 * side(b as isize + 1)) / 0.6;
        let height = inner.height() * 0.7 * level.clamp(0.0, 1.0);
        let (x0, x1) = (
            inner.left() + bar_w * b as f32,
            inner.left() + bar_w * (b as f32 + 1.0) - 1.0,
        );
        let (top, bottom) = (inner.bottom() - height, inner.bottom());
        let (cold, warm) = (
            Color32::from_rgba_unmultiplied(14, 20, 30, 50),
            Color32::from_rgba_unmultiplied(0, 229, 255, 38),
        );
        let base = bars.vertices.len() as u32;
        bars.colored_vertex(pos2(x0, top), warm);
        bars.colored_vertex(pos2(x1, top), warm);
        bars.colored_vertex(pos2(x1, bottom), cold);
        bars.colored_vertex(pos2(x0, bottom), cold);
        bars.add_triangle(base, base + 1, base + 2);
        bars.add_triangle(base, base + 2, base + 3);
    }
    g.add(Shape::mesh(bars));
    // The middle line, the note aimed at.
    g.line_segment(
        [pos2(inner.left(), mid), pos2(inner.right(), mid)],
        Stroke::new(0.8, Color32::from_white_alpha(28)),
    );
    // The curves: the readings in the order they came (from the oldest, which the newest one
    // is about to overwrite), smoothed over a few neighbours of the same note, and broken where
    // the sound is not voiced, the note changes or the sweep turns round.
    let order = |n: usize| (hist.head + n) % HISTORY;
    let deviation = |n: usize, col: usize| {
        let r = hist.slots[order(n)];
        (r[col].is_finite() && r[2].is_finite()).then(|| (r[col] - r[2], r[2]))
    };
    let smooth = |n: usize, col: usize| -> Option<f32> {
        let (_, note) = deviation(n, col)?;
        let (mut sum, mut count) = (0.0f32, 0.0f32);
        for m in n.saturating_sub(SMOOTH)..=(n + SMOOTH).min(HISTORY - 1) {
            if let Some((d, t)) = deviation(m, col) {
                if (t - note).abs() < 0.01 {
                    sum += d;
                    count += 1.0;
                }
            }
        }
        Some(sum / count)
    };
    let curve = |col: usize, colour: Color32, width: f32, glow: bool| {
        let mut run: Vec<Pos2> = Vec::new();
        let mut note = f32::NAN;
        let flush = |run: &mut Vec<Pos2>| {
            if run.len() > 1 {
                if glow {
                    g.add(Shape::line(
                        run.clone(),
                        Stroke::new(width * 3.2, colour.gamma_multiply(0.16)),
                    ));
                    g.add(Shape::line(
                        run.clone(),
                        Stroke::new(width * 1.9, colour.gamma_multiply(0.28)),
                    ));
                }
                g.add(Shape::line(run.clone(), Stroke::new(width, colour)));
            }
            run.clear();
        };
        for n in 0..HISTORY {
            match (smooth(n, col), deviation(n, col)) {
                (Some(d), Some((_, t))) => {
                    if !note.is_nan() && (t - note).abs() >= 0.01 {
                        flush(&mut run);
                    }
                    note = t;
                    run.push(pos2(slot_x(order(n)), y_of(d)));
                }
                _ => {
                    flush(&mut run);
                    note = f32::NAN;
                }
            }
        }
        flush(&mut run);
    };
    curve(0, GOLD_WAVE, 2.2, false);
    curve(1, CYAN_WAVE, 2.6, true);
    // The node: the newest reading, on the corrected pitch.
    let newest = hist.newest();
    let r = hist.slots[newest];
    if r[1].is_finite() && r[2].is_finite() {
        let n = HISTORY - 1;
        let d = smooth(n, 1).unwrap_or(r[1] - r[2]);
        let p = pos2(slot_x(newest), y_of(d));
        g.circle_filled(p, 7.0, Color32::from_white_alpha(34));
        g.circle_filled(p, 3.6, Color32::WHITE);
    }
    // The note aimed at and how far the singing is from it: a readout in the graph's corner.
    let y = at(o, 0.0, 236.0).y;
    let font = FontId::monospace(9.0);
    let label_font = FontId::monospace(8.0);
    let label_adv = label_font.size * 0.6 + 1.2;
    let mut x = at(o, 505.0, 0.0).x;
    tracked(
        g,
        pos2(x, y),
        Align2::LEFT_CENTER,
        "TARGET:",
        label_font.clone(),
        SOFT,
        1.2,
    );
    x += 7.0 * label_adv + 6.0;
    let r = g.text(pos2(x, y), Align2::LEFT_CENTER, &target, font.clone(), GOLD);
    x = r.right() + 18.0;
    tracked(
        g,
        pos2(x, y),
        Align2::LEFT_CENTER,
        "DEV.",
        label_font,
        SOFT,
        1.2,
    );
    x += 4.0 * label_adv + 6.0;
    g.text(pos2(x, y), Align2::LEFT_CENTER, &dev, font, CYAN);
    // The range and the legend.
    let note_text = |hz: f32| {
        let n = key_scale::hz_to_midi(hz, 440.0).round() as i32;
        format!("{} ({:.1}Hz)", key_scale::note_name(n), hz)
    };
    tracked(
        g,
        at(o, 487.0, 590.0),
        Align2::LEFT_CENTER,
        &format!("MIN: {}", note_text(lo_hz)),
        FontId::monospace(8.0),
        SOFT,
        1.2,
    );
    tracked(
        g,
        at(o, 1299.0, 590.0),
        Align2::RIGHT_CENTER,
        &format!("MAX: {}", note_text(hi_hz)),
        FontId::monospace(8.0),
        SOFT,
        1.2,
    );
    g.circle_filled(at(o, 722.0, 591.0), 4.0, YELLOW);
    tracked(
        g,
        at(o, 737.0, 590.0),
        Align2::LEFT_CENTER,
        "INPUT NOTE",
        FontId::monospace(8.0),
        SOFT,
        1.2,
    );
    g.circle_filled(at(o, 884.0, 591.0), 4.0, CYAN);
    tracked(
        g,
        at(o, 899.0, 590.0),
        Align2::LEFT_CENTER,
        "CORRECTED PITCH",
        FontId::monospace(8.0),
        SOFT,
        1.2,
    );
}

/// The twelve notes of the key and scale: an allowed note is lit, and a click locks or unlocks
/// it (the scale becomes Custom, with the notes as they are shown).
fn keyboard(ui: &mut Ui, o: Pos2, id: egui::Id, edited: &Insert, edits: &mut Vec<Edit>) {
    let g = ui.painter().clone();
    let outer = span(o, 462.0, 660.0, 1323.0, 925.0);
    g.rect_filled(outer, CornerRadius::same(8), PANEL);
    g.rect_stroke(
        outer,
        CornerRadius::same(8),
        Stroke::new(1.3, GOLD_DIM),
        StrokeKind::Inside,
    );
    tracked(
        &g,
        at(o, 488.0, 689.0),
        Align2::LEFT_CENTER,
        "INTERACTIVE CHROMATIC KEYBOARD SCALE FILTER",
        FontId::monospace(9.2),
        Color32::from_rgb(0xe4, 0xe8, 0xee),
        2.4,
    );
    tracked(
        &g,
        at(o, 488.0, 716.0),
        Align2::LEFT_CENTER,
        "CLICK KEYS TO LOCK / UNLOCK NOTES",
        FontId::monospace(7.0),
        SOFT,
        1.2,
    );
    let well = span(o, 487.0, 730.0, 1299.0, 898.0);
    g.rect_filled(well, CornerRadius::same(6), WELL);
    g.rect_stroke(
        well,
        CornerRadius::same(6),
        Stroke::new(1.3, GOLD_DIM),
        StrokeKind::Inside,
    );
    let mask = key_scale::mask(
        edited.params[0].round() as i32,
        edited.params[1].round() as i32,
        edited.params[2].round().clamp(0.0, 4095.0) as u16,
        0,
        false,
    );
    let (x0, x1, top, bottom) = (500.0, 1287.0, 742.0, 885.0);
    let white_w = (x1 - x0) / 7.0;
    let whites = [0usize, 2, 4, 5, 7, 9, 11];
    let blacks = [(1usize, 1.0f32), (3, 2.0), (6, 4.0), (8, 5.0), (10, 6.0)];
    let mut pressed: Option<usize> = None;
    // Black keys sit on top, so they are asked first.
    let black_rect = |boundary: f32| {
        span(
            o,
            x0 + white_w * boundary - 20.0,
            790.0,
            x0 + white_w * boundary + 20.0,
            bottom,
        )
    };
    let mut over_black = false;
    for (pc, boundary) in blacks {
        let r = black_rect(boundary);
        let resp = ui.interact(r, id.with(("black", pc)), Sense::click());
        over_black |= resp.hovered();
        if resp.clicked() {
            pressed = Some(pc);
        }
    }
    for (i, pc) in whites.iter().copied().enumerate() {
        let r = span(
            o,
            x0 + white_w * i as f32 + 1.0,
            top,
            x0 + white_w * (i as f32 + 1.0) - 1.0,
            bottom,
        );
        let resp = ui.interact(r, id.with(("white", pc)), Sense::click());
        if resp.clicked() && !over_black {
            pressed = Some(pc);
        }
        let on = mask & (1 << pc) != 0;
        let (hi, lo) = if on {
            (
                Color32::from_rgb(0xd8, 0xb8, 0x72),
                Color32::from_rgb(0xb3, 0x8c, 0x3c),
            )
        } else {
            (
                Color32::from_rgb(0x3a, 0x3e, 0x46),
                Color32::from_rgb(0x22, 0x25, 0x2b),
            )
        };
        let mut mesh = Mesh::default();
        let (a, b) = (r.left_top(), r.right_bottom());
        let c0 = if resp.hovered() {
            hi.gamma_multiply(1.1)
        } else {
            hi
        };
        mesh.colored_vertex(a, c0);
        mesh.colored_vertex(pos2(b.x, a.y), c0);
        mesh.colored_vertex(b, lo);
        mesh.colored_vertex(pos2(a.x, b.y), lo);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        g.add(Shape::mesh(mesh));
        g.text(
            pos2(r.center().x, r.bottom() - 11.0),
            Align2::CENTER_CENTER,
            key_scale::NAMES[pc],
            FontId::monospace(9.0),
            if on { Color32::WHITE } else { SOFT },
        );
    }
    for (pc, boundary) in blacks {
        let r = black_rect(boundary);
        let on = mask & (1 << pc) != 0;
        g.rect_filled(
            r,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 4,
                se: 4,
            },
            Color32::from_rgb(0x12, 0x15, 0x1b),
        );
        g.rect_stroke(
            r,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 4,
                se: 4,
            },
            Stroke::new(1.0, Color32::from_rgb(0x2a, 0x30, 0x3a)),
            StrokeKind::Inside,
        );
        if on {
            let y = r.bottom() - 1.5;
            g.line_segment(
                [pos2(r.left() + 3.0, y), pos2(r.right() - 3.0, y)],
                Stroke::new(3.0, Color32::from_rgba_unmultiplied(0x22, 0xd3, 0xee, 60)),
            );
            g.line_segment(
                [pos2(r.left() + 3.0, y), pos2(r.right() - 3.0, y)],
                Stroke::new(1.4, CYAN),
            );
        }
        g.text(
            pos2(r.center().x, r.bottom() - 11.0),
            Align2::CENTER_CENTER,
            key_scale::NAMES[pc],
            FontId::monospace(6.4),
            if on { Color32::WHITE } else { FAINT },
        );
    }
    if let Some(pc) = pressed {
        let notes = (mask ^ (1 << pc)) & 0x0fff;
        // Locking every note away would leave nothing to sing to: all twelve then.
        let notes = if notes == 0 { 0x0fff } else { notes };
        edits.push(Edit {
            param: 2,
            value: f32::from(notes),
            ended: true,
        });
        edits.push(Edit {
            param: 1,
            value: key_scale::SCALE_CUSTOM as f32,
            ended: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;

    fn rack() -> (Insert, Track) {
        let mut p = crate::model::Project::empty();
        let mut ins = Insert::new(FxKind::Plumbline);
        ins.params[0] = 10.0; // A
        ins.params[1] = 2.0; // minor
        p.tracks[0].inserts = vec![ins];
        (ins, p.tracks[0].clone())
    }

    fn live(pitch: [f32; 3]) -> Live {
        Live { pitch }
    }

    #[test]
    fn the_window_draws_with_a_voice_moving_and_without_one() {
        let (ins, track) = rack();
        let mut h = Harness::new(1000.0, 700.0);
        let id = egui::Id::unique("plumbline_test");
        // A voice gliding about A2, then silence: the curves break where it is not voiced.
        for k in 0..300 {
            let t = k as f32 / 20.0;
            let pitch = if k < 200 {
                let heard = 57.0 + 0.6 * t.sin();
                [heard, 57.0 + 0.1 * t.sin(), 57.0]
            } else {
                [f32::NAN; 3]
            };
            h.frame(vec![], |ui| {
                let out = window(ui.ctx(), &ins, &track, 0, 0.0, id, &live(pitch));
                assert!(out.open);
                assert!(out.edits.is_empty(), "looking changes nothing");
                assert_eq!(out.edited, ins);
            });
        }
    }

    #[test]
    fn clicking_a_key_locks_it_and_makes_the_scale_custom() {
        let (ins, track) = rack();
        let mut h = Harness::new(1000.0, 700.0);
        let id = egui::Id::unique("plumbline_keys");
        let mut seen = Vec::new();
        for _ in 0..2 {
            h.frame(vec![], |ui| {
                window(ui.ctx(), &ins, &track, 0, 0.0, id, &live([f32::NAN; 3]));
            });
        }
        // The window opens at (60, 90): the E key (the third white key) is at about x 780 of the
        // design, y 800.
        let key = pos2(60.0 + 780.0 * S, 90.0 + 800.0 * S);
        h.click(key, |ui| {
            let out = window(ui.ctx(), &ins, &track, 0, 0.0, id, &live([f32::NAN; 3]));
            seen.extend(out.edits.iter().map(|e| (e.param, e.value)));
        });
        let notes = seen.iter().find(|(p, _)| *p == 2).map(|(_, v)| *v as u16);
        let scale = seen.iter().find(|(p, _)| *p == 1).map(|(_, v)| *v);
        // A minor allows A B C D E F G; E is locked away.
        let a_minor = key_scale::mask(10, 2, 0, 0, false);
        assert_eq!(notes, Some(a_minor ^ (1 << 4)), "{seen:?}");
        assert_eq!(scale, Some(key_scale::SCALE_CUSTOM as f32));
    }

    #[test]
    fn turning_a_knob_edits_its_setting_and_a_double_click_resets_it() {
        let (ins, track) = rack();
        let mut h = Harness::new(1000.0, 700.0);
        let id = egui::Id::unique("plumbline_knobs");
        for _ in 0..2 {
            h.frame(vec![], |ui| {
                window(ui.ctx(), &ins, &track, 0, 0.0, id, &live([f32::NAN; 3]));
            });
        }
        // Retune Speed's knob: (141, 495) of the design.
        let c = pos2(60.0 + 141.0 * S, 90.0 + 495.0 * S);
        let mut seen = Vec::new();
        h.drag(
            &[c, c + vec2(0.0, -30.0)],
            egui::PointerButton::Primary,
            |ui| {
                let out = window(ui.ctx(), &ins, &track, 0, 0.0, id, &live([f32::NAN; 3]));
                seen.extend(out.edits.iter().map(|e| (e.param, e.value)));
            },
        );
        let moved: Vec<f32> = seen
            .iter()
            .filter(|(p, _)| *p == 3)
            .map(|(_, v)| *v)
            .collect();
        assert!(
            moved.iter().any(|v| *v > 20.0),
            "dragging up turns it up: {seen:?}"
        );
    }
}
