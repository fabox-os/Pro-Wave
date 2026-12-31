//! Mixer (Logic Pro: Mixer in the main window): local toolbar, row labels and channel strips
//! with Setting, Gain Reduction, EQ, Input, Audio FX, Sends, Output, Group, Automation, Pan,
//! dB readouts, fader with scale, stereo meter, M/S and the coloured name label.
//!
//! Works today: fader, pan, mute, solo (all reach the engine), real post-fader meters with
//! peak hold, strip selection, Single/Tracks/All, the strip-type filters, scrolling; the Audio
//! FX slots (pick an effect, open its window, bypass, reorder), the Gain Reduction meter and
//! the EQ curve, Sends to buses (with Sends on Faders) and the Aux strips that play them, and
//! the Automation modes (Read, Touch, Latch, Write) with the Automation editor. Groups are
//! drawn but not functional yet.
//!
//! [`channel_strip`] is also used by the Inspector's two strips.
use crate::i18n::{tr, trf};
use crate::model::{AutoMode, AutoTarget, Insert, Project, SendSlot, TrackKind, MAX_SENDS};
use crate::plugin_ui_prefs::PluginUiMode;
use crate::widgets::{
    back_chevron, menu_title, popup_button, stroke, todo_item, BLUE, TEXT, TEXT_DIM,
};
use crate::UiState;
use egui::{
    pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
};
use std::collections::HashMap;

const TOOLBAR_H: f32 = 30.0;
/// The buses the Output menu lists (Logic's 256 are in the project; the menu shows the first).
const MENU_BUSES: u16 = 32;
const LABEL_W: f32 = 88.0;
const GAP: f32 = 2.0;
/// The strip's bottom block: the 2-point inset, the M/S buttons (26 points above the bottom)
/// and the name label (22 points).
const STRIP_FOOTER_H: f32 = 50.0;
/// The shortest fader that still shows its scale and has a useful travel. A shorter one is
/// what a too-short Mixer panel left on screen (see [`min_panel_height`]).
const MIN_FADER_H: f32 = 72.0;

const TOOLBAR_BG: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x3c);
const MIXER_BG: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
const STRIP_BG: Color32 = Color32::from_rgb(0x3e, 0x3e, 0x3e);
const STRIP_SEL: Color32 = Color32::from_rgb(0x4d, 0x4d, 0x4d);
const SLOT_EMPTY: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x2c);
const SLOT_GRAY: Color32 = Color32::from_rgb(0x55, 0x55, 0x55);
const PLUGIN_BLUE: Color32 = Color32::from_rgb(0x36, 0x6f, 0xd2);
/// A plug-in in a project that is not installed here: its slot keeps its name and passes the
/// sound through, and the orange says so.
pub const PLUGIN_NOT_FOUND: Color32 = Color32::from_rgb(0xe0, 0x8a, 0x1c);
/// A strip that makes no sound (muted, or another track is soloed): instruments, plug-ins
/// and sends turn grey, and so do the meters.
const PLUGIN_OFF: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a);
const METER_OFF: Color32 = Color32::from_rgb(0x70, 0x70, 0x70);
const READ_GREEN: Color32 = Color32::from_rgb(0x6c, 0xd0, 0x5a);
const MUTE_ON: Color32 = Color32::from_rgb(0x3b, 0x8c, 0xe6);
const SOLO_ON: Color32 = Color32::from_rgb(0xe6, 0xc2, 0x2e);
const OUT_PURPLE: Color32 = Color32::from_rgb(0x8a, 0x3f, 0xc8);
const MASTER_PINK: Color32 = Color32::from_rgb(0xb0, 0x3c, 0x9a);

/// Fader/meter scale marks in dB, top to bottom (Logic's channel strip scale).
const SCALE: [f32; 11] = [
    6.0, 3.0, 0.0, -3.0, -6.0, -10.0, -15.0, -20.0, -30.0, -40.0, -60.0,
];
pub(crate) const FILTERS: [&str; 8] = [
    "Audio",
    "Inst",
    "Aux",
    "Bus",
    "Input",
    "Output",
    "Master/VCA",
    "MIDI",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MixerMode {
    Single,
    Tracks,
    All,
}

pub struct MixerView {
    pub mode: MixerMode,
    /// Visibility per strip type, in `FILTERS` order.
    pub filters: [bool; 8],
    pub wide: bool,
    pub scroll_x: f32,
    /// Peak hold per strip (linear), shared with the Inspector strips.
    pub peak_hold: HashMap<StripKey, f32>,
    /// The effect whose window is open: (track, slot).
    pub fx_window: Option<(usize, usize)>,
    /// The Automation editor window.
    pub auto_editor: crate::automation::AutoEditor,
    /// Sends on Faders: the bus whose send levels the faders set.
    pub sends_on_faders: Option<u16>,
    /// Edit > Copy Channel Strip.
    pub copied: Option<CopiedStrip>,
    /// The audio input device that the Input slots choose from.
    pub inputs: crate::audio_rec::InputChoice,
    /// The text in a hosted plug-in window's parameter search field (see `fx_ui`).
    pub plugin_search: String,
    /// The saved view for hosted plug-ins: sliders (the portable default) or their own editor.
    pub(crate) preferred_plugin_ui: PluginUiMode,
    /// A one-off view chosen from an insert's menu, overriding the saved preference until Open.
    pub(crate) plugin_view_override: Option<PluginUiMode>,
    /// The hosted plug-in whose own window was asked for (see `fx_ui`).
    pub plugin_editor: Option<crate::fx_ui::EditorWindow>,
}

impl MixerView {
    /// A slot's editor is always opened with a fresh view when the user explicitly selects it.
    /// In particular, replacing an insert must not inherit the previous plug-in's search or
    /// Controls/Editor choice, or leave its own window open behind the replacement.
    fn open_effect(&mut self, strip: usize, slot: usize, controls: bool) {
        crate::fx_ui::forget_editor(self, None);
        self.fx_window = Some((strip, slot));
        // Controls shows the sliders; Open follows the chosen plug-in view.
        self.plugin_view_override = controls.then_some(PluginUiMode::Sliders);
        self.plugin_search.clear();
    }

    /// Whether a hosted plug-in shows its Controls view (sliders) rather than its own window.
    pub(crate) fn shows_controls(&self) -> bool {
        self.plugin_view_override
            .unwrap_or(self.preferred_plugin_ui)
            == PluginUiMode::Sliders
    }
}

/// A channel strip's effects, sends, level and pan, as Copy Channel Strip keeps them.
#[derive(Clone)]
pub struct CopiedStrip {
    inserts: Vec<Insert>,
    sends: Vec<SendSlot>,
    volume_db: f32,
    pan: f32,
}

impl MixerView {
    /// A mixer whose hosted plug-ins open in `mode`, with no one-off view chosen yet.
    pub(crate) fn with_plugin_ui(mode: PluginUiMode) -> Self {
        Self {
            preferred_plugin_ui: mode,
            plugin_view_override: None,
            ..Self::unconfigured()
        }
    }

    /// The fields that do not depend on the saved plug-in view.
    fn unconfigured() -> Self {
        Self {
            mode: MixerMode::Tracks,
            filters: [true; 8],
            wide: false,
            scroll_x: 0.0,
            peak_hold: HashMap::new(),
            fx_window: None,
            auto_editor: Default::default(),
            sends_on_faders: None,
            copied: None,
            inputs: crate::audio_rec::InputChoice::default(),
            plugin_search: String::new(),
            preferred_plugin_ui: PluginUiMode::default(),
            plugin_view_override: None,
            plugin_editor: None,
        }
    }
}

impl Default for MixerView {
    fn default() -> Self {
        Self::with_plugin_ui(crate::plugin_ui_prefs::load())
    }
}

/// Live meter values handed in by the app each frame.
#[derive(Default)]
pub struct Meters {
    pub tracks: Vec<(f32, f32)>,
    /// Gain reduction in dB of each track's compressors.
    pub reduction: Vec<f32>,
    /// Level going into each track's Space Designer (linear).
    pub fx_input: Vec<f32>,
    /// What each track's pitch corrector last heard, made and aimed at (MIDI notes; NaN: none).
    pub pitch: Vec<[f32; 3]>,
    /// Gain reduction in dB and Space Designer input level of the Stereo Out strip's effects.
    pub master_reduction: f32,
    pub master_fx_input: f32,
    pub master: (f32, f32),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StripKey {
    Track(usize),
    StereoOut,
    Master,
}

fn id(ns: &'static str, key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique((ns, key))
}

/// 0 (bottom, -60 dB and below) .. 1 (top, +6 dB).
pub(crate) fn db_to_frac(db: f32) -> f32 {
    if db >= SCALE[0] {
        return 1.0;
    }
    let n = SCALE.len() - 1;
    for i in 0..n {
        let (hi, lo) = (SCALE[i], SCALE[i + 1]);
        if db <= hi && db >= lo {
            let idx = i as f32 + (hi - db) / (hi - lo);
            return 1.0 - idx / n as f32;
        }
    }
    0.0
}

pub(crate) fn frac_to_db(f: f32) -> f32 {
    let n = SCALE.len() - 1;
    let idx = ((1.0 - f.clamp(0.0, 1.0)) * n as f32).min(n as f32 - 1e-4);
    let i = idx.floor() as usize;
    SCALE[i] + (SCALE[i + 1] - SCALE[i]) * (idx - i as f32)
}

pub(crate) fn lin_to_db(x: f32) -> f32 {
    if x <= 1e-6 {
        -120.0
    } else {
        20.0 * x.log10()
    }
}

/// Shortens `text` with a trailing "…" so it fits in `max_w` (Logic truncates strip names).
pub fn elide(g: &Painter, text: &str, font: &FontId, max_w: f32) -> String {
    let width = |t: &str| {
        g.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if width(text) <= max_w {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + "…";
        if width(&candidate) <= max_w {
            return candidate;
        }
    }
    String::new()
}

fn slot(g: &Painter, r: Rect, text: &str, fill: Color32, color: Color32) {
    g.rect_filled(r, 3.0, fill);
    if !text.is_empty() {
        let font = FontId::proportional(10.5);
        let shown = elide(g, text, &font, r.width() - 6.0);
        g.text(r.center(), Align2::CENTER_CENTER, shown, font, color);
    }
}

/// The name of an empty slot, as Logic writes it in the inspector's channel strips ("Audio FX",
/// "Sends", "Group"): the Mixer has these in its label column, the inspector has no column.
fn caption(g: &Painter, r: Rect, text: &str) {
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(10.0),
        TEXT_DIM,
    );
}

fn small_button(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    id: egui::Id,
    label: &str,
    on: bool,
    on_col: Color32,
) -> bool {
    small_button_resp(ui, g, r, id, label, on, on_col, false).clicked()
}

/// [`small_button`], giving the response for a menu on it, and with `marked` a bar under the
/// legend (a Solo key of a track with Solo Safe).
#[allow(clippy::too_many_arguments)]
fn small_button_resp(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    id: egui::Id,
    label: &str,
    on: bool,
    on_col: Color32,
    marked: bool,
) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click());
    if let Some(text) = crate::tooltips::button_tip(label) {
        resp.clone().on_hover_text(tr(text));
    }
    g.rect_filled(r, 3.0, if on { on_col } else { SLOT_GRAY });
    let txt = if on && on_col == SOLO_ON {
        Color32::BLACK
    } else {
        Color32::from_gray(0xe8)
    };
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.5),
        txt,
    );
    if marked {
        crate::widgets::legend_bar(g, r.center(), 10.5, txt);
    }
    resp
}

/// The strip's EQ thumbnail: the curve of its Channel EQ (`params`), or just "EQ" without one.
fn eq_thumb(
    g: &Painter,
    r: Rect,
    eq: Option<(prowave_engine::FxKind, [f32; prowave_engine::MAX_FX_PARAMS])>,
) {
    g.rect_filled(r, 3.0, Color32::from_gray(0x24));
    g.rect_stroke(
        r,
        3.0,
        Stroke::new(1.0, Color32::from_gray(0x1a)),
        StrokeKind::Inside,
    );
    if let Some((kind, params)) = eq {
        let n = 24;
        let freqs: Vec<f32> = (0..=n)
            .map(|i| 20.0 * 1000f32.powf(i as f32 / n as f32))
            .collect();
        let curve = prowave_engine::response_db(kind, params, &freqs, 48_000.0);
        let pts: Vec<_> = curve
            .iter()
            .enumerate()
            .map(|(i, db)| {
                pos2(
                    r.left() + 3.0 + i as f32 / n as f32 * (r.width() - 6.0),
                    r.center().y - db.clamp(-18.0, 18.0) / 18.0 * (r.height() / 2.0 - 3.0),
                )
            })
            .collect();
        g.add(Shape::line(
            pts,
            Stroke::new(1.2, Color32::from_rgb(0x8a, 0xb8, 0xf0)),
        ));
    } else {
        g.text(
            r.center(),
            Align2::CENTER_CENTER,
            "EQ",
            FontId::proportional(10.0),
            TEXT_DIM,
        );
    }
}

/// What a fader or knob did this frame.
#[derive(Default, Clone, Copy)]
struct Moved {
    /// The new value, when it was dragged or double-clicked.
    value: Option<f32>,
    /// The gesture began / ended (a double click is both).
    started: bool,
    stopped: bool,
}

/// The pan knob at `c` showing `value` (-1..1); drag it, or double-click for the centre. Not
/// moved when `editable` is false (the strip plays its automation, or has no pan).
fn pan_knob(
    ui: &Ui,
    g: &Painter,
    c: egui::Pos2,
    id: egui::Id,
    value: f32,
    editable: bool,
) -> Moved {
    let r = Rect::from_center_size(c, vec2(26.0, 26.0));
    let mut out = Moved::default();
    if editable {
        let resp = ui.interact(r, id, Sense::click_and_drag());
        if resp.dragged() {
            out.value = Some((value - resp.drag_delta().y * 0.01).clamp(-1.0, 1.0));
        }
        if resp.double_clicked() {
            out.value = Some(0.0);
            out.started = true;
            out.stopped = true;
        }
        out.started |= resp.drag_started();
        out.stopped |= resp.drag_stopped();
    }
    crate::widgets::draw_knob(g, c, 12.0, value);
    out
}

/// Logic-style meter colour for a level in dB: green, yellow from -6 dB, red above 0 dB.
pub(crate) fn meter_colour(db: f32) -> Color32 {
    if db > 0.0 {
        Color32::from_rgb(0xe8, 0x3a, 0x2c)
    } else if db > -6.0 {
        Color32::from_rgb(0xe6, 0xc8, 0x2a)
    } else {
        Color32::from_rgb(0x34, 0xc2, 0x3e)
    }
}

/// Fader (scale + slot + cap) and stereo meter with peak-hold lines, laid out like Logic's
/// channel strip: fader scale on the left, the cap, the meter scale numbers, then L/R bars.
/// Returns the new fader value in dB when it was dragged or double-clicked.
#[allow(clippy::too_many_arguments)]
fn fader_and_meter(
    ui: &Ui,
    g: &Painter,
    area: Rect,
    id: egui::Id,
    db: f32,
    editable: bool,
    peaks: (f32, f32),
    inactive: bool,
) -> Moved {
    let top = area.top() + 8.0;
    let bottom = area.bottom() - 6.0;
    let h = (bottom - top).max(1.0);
    let y_of = |f: f32| bottom - f * h;
    let w = area.width();
    let scale_col = Color32::from_gray(0x8e);
    // Scale numbers were too small to read at 6.5 pt; 8 pt keeps them legible on every strip.
    let tiny = FontId::proportional(8.0);

    // Columns, proportional to the strip width (Logic: fader left of centre, meter right).
    let fader_x = area.left() + (w * 0.30).max(22.0);
    let num_x = area.left() + w * 0.56;
    // Wide strips get wider bars; narrow strips keep 5 px so both still fit.
    let bar_w = if w >= 80.0 { 6.0 } else { 5.0 };
    let meter_left = (area.left() + w * 0.66).min(area.right() - 2.0 * bar_w - 6.0);

    // Fader scale: tick marks with small numbers, left of the slot.
    for mark in SCALE {
        let y = y_of(db_to_frac(mark));
        let tick_len = if mark == 0.0 { 10.0 } else { 6.0 };
        let tx = fader_x - 3.0;
        g.line_segment(
            [pos2(tx - tick_len, y), pos2(tx, y)],
            Stroke::new(1.0, scale_col),
        );
        if w >= 70.0 {
            g.text(
                pos2(tx - tick_len - 2.0, y),
                Align2::RIGHT_CENTER,
                format!("{}", mark.abs() as i32),
                tiny.clone(),
                scale_col,
            );
        }
        // Meter scale numbers between the fader and the meter.
        g.text(
            pos2(num_x, y),
            Align2::CENTER_CENTER,
            format!("{}", mark.abs() as i32),
            tiny.clone(),
            scale_col,
        );
    }

    // Fine minor scale lines, only when the fader has enough vertical space.
    // The positions use the same nonlinear decibel mapping as the major ticks.
    for pair in SCALE.windows(2) {
        let start = y_of(db_to_frac(pair[0]));
        let end = y_of(db_to_frac(pair[1]));
        let sections = (((end - start).abs() / 5.0).floor() as usize).clamp(1, 6);
        for n in 1..sections {
            let frac = n as f32 / sections as f32;
            let y = start + (end - start) * frac;
            g.line_segment(
                [pos2(fader_x - 7.0, y), pos2(fader_x - 3.0, y)],
                Stroke::new(0.7, Color32::from_gray(0x75)),
            );
        }
    }

    // A narrow straight fader slot, with the 0 dB tick extending to its left.
    let slot = Rect::from_min_max(pos2(fader_x - 2.0, top), pos2(fader_x + 2.0, bottom));
    g.rect_filled(slot, 0.2, Color32::from_gray(0x24));
    g.line_segment(
        [pos2(slot.left(), top), pos2(slot.left(), bottom)],
        Stroke::new(0.9, Color32::from_gray(0x60)),
    );
    let unity_y = y_of(db_to_frac(0.0));
    g.line_segment(
        [pos2(fader_x - 12.0, unity_y), pos2(slot.left(), unity_y)],
        Stroke::new(1.2, Color32::from_gray(0xe4)),
    );

    // Meter bars with peak-hold lines (hold falls back at 12 dB/s).
    let hold_id = id.with("hold");
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    let mut hold: (f32, f32) = ui
        .ctx()
        .data(|d| d.get_temp(hold_id).unwrap_or((-120.0, -120.0)));
    let levels = (lin_to_db(peaks.0), lin_to_db(peaks.1));
    hold.0 = levels.0.max(hold.0 - 12.0 * dt);
    hold.1 = levels.1.max(hold.1 - 12.0 * dt);
    ui.ctx().data_mut(|d| d.insert_temp(hold_id, hold));
    // One dark housing holds both bars (Logic draws L and R side by side in one well).
    let housing = Rect::from_min_max(
        pos2(meter_left - 2.0, top - 1.0),
        pos2(meter_left + 2.0 * bar_w + 3.0, bottom + 1.0),
    );
    g.rect_filled(housing, 2.5, Color32::from_gray(0x10));
    g.rect_stroke(
        housing,
        2.5,
        Stroke::new(1.0, Color32::from_gray(0x2e)),
        StrokeKind::Inside,
    );
    for (i, (lvl, hd)) in [(levels.0, hold.0), (levels.1, hold.1)]
        .into_iter()
        .enumerate()
    {
        let x0 = meter_left + i as f32 * (bar_w + 1.0);
        let bar = Rect::from_min_max(pos2(x0, top), pos2(x0 + bar_w, bottom));
        g.rect_filled(bar, 0.5, Color32::from_gray(0x08));
        let f = db_to_frac(lvl);
        if f > 0.0 {
            let bands = [(-120.0f32, -6.0f32), (-6.0, 0.0), (0.0, 12.0)];
            for (lo, hi) in bands {
                let (fa, fb) = (db_to_frac(lo), db_to_frac(hi).min(f));
                if fb > fa {
                    let seg =
                        Rect::from_min_max(pos2(bar.left(), y_of(fb)), pos2(bar.right(), y_of(fa)));
                    let col = if inactive {
                        METER_OFF
                    } else {
                        meter_colour((lo + hi) * 0.5)
                    };
                    g.rect_filled(seg, 0.0, col);
                    // Lit left edge, like the LED column in Logic.
                    g.rect_filled(
                        Rect::from_min_max(seg.min, pos2(seg.left() + bar_w * 0.4, seg.bottom())),
                        0.0,
                        col.lerp_to_gamma(Color32::WHITE, 0.28),
                    );
                }
            }
            // Thin dark gaps every few pixels make the bar look segmented.
            let mut y = bottom - 2.0;
            while y > y_of(f) {
                g.line_segment(
                    [pos2(bar.left(), y), pos2(bar.right(), y)],
                    Stroke::new(0.8, Color32::from_black_alpha(110)),
                );
                y -= 2.5;
            }
        }
        if hd > -60.0 {
            let y = y_of(db_to_frac(hd));
            g.line_segment(
                [pos2(bar.left(), y), pos2(bar.right(), y)],
                Stroke::new(
                    1.5,
                    if inactive {
                        METER_OFF
                    } else {
                        meter_colour(hd)
                    }
                    .lerp_to_gamma(Color32::WHITE, 0.4),
                ),
            );
        }
    }
    if levels.0 > -60.0 || levels.1 > -60.0 || hold.0 > -60.0 || hold.1 > -60.0 {
        crate::redraw::next_frame(ui.ctx());
    }

    // The cap has a taller satin-metal face and a recessed black index stripe.
    let cap_y = y_of(db_to_frac(db));
    let cap = Rect::from_center_size(pos2(fader_x, cap_y), vec2(15.0, 31.0));
    let mut out = Moved::default();
    if editable {
        let hit = Rect::from_min_max(
            pos2(fader_x - 14.0, top - 17.0),
            pos2(fader_x + 14.0, bottom + 17.0),
        );
        let resp = ui.interact(hit, id, Sense::click_and_drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if resp.dragged() {
            let f = db_to_frac(db) - resp.drag_delta().y / h;
            out.value = Some(frac_to_db(f).clamp(-60.0, 6.0));
        }
        if resp.double_clicked() {
            out.value = Some(0.0);
            out.started = true;
            out.stopped = true;
        }
        out.started |= resp.drag_started();
        out.stopped |= resp.drag_stopped();
    }
    draw_fader_cap(g, cap);
    out
}

/// A tall, narrow satin-grey slider, with fine horizontal ribs and an exact centre mark.
/// Drawn in code, not from an image asset. The proportions match the surrounding
/// compact console: a flat cap, straight sides, and no coloured hover decoration.
fn draw_fader_cap(g: &Painter, cap: Rect) {
    // All volume caps share the identical dark satin-grey metal, including
    // automation-locked and hovered strips. Editability affects interaction only.
    let grey = Color32::from_gray;
    g.rect_filled(
        cap.translate(vec2(0.7, 1.8)),
        1.3,
        Color32::from_black_alpha(95),
    );
    g.rect_filled(cap, 1.2, grey(0x54));
    let face = cap.shrink(0.6);
    let mut metal = egui::Mesh::default();
    // Two continuous brushed surfaces, darker above and brighter below the index.
    let shades = [
        (0.0, 0x88),
        (0.12, 0x78),
        (0.17, 0x6b),
        (0.47, 0x50),
        (0.50, 0x48),
        (0.53, 0x72),
        (0.85, 0x80),
        (0.98, 0x65),
        (1.0, 0x59),
    ];
    for (f, shade) in shades {
        let y = face.top() + f * face.height();
        metal.colored_vertex(pos2(face.left(), y), grey(shade));
        metal.colored_vertex(pos2(face.right(), y), grey(shade.saturating_sub(5)));
    }
    for i in 0..(shades.len() as u32 - 1) {
        let n = 2 * i;
        metal.add_triangle(n, n + 1, n + 2);
        metal.add_triangle(n + 1, n + 3, n + 2);
    }
    g.add(Shape::mesh(metal));
    // Fine, shallow machining grooves run the width of the face.
    for offset in [-10.0, -8.0, -6.0, -4.0, -2.0, 2.0, 4.0, 6.0, 8.0, 10.0] {
        let y = cap.center().y + offset;
        let l = face.left() + 0.4;
        let r = face.right() - 0.4;
        g.line_segment(
            [pos2(l, y), pos2(r, y)],
            Stroke::new(0.5, Color32::from_black_alpha(30)),
        );
        g.line_segment(
            [pos2(l, y + 0.65), pos2(r, y + 0.65)],
            Stroke::new(0.45, Color32::from_white_alpha(26)),
        );
    }
    let y = cap.center().y;
    g.line_segment(
        [pos2(face.left(), y), pos2(face.right(), y)],
        Stroke::new(1.0, grey(0x42)),
    );
    g.line_segment(
        [pos2(face.left(), y + 0.8), pos2(face.right(), y + 0.8)],
        Stroke::new(0.5, grey(0x89)),
    );
    g.rect_stroke(cap, 1.2, Stroke::new(0.65, grey(0x36)), StrokeKind::Inside);
    g.line_segment(
        [
            pos2(cap.left() + 1.0, cap.top() + 0.8),
            pos2(cap.right() - 1.0, cap.top() + 0.8),
        ],
        Stroke::new(0.7, grey(0x9a)),
    );
}

/// Vertical positions of the strip rows (shared by every strip so rows line up).
pub struct Rows {
    setting: f32,
    gain_red: f32,
    eq: f32,
    input: f32,
    fx: f32,
    fx_rows: usize,
    sends: f32,
    send_rows: usize,
    output: f32,
    group: f32,
    automation: f32,
    pan: f32,
    db: f32,
    fader_top: f32,
}

pub fn rows(top: f32, fx_rows: usize, send_rows: usize) -> Rows {
    let fx_rows = fx_rows.max(2);
    let send_rows = send_rows.clamp(1, MAX_SENDS);
    let setting = top + 6.0;
    let gain_red = setting + 20.0;
    let eq = gain_red + 12.0;
    let input = eq + 28.0;
    let fx = input + 22.0;
    let sends = fx + fx_rows as f32 * 17.0 + 4.0;
    let output = sends + send_rows as f32 * 17.0 + 3.0;
    let group = output + 20.0;
    let automation = group + 20.0;
    let pan = automation + 22.0;
    let db = pan + 30.0;
    Rows {
        setting,
        gain_red,
        eq,
        input,
        fx,
        fx_rows,
        sends,
        send_rows,
        output,
        group,
        automation,
        pan,
        db,
        fader_top: db + 18.0,
    }
}

/// Audio FX rows needed so every strip in `keys` fits (inserts + one empty slot).
pub fn fx_rows_for(p: &Project, keys: &[StripKey]) -> usize {
    keys.iter()
        .map(|k| match k {
            StripKey::Track(i) => p.tracks.get(*i).map_or(0, |t| t.inserts.len()),
            StripKey::StereoOut => p.master_inserts.len(),
            StripKey::Master => 0,
        })
        .max()
        .unwrap_or(0)
        + 1
}

/// Send slots needed so every strip in `keys` fits (its sends + one empty slot).
pub fn send_rows_for(p: &Project, keys: &[StripKey]) -> usize {
    keys.iter()
        .map(|k| match k {
            StripKey::Track(i) => p.tracks.get(*i).map_or(0, |t| t.sends.len()),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
        + 1
}

/// The strips the mixer shows, in order: the tracks (or only the selected one), then the
/// Stereo Out and the Master when their filter buttons are on.
fn strip_keys(p: &Project, v: &MixerView) -> Vec<StripKey> {
    let mut keys: Vec<StripKey> = if p.tracks.is_empty() {
        Vec::new()
    } else {
        match v.mode {
            MixerMode::Single => vec![StripKey::Track(p.selected_track.min(p.tracks.len() - 1))],
            MixerMode::Tracks | MixerMode::All => (0..p.tracks.len())
                .filter(|i| strip_visible(p.tracks[*i].kind, &v.filters))
                .map(StripKey::Track)
                .collect(),
        }
    };
    if v.filters[5] {
        keys.push(StripKey::StereoOut);
    }
    if v.filters[6] && v.mode != MixerMode::Single {
        keys.push(StripKey::Master);
    }
    keys
}

/// How tall the Mixer's bottom panel must be for its channel strips to be whole: the toolbar,
/// the rows from Setting to dB, a fader of at least [`MIN_FADER_H`], and the M/S buttons and
/// name label at the bottom. A shorter panel cuts the fader off (issue #36).
pub fn min_panel_height(p: &Project, v: &MixerView) -> f32 {
    let keys = strip_keys(p, v);
    let r = rows(0.0, fx_rows_for(p, &keys), send_rows_for(p, &keys));
    TOOLBAR_H + r.fader_top + STRIP_FOOTER_H + MIN_FADER_H
}

/// The height of the Mixer's bottom panel when `room` points are left under the control bar:
/// about half the room, 500 at most (a taller panel would only stretch the faders and meters),
/// but never less than a whole strip needs. The panel never takes more than the room there is.
pub fn panel_height(room: f32, p: &Project, v: &MixerView) -> f32 {
    let usual = (room * 0.48).clamp(160.0, 500.0);
    usual.max(min_panel_height(p, v)).min(room.max(0.0))
}

/// The strip's send slots, one per row: the sends it has, then one empty slot to add another.
/// `x`, `w` and `top` place the rows (see [`Rows`]).
#[allow(clippy::too_many_arguments)]
fn send_slots(
    ui: &Ui,
    g: &Painter,
    area: Rect,
    top: f32,
    rows: usize,
    sends: &mut Vec<SendSlot>,
    uid: egui::Id,
    inactive: bool,
) {
    let mut remove = None;
    for k in 0..rows {
        let r = Rect::from_min_size(
            pos2(area.left(), top + k as f32 * 17.0),
            vec2(area.width(), 16.0),
        );
        if k < sends.len() {
            if !send_slot(ui, g, r, &mut sends[k], uid.with(k), inactive) {
                remove = Some(k);
            }
        } else if k == sends.len() && sends.len() < MAX_SENDS {
            let resp = ui.interact(r, uid.with(("empty", k)), Sense::click());
            slot(g, r, "", SLOT_EMPTY, TEXT);
            let mut picked = None;
            egui::Popup::menu(&resp).show(|ui| {
                ui.set_min_width(110.0);
                for b in 1..=8u16 {
                    if ui.button(trf("Bus {}", &[&b])).clicked() {
                        picked = Some(b);
                        ui.close();
                    }
                }
            });
            if let Some(bus) = picked {
                sends.push(SendSlot {
                    bus: Some(bus),
                    level: 0.5,
                    pre: false,
                });
            }
        }
    }
    if let Some(k) = remove {
        sends.remove(k);
    }
}

/// Logic's send slot: a blue "Bus N" button with a round level knob beside it. Click the slot
/// to pick a bus; the eye marks a pre-fader send. The engine copies the strip's signal to the
/// bus, where the Aux strip that listens to it plays it. Returns false when the user chose
/// "No Send".
fn send_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    send: &mut crate::model::SendSlot,
    uid: egui::Id,
    inactive: bool,
) -> bool {
    let Some(bus) = send.bus else {
        return false;
    };
    let mut keep = true;
    let knob_c = pos2(r.right() - 8.0, r.center().y);
    let slot_r = Rect::from_min_max(r.min, pos2(r.right() - 19.0, r.bottom()));
    let resp = ui.interact(slot_r, uid, Sense::click());
    slot(
        g,
        slot_r,
        &trf("Bus {}", &[&bus]),
        if inactive { PLUGIN_OFF } else { PLUGIN_BLUE },
        if inactive { TEXT_DIM } else { Color32::WHITE },
    );
    if send.pre {
        // The eye icon Logic shows on pre-fader sends.
        let c = pos2(slot_r.left() + 9.0, slot_r.center().y);
        g.circle_stroke(c, 4.5, Stroke::new(1.0, Color32::WHITE));
        g.circle_filled(c, 1.6, Color32::WHITE);
    }
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(130.0);
        for b in 1..=8u16 {
            if ui
                .selectable_label(send.bus == Some(b), trf("Bus {}", &[&b]))
                .clicked()
            {
                send.bus = Some(b);
                ui.close();
            }
        }
        ui.separator();
        if ui.selectable_label(send.pre, tr("Pre Fader")).clicked() {
            send.pre = !send.pre;
            ui.close();
        }
        if ui.button(tr("No Send")).clicked() {
            keep = false;
            ui.close();
        }
    });
    // Level knob: drag vertically; the indicator sweeps like a pan knob.
    let kresp = ui.interact(
        Rect::from_center_size(knob_c, vec2(16.0, 16.0)),
        uid.with("level"),
        Sense::click_and_drag(),
    );
    if kresp.dragged() {
        send.level = (send.level - kresp.drag_delta().y * 0.01).clamp(0.0, 1.0);
    }
    if kresp.double_clicked() {
        send.level = 0.0;
    }
    g.circle_filled(knob_c, 6.5, Color32::from_gray(0x5e));
    g.circle_stroke(knob_c, 6.5, Stroke::new(1.0, Color32::from_gray(0x26)));
    let a = -std::f32::consts::FRAC_PI_2 - 2.3 + send.level * 4.6;
    g.line_segment(
        [
            knob_c + vec2(a.cos(), a.sin()) * 2.0,
            knob_c + vec2(a.cos(), a.sin()) * 5.5,
        ],
        Stroke::new(1.4, Color32::WHITE),
    );
    keep
}

/// What the user chose in an Audio FX slot's menu.
enum InsertAct {
    Add(Insert),
    Replace(Insert),
    Remove,
    Bypass,
    Open,
    /// A hosted plug-in as its sliders (Logic: View > Controls) instead of its own window.
    Controls,
    Move(isize),
}

/// The number the effect window and the Audio FX menus use for the Stereo Out strip (no track
/// has it): its effects are `Project::master_inserts`.
pub const MASTER_STRIP: usize = usize::MAX;

/// The effects of strip `i` (a track, or [`MASTER_STRIP`]).
fn strip_inserts(p: &Project, i: usize) -> &[Insert] {
    if i == MASTER_STRIP {
        &p.master_inserts
    } else {
        p.tracks.get(i).map_or(&[], |t| &t.inserts)
    }
}

/// The fill of a filled Audio FX slot. Bypass or silence wins over a missing plug-in: a slot
/// that makes no sound is grey whether or not its plug-in is installed.
fn insert_fill(off: bool, missing: bool) -> Color32 {
    if off {
        PLUGIN_OFF
    } else if missing {
        PLUGIN_NOT_FOUND
    } else {
        PLUGIN_BLUE
    }
}

/// What the hover text of a slot whose plug-in is not installed says: that, and what the
/// project knows of the plug-in (its manufacturer and format).
fn missing_note(plugin: u32) -> String {
    let mut note = tr("Plug-in not found").to_string();
    if let Some(info) = crate::hosted_plugins::info(plugin) {
        let known: Vec<&str> = [info.vendor.as_str(), info.format.name()]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect();
        note.push('\n');
        note.push_str(&known.join(" \u{b7} "));
    }
    note
}

/// One Audio FX slot of track `i`: the effect in it (blue, grey when bypassed or silenced),
/// or the empty slot after the last. Click for the menu, double-click for the effect's window.
#[allow(clippy::too_many_arguments)]
fn insert_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    p: &mut Project,
    v: &mut MixerView,
    i: usize,
    k: usize,
    uid: egui::Id,
    inactive: bool,
) {
    let have = strip_inserts(p, i).get(k).copied();
    let count = strip_inserts(p, i).len();
    let blocked =
        have.is_some_and(|fx| fx.hosted != 0 && crate::hosted_plugins::blocked(fx.hosted));
    let off = blocked || have.is_some_and(|fx| inactive || fx.bypass);
    let missing =
        have.is_some_and(|fx| fx.hosted != 0 && crate::hosted_plugins::missing(fx.hosted));
    let ink = if off { TEXT_DIM } else { Color32::WHITE };
    match have {
        Some(fx) => slot(g, r, &fx.label(), insert_fill(off, missing), ink),
        None => slot(g, r, "", SLOT_EMPTY, TEXT),
    }
    if k > count || (have.is_none() && count >= prowave_engine::MAX_INSERTS) {
        return;
    }
    let resp = ui.interact(r, uid, Sense::click());
    if blocked {
        resp.clone().on_hover_text(tr("Disabled in Plugin Manager"));
    }
    if let (true, Some(fx)) = (missing, have) {
        resp.clone().on_hover_text(missing_note(fx.hosted));
    }
    if have.is_some() && resp.double_clicked() {
        v.open_effect(i, k, false);
    }
    let mut act = None;
    // Clicks inside the slot's menu keep it open; the items close it themselves when they are
    // chosen.
    crate::plugin_picker::popup(&resp).show(|ui| {
        if let Some(fx) = have {
            // An empty slot shows only the plug-in picker, which has its own width.
            ui.set_min_width(150.0);
            if ui.button(tr("Open")).clicked() {
                act = Some(InsertAct::Open);
                ui.close();
            }
            if fx.hosted != 0 && ui.button(tr("Controls")).clicked() {
                act = Some(InsertAct::Controls);
                ui.close();
            }
            if ui.selectable_label(fx.bypass, tr("Bypass")).clicked() {
                act = Some(InsertAct::Bypass);
                ui.close();
            }
            ui.add_enabled_ui(k > 0, |ui| {
                if ui.button(tr("Move Up")).clicked() {
                    act = Some(InsertAct::Move(-1));
                    ui.close();
                }
            });
            ui.add_enabled_ui(k + 1 < count, |ui| {
                if ui.button(tr("Move Down")).clicked() {
                    act = Some(InsertAct::Move(1));
                    ui.close();
                }
            });
            ui.separator();
            ui.menu_button(tr("Replace With"), |ui| {
                if let Some(pick) = crate::plugin_picker::show(ui) {
                    act = Some(InsertAct::Replace(pick_insert(pick)));
                    ui.close();
                }
            });
            if ui.button(tr("Remove")).clicked() {
                act = Some(InsertAct::Remove);
                ui.close();
            }
        } else if let Some(pick) = crate::plugin_picker::show(ui) {
            act = Some(InsertAct::Add(pick_insert(pick)));
        }
        // The menu stays open for clicks inside it (the search field), so a choice closes it.
        if act.is_some() {
            ui.close();
        }
    });
    if let Some(act) = act {
        apply_insert(p, v, i, k, act);
    }
}

/// A new effect for a picker choice: one of Pro Wave's own, or a hosted plug-in, which joins
/// the session's rack (`crate::hosted_plugins`).
fn pick_insert(pick: crate::plugin_picker::Pick) -> Insert {
    match pick {
        crate::plugin_picker::Pick::Effect(kind) => Insert::new(kind),
        crate::plugin_picker::Pick::Plugin(id) => Insert::new_plugin(id),
        crate::plugin_picker::Pick::Hosted(info) => {
            Insert::new_hosted(crate::hosted_plugins::add(&info, None))
        }
    }
}

/// Carries out what the user chose in the menu of Audio FX slot `k` of track `i`. Choices that
/// do not fit (a slot that is not there) do nothing.
fn apply_insert(p: &mut Project, v: &mut MixerView, i: usize, k: usize, act: InsertAct) {
    // The Stereo Out strip has effects but no automation lanes.
    let (inserts, mut auto) = if i == MASTER_STRIP {
        (&mut p.master_inserts, None)
    } else {
        let Some(t) = p.tracks.get_mut(i) else {
            return;
        };
        (&mut t.inserts, Some(&mut t.auto))
    };
    let filled = k < inserts.len();
    match act {
        InsertAct::Add(insert) => {
            if inserts.len() < prowave_engine::MAX_INSERTS {
                inserts.push(insert);
                v.open_effect(i, inserts.len() - 1, false);
            }
        }
        InsertAct::Replace(insert) if filled => {
            inserts[k] = insert;
            if let Some(a) = auto.as_mut() {
                a.insert_replaced(k);
            }
            v.open_effect(i, k, false);
        }
        InsertAct::Remove if filled => {
            inserts.remove(k);
            if let Some(a) = auto.as_mut() {
                a.insert_removed(k);
            }
            v.fx_window = match v.fx_window {
                Some((t, s)) if t == i && s == k => None,
                Some((t, s)) if t == i && s > k => Some((t, s - 1)),
                other => other,
            };
        }
        InsertAct::Bypass if filled => inserts[k].bypass = !inserts[k].bypass,
        InsertAct::Open | InsertAct::Controls if filled => {
            v.open_effect(i, k, matches!(act, InsertAct::Controls));
        }
        InsertAct::Move(d) if filled => {
            let to = k as isize + d;
            if to < 0 || to as usize >= inserts.len() {
                return;
            }
            let to = to as usize;
            inserts.swap(k, to);
            if let Some(a) = auto.as_mut() {
                a.insert_swapped(k, to);
            }
            if v.fx_window == Some((i, k)) {
                v.fx_window = Some((i, to));
            } else if v.fx_window == Some((i, to)) {
                v.fx_window = Some((i, k));
            }
        }
        _ => {}
    }
}

/// The colour of an automation mode's label in the strip.
fn mode_colour(mode: AutoMode, held: bool) -> Color32 {
    match mode {
        AutoMode::Off => TEXT_DIM,
        AutoMode::Read => READ_GREEN,
        AutoMode::Touch | AutoMode::Latch if held => Color32::from_rgb(0xff, 0xa8, 0x3c),
        AutoMode::Touch | AutoMode::Latch => Color32::from_rgb(0xe6, 0x9a, 0x2e),
        AutoMode::Write => Color32::from_rgb(0xff, 0x5a, 0x4a),
    }
}

/// The strip's Automation slot: the mode, in its colour. Click to pick the mode or open the
/// Automation editor.
fn automation_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    p: &mut Project,
    v: &mut MixerView,
    i: usize,
    uid: egui::Id,
) {
    let (mode, held) = (p.tracks[i].auto.mode, p.tracks[i].auto.held.is_some());
    slot(g, r, tr(mode.label()), SLOT_EMPTY, mode_colour(mode, held));
    let has_lane = !p.tracks[i].auto.volume.is_empty() || !p.tracks[i].auto.pan.is_empty();
    if has_lane {
        // A small dot: this strip has automation.
        g.circle_filled(
            pos2(r.left() + 7.0, r.center().y),
            2.0,
            mode_colour(mode, held),
        );
    }
    let resp = ui.interact(r, uid, Sense::click());
    let mut picked = None;
    let mut open_editor = false;
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(150.0);
        for m in AutoMode::ALL {
            if ui.selectable_label(m == mode, tr(m.label())).clicked() {
                picked = Some(m);
                ui.close();
            }
        }
        ui.separator();
        if ui.button(tr("Show Automation")).clicked() {
            open_editor = true;
            ui.close();
        }
    });
    if let Some(m) = picked {
        let beat = p.position_beats;
        crate::automation::set_mode(&mut p.tracks[i], m, beat);
    }
    if open_editor {
        v.auto_editor.track = Some(i);
    }
}

/// How the strip's name is shown at the bottom.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NameStyle {
    /// Coloured label (Mixer).
    Coloured,
    /// Plain text (Inspector).
    Plain,
}

/// Draws one channel strip in `strip` and applies its edits to the project.
/// `ns` keeps widget ids unique when the same strip is shown in two places.
#[allow(clippy::too_many_arguments)]
pub fn channel_strip(
    ui: &Ui,
    g: &Painter,
    strip: Rect,
    key: StripKey,
    p: &mut Project,
    v: &mut MixerView,
    meters: &Meters,
    r: &Rows,
    ns: &'static str,
    name_style: NameStyle,
) {
    let selected = matches!(key, StripKey::Track(i) if i == p.selected_track);
    let inactive = matches!(key, StripKey::Track(i)
        if p.is_muted(i) || crate::tracks_area::silenced_by_solo(p, i));
    let (plug, plug_text) = if inactive {
        (PLUGIN_OFF, TEXT_DIM)
    } else {
        (PLUGIN_BLUE, Color32::WHITE)
    };
    // Whole-strip click selects (registered first so the controls on top win).
    if let StripKey::Track(i) = key {
        if ui
            .interact(strip, id(ns, (key, "strip")), Sense::click())
            .clicked()
        {
            p.selected_track = i;
        }
    }
    let bg = if selected && name_style == NameStyle::Coloured {
        STRIP_SEL
    } else {
        STRIP_BG
    };
    g.rect_filled(strip, 2.0, bg);
    let inner_w = strip.width() - 8.0;
    let sx = strip.left() + 4.0;
    let row = |y: f32, h: f32| Rect::from_min_size(pos2(sx, y), vec2(inner_w, h));

    let (name, color, inserts, kind, instrument) = match key {
        StripKey::Track(i) => {
            let t = &p.tracks[i];
            (
                t.name.clone(),
                t.color,
                t.inserts
                    .iter()
                    .map(|x| (x.name(), x.bypass))
                    .collect::<Vec<_>>(),
                Some(t.kind),
                t.vst3_instrument
                    .as_ref()
                    .map(|v| format!("VST3i · {}", v.name))
                    .or_else(|| t.instrument.map(str::to_owned)),
            )
        }
        StripKey::StereoOut => (
            tr("Stereo Out").to_string(),
            OUT_PURPLE,
            p.master_inserts
                .iter()
                .map(|x| (x.name(), x.bypass))
                .collect(),
            None,
            None,
        ),
        StripKey::Master => (tr("Master").to_string(), MASTER_PINK, vec![], None, None),
    };
    let beat = p.position_beats;
    let eq_params = match key {
        StripKey::Track(i) => p.tracks[i]
            .inserts
            .iter()
            .find(|x| {
                matches!(
                    x.kind,
                    prowave_engine::FxKind::ChannelEq | prowave_engine::FxKind::MultiEq
                ) && !x.bypass
            })
            .map(|x| (x.kind, x.params)),
        _ => None,
    };
    let reduction = match key {
        StripKey::Track(i) => meters.reduction.get(i).copied().unwrap_or(0.0),
        _ => 0.0,
    };

    // A VCA strip is a fader with Mute and Solo: none of the channel strip's slots.
    let vca_strip = kind == Some(TrackKind::Vca);
    if vca_strip {
        g.text(
            pos2(strip.center().x, r.setting + 8.0),
            Align2::CENTER_CENTER,
            tr("VCA"),
            FontId::proportional(12.0),
            TEXT_DIM,
        );
    }
    if !vca_strip {
        slot(g, row(r.setting, 16.0), tr("Setting"), SLOT_GRAY, TEXT);
        if let StripKey::Track(i) = key {
            setting_menu(ui, row(r.setting, 16.0), p, v, i, id(ns, (key, "setting")));
        }
        let gr_bar = row(r.gain_red + 1.0, 6.0);
        g.rect_filled(gr_bar, 1.0, SLOT_EMPTY);
        if reduction > 0.05 {
            // Gain reduction grows from the right, in orange.
            let w = gr_bar.width() * (reduction / 24.0).min(1.0);
            g.rect_filled(
                Rect::from_min_max(pos2(gr_bar.right() - w, gr_bar.top()), gr_bar.max),
                1.0,
                if inactive {
                    METER_OFF
                } else {
                    Color32::from_rgb(0xe6, 0xa0, 0x2a)
                },
            );
        }
        eq_thumb(g, row(r.eq, 24.0), eq_params);
        let input_r = row(r.input, 16.0);
        match (kind, instrument) {
            (Some(TrackKind::Instrument | TrackKind::Drummer), Some(inst)) => {
                let fitted = elide(g, &inst, &FontId::proportional(10.5), input_r.width() - 8.0);
                slot(g, input_r, &fitted, plug, plug_text)
            }
            // An aux strip's input is the bus it listens to: Aux 1 takes Bus 1, and so on.
            (Some(TrackKind::Aux), _) => {
                let n = match key {
                    StripKey::Track(i) => p.aux_bus_of(i),
                    _ => 1,
                };
                let text = if n == 0 {
                    String::new()
                } else {
                    trf("Bus {}", &[&n])
                };
                slot(g, input_r, &text, plug, plug_text);
            }
            // An external MIDI strip shows where its notes go: the port and the channel.
            (Some(TrackKind::ExternalMidi), _) => {
                let text = match key {
                    StripKey::Track(i) => {
                        let t = &p.tracks[i];
                        let port = t
                            .midi_port
                            .clone()
                            .unwrap_or_else(|| tr("No Port").to_string());
                        format!("{port} · {}", t.midi_channel)
                    }
                    _ => String::new(),
                };
                let fitted = elide(g, &text, &FontId::proportional(10.5), input_r.width() - 8.0);
                slot(g, input_r, &fitted, plug, plug_text);
            }
            (Some(TrackKind::Audio), _) => {
                if let StripKey::Track(i) = key {
                    let slot_id = id(ns, (key, "input"));
                    input_slot(ui, g, input_r, p, &mut v.inputs, i, slot_id);
                }
            }
            _ => slot(g, input_r, "", SLOT_EMPTY, TEXT),
        }
        for k in 0..r.fx_rows {
            let rr = row(r.fx + k as f32 * 17.0, 15.0);
            match key {
                StripKey::Track(i) => {
                    insert_slot(ui, g, rr, p, v, i, k, id(ns, (key, "fx", k)), inactive)
                }
                StripKey::StereoOut => insert_slot(
                    ui,
                    g,
                    rr,
                    p,
                    v,
                    MASTER_STRIP,
                    k,
                    id(ns, (key, "fx", k)),
                    inactive,
                ),
                _ => match inserts.get(k) {
                    Some((fx, _)) => slot(g, rr, fx, plug, plug_text),
                    None if k == inserts.len() => slot(g, rr, "", SLOT_EMPTY, TEXT),
                    None => {}
                },
            }
        }
        let captions = name_style == NameStyle::Plain;
        if captions && inserts.len() < r.fx_rows && !matches!(key, StripKey::Master) {
            let empty = row(r.fx + inserts.len() as f32 * 17.0, 15.0);
            caption(g, empty, tr("Audio FX"));
        }
        match key {
            // An Aux strip takes its signal from a bus: it has no sends of its own.
            StripKey::Track(i) if p.tracks[i].kind != TrackKind::Aux => {
                let area = row(r.sends, 16.0);
                let old_sends = p.tracks[i].sends.clone();
                send_slots(
                    ui,
                    g,
                    area,
                    r.sends,
                    r.send_rows,
                    &mut p.tracks[i].sends,
                    id(ns, (key, "send")),
                    inactive,
                );
                let t = &mut p.tracks[i];
                t.auto.reconcile_sends(&old_sends, &t.sends);
            }
            StripKey::StereoOut => slot(g, row(r.sends, 16.0), "", SLOT_EMPTY, TEXT),
            _ => {}
        }
        if captions {
            match key {
                StripKey::Track(i) if p.tracks[i].kind != TrackKind::Aux => {
                    let used = p.tracks[i].sends.len();
                    if used < r.send_rows {
                        caption(g, row(r.sends + used as f32 * 17.0, 16.0), tr("Sends"));
                    }
                }
                // Logic's output strip has a Group slot too; it stays empty here (the Stereo
                // Out strip belongs to no group).
                StripKey::StereoOut => {
                    slot(g, row(r.group, 16.0), "", SLOT_EMPTY, TEXT);
                    caption(g, row(r.group, 16.0), tr("Group"));
                }
                _ => {}
            }
        }
        if let StripKey::Track(_) = key {
            let out = if name_style == NameStyle::Plain {
                tr("Stereo Out")
            } else {
                tr("St Out")
            };
            if let StripKey::Track(i) = key {
                output_slot(
                    ui,
                    g,
                    row(r.output, 16.0),
                    p,
                    i,
                    out,
                    id(ns, (key, "output")),
                );
                group_slot(ui, g, row(r.group, 16.0), p, i, id(ns, (key, "vca")));
                let grouped =
                    p.tracks[i].group.is_some_and(|g| g < p.groups.len()) || p.vca_of(i).is_some();
                if name_style == NameStyle::Plain && !grouped {
                    caption(g, row(r.group, 16.0), tr("Group"));
                }
            }
        }
        if matches!(key, StripKey::StereoOut | StripKey::Master) {
            let rr = row(r.automation, 16.0);
            slot(
                g,
                rr,
                tr("Read"),
                SLOT_EMPTY,
                Color32::from_rgb(0xa8, 0x9c, 0xf2),
            );
            g.rect_stroke(
                rr,
                3.0,
                Stroke::new(1.0, Color32::from_rgb(0x6a, 0x5a, 0xc0)),
                StrokeKind::Inside,
            );
        } else if let StripKey::Track(i) = key {
            automation_slot(
                ui,
                g,
                row(r.automation, 16.0),
                p,
                v,
                i,
                id(ns, (key, "auto")),
            );
        }
    }
    let pan_c = pos2(strip.center().x, r.pan + 12.0);
    match key {
        _ if vca_strip => {}
        StripKey::Track(i) => {
            let t = &p.tracks[i];
            let shown = crate::automation::shown_value(t, AutoTarget::Pan, beat);
            let editable = crate::automation::editable(t, AutoTarget::Pan);
            let m = pan_knob(ui, g, pan_c, id(ns, (key, "pan")), shown, editable);
            if let Some(value) = m.value {
                let delta = value - shown;
                crate::automation::moved(&mut p.tracks[i], AutoTarget::Pan, value);
                for j in p.group_mates(i, |g| g.pan) {
                    let to = p.tracks[j].pan + delta;
                    crate::automation::moved(&mut p.tracks[j], AutoTarget::Pan, to);
                }
            }
            if m.stopped {
                let playing = p.playing;
                for j in std::iter::once(i).chain(p.group_mates(i, |g| g.pan)) {
                    crate::automation::released(&mut p.tracks[j], AutoTarget::Pan, beat, playing);
                }
            }
        }
        _ => {
            pan_knob(ui, g, pan_c, id(ns, (key, "pan")), 0.0, false);
        }
    }

    // Volume (dB) and peak-hold readouts.
    // Sends on Faders: the fader sets the strip's send to that bus instead of its level.
    let send_bus = match key {
        StripKey::Track(i) if !matches!(p.tracks[i].kind, TrackKind::Aux | TrackKind::Vca) => {
            v.sends_on_faders
        }
        _ => None,
    };
    let send_db = |sends: &[SendSlot], bus: u16| {
        let level = sends
            .iter()
            .find(|s| s.bus == Some(bus))
            .map_or(0.0, |s| s.level);
        lin_to_db(prowave_engine::send_gain(level)).max(-60.0)
    };
    let vol_db = match key {
        StripKey::Track(i) => match send_bus {
            Some(bus) => send_db(&p.tracks[i].sends, bus),
            None => crate::automation::shown_value(&p.tracks[i], AutoTarget::Volume, beat),
        },
        StripKey::StereoOut => lin_to_db(p.master_vol).max(-60.0),
        StripKey::Master => 0.0,
    };
    let peaks = match key {
        StripKey::Track(i) => meters.tracks.get(i).copied().unwrap_or((0.0, 0.0)),
        _ => meters.master,
    };
    let hold = v.peak_hold.entry(key).or_insert(0.0);
    *hold = hold.max(peaks.0.max(peaks.1));
    let half = (inner_w - 4.0) / 2.0;
    let vol_r = Rect::from_min_size(pos2(sx, r.db), vec2(half, 14.0));
    let pk_r = Rect::from_min_size(pos2(sx + half + 4.0, r.db), vec2(half, 14.0));
    slot(
        g,
        vol_r,
        &format!("{vol_db:.1}"),
        Color32::from_gray(0x24),
        TEXT,
    );
    let hold_db = lin_to_db(*hold);
    let pk_text = if *hold <= 1e-5 {
        String::new()
    } else {
        format!("{hold_db:.1}")
    };
    let pk_col = if hold_db > 0.0 {
        Color32::from_rgb(0xff, 0x5a, 0x4a)
    } else {
        READ_GREEN
    };
    slot(g, pk_r, &pk_text, Color32::from_gray(0x24), pk_col);
    if ui
        .interact(pk_r, id(ns, (key, "peak")), Sense::click())
        .clicked()
    {
        *hold = 0.0;
    }

    // Fader + scale + meter.
    let name_h = 22.0;
    let fader_area = Rect::from_min_max(
        pos2(sx, r.fader_top),
        pos2(strip.right() - 4.0, strip.bottom() - 26.0 - name_h),
    );
    let fader_free = match key {
        StripKey::Track(i) => {
            send_bus.is_some() || crate::automation::editable(&p.tracks[i], AutoTarget::Volume)
        }
        StripKey::StereoOut => true,
        StripKey::Master => false,
    };
    let moved = fader_and_meter(
        ui,
        g,
        fader_area,
        id(ns, (key, "fader")),
        vol_db,
        fader_free,
        peaks,
        inactive,
    );
    if let Some(db) = moved.value {
        match key {
            StripKey::Track(i) => match send_bus {
                Some(bus) => set_send_level(&mut p.tracks[i].sends, bus, db),
                None => {
                    let delta = db - vol_db;
                    crate::automation::moved(&mut p.tracks[i], AutoTarget::Volume, db);
                    for j in p.group_mates(i, |g| g.volume) {
                        let to = p.tracks[j].volume_db + delta;
                        crate::automation::moved(&mut p.tracks[j], AutoTarget::Volume, to);
                    }
                }
            },
            StripKey::StereoOut => p.master_vol = 10f32.powf(db / 20.0).min(2.0),
            StripKey::Master => {}
        }
    }
    if let (true, StripKey::Track(i), None) = (moved.stopped, key, send_bus) {
        let playing = p.playing;
        for j in std::iter::once(i).chain(p.group_mates(i, |g| g.volume)) {
            crate::automation::released(&mut p.tracks[j], AutoTarget::Volume, beat, playing);
        }
    }

    // M / S
    let by = strip.bottom() - 22.0 - name_h;
    let bw = (inner_w - 6.0) / 2.0;
    let m_r = Rect::from_min_size(pos2(sx, by), vec2(bw, 16.0));
    let s_r = Rect::from_min_size(pos2(sx + bw + 6.0, by), vec2(bw, 16.0));
    match key {
        StripKey::Track(i) => {
            let t = &mut p.tracks[i];
            if small_button(ui, g, m_r, id(ns, (key, "m")), "M", t.mute, MUTE_ON) {
                t.mute = !t.mute;
            }
            let solo = small_button_resp(
                ui,
                g,
                s_r,
                id(ns, (key, "s")),
                "S",
                t.solo,
                SOLO_ON,
                t.solo_safe,
            );
            if solo.clicked() {
                t.solo = !t.solo;
            }
            crate::widgets::solo_safe_menu(&solo, &mut t.solo_safe);
        }
        _ => {
            slot(g, m_r, "M", SLOT_GRAY, TEXT_DIM);
            if key == StripKey::StereoOut {
                slot(g, s_r, tr("Bnc"), SLOT_GRAY, TEXT_DIM);
            }
        }
    }

    // Name.
    let name_r = Rect::from_min_max(pos2(strip.left(), strip.bottom() - name_h), strip.max);
    let font = FontId::proportional(10.5);
    let shown = elide(g, &name, &font, name_r.width() - 6.0);
    match name_style {
        NameStyle::Coloured => {
            g.rect_filled(name_r, 2.0, color);
            g.text(
                name_r.center(),
                Align2::CENTER_CENTER,
                shown,
                font,
                Color32::WHITE,
            );
        }
        NameStyle::Plain => {
            g.text(name_r.center(), Align2::CENTER_CENTER, shown, font, TEXT);
        }
    }
    if key == StripKey::StereoOut && name_style == NameStyle::Coloured {
        g.rect_stroke(
            strip,
            2.0,
            Stroke::new(1.5, Color32::from_rgb(0xb8, 0x3c, 0xc8)),
            StrokeKind::Inside,
        );
    }
    if selected && name_style == NameStyle::Coloured {
        g.rect_stroke(
            strip,
            2.0,
            Stroke::new(1.0, Color32::from_gray(0x8a)),
            StrokeKind::Inside,
        );
    }
}

/// Sets the send to `bus` from a fader position in dB (a new send is made when needed, and
/// one turned right down is taken away).
fn set_send_level(sends: &mut Vec<SendSlot>, bus: u16, db: f32) {
    let level = if db <= -59.5 {
        0.0
    } else {
        (10f32.powf(db / 20.0) / 2.0).sqrt().clamp(0.0, 1.0)
    };
    match sends.iter().position(|s| s.bus == Some(bus)) {
        Some(k) => sends[k].level = level,
        None if level > 0.0 && sends.len() < MAX_SENDS => sends.push(SendSlot {
            bus: Some(bus),
            level,
            pre: false,
        }),
        None => {}
    }
}

/// The strip's Group slot: the mix group of the track, else the VCA track that moves its level
/// (empty for none). Click to pick a mix group, make a new one, change what the group moves
/// together, or pick one of the project's VCA tracks.
/// A strip's Setting slot: copy, paste or clear what is on the strip.
fn setting_menu(ui: &Ui, r: Rect, p: &mut Project, v: &mut MixerView, i: usize, id: egui::Id) {
    let resp = ui.interact(r, id, Sense::click());
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(170.0);
        let t = &mut p.tracks[i];
        if ui.button(tr("Copy Channel Strip")).clicked() {
            v.copied = Some(CopiedStrip {
                inserts: t.inserts.clone(),
                sends: t.sends.clone(),
                volume_db: t.volume_db,
                pan: t.pan,
            });
            ui.close();
        }
        let paste = egui::Button::new(tr("Paste Channel Strip"));
        if ui.add_enabled(v.copied.is_some(), paste).clicked() {
            if let Some(c) = v.copied.clone() {
                for slot in 0..t.inserts.len() {
                    t.auto.insert_replaced(slot);
                }
                let old_sends = std::mem::replace(&mut t.sends, c.sends);
                t.auto.reconcile_sends(&old_sends, &t.sends);
                t.inserts = c.inserts;
                t.volume_db = c.volume_db;
                t.pan = c.pan;
            }
            ui.close();
        }
        ui.separator();
        if ui.button(tr("Reset Channel Strip")).clicked() {
            for slot in 0..t.inserts.len() {
                t.auto.insert_replaced(slot);
            }
            t.inserts.clear();
            let old_sends = std::mem::take(&mut t.sends);
            t.auto.reconcile_sends(&old_sends, &t.sends);
            t.volume_db = 0.0;
            t.pan = 0.0;
            ui.close();
        }
    });
}

/// A strip's Output slot: Stereo Out or a bus (an Aux strip plays that bus). An Aux strip
/// always goes to Stereo Out.
fn output_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    p: &mut Project,
    i: usize,
    stereo_out: &str,
    id: egui::Id,
) {
    let current = p.tracks[i].output;
    let text = if current == 0 {
        stereo_out.to_string()
    } else {
        trf("Bus {}", &[&current])
    };
    slot(g, r, &text, SLOT_GRAY, TEXT);
    if p.tracks[i].kind == TrackKind::Aux {
        return;
    }
    let resp = ui.interact(r, id, Sense::click());
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(120.0);
        if ui
            .selectable_label(current == 0, tr("Stereo Out"))
            .clicked()
        {
            p.tracks[i].output = 0;
            ui.close();
        }
        // The first buses (a bus past them is set from the project or the send menus).
        for bus in 1..=MENU_BUSES {
            if ui
                .selectable_label(current == bus, trf("Bus {}", &[&bus]))
                .clicked()
            {
                p.tracks[i].output = bus;
                ui.close();
            }
        }
    });
}

/// An audio strip's Input slot: which inputs the track records, and from which device.
fn input_slot(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    p: &mut Project,
    inputs: &mut crate::audio_rec::InputChoice,
    i: usize,
    id: egui::Id,
) {
    use crate::audio_rec::input_label;
    use prowave_engine::InputSource;
    let source = p.tracks[i].input;
    slot(g, r, &input_label(source), SLOT_GRAY, TEXT);
    // One ring for a mono input, two for a stereo pair.
    let ring = pos2(r.left() + 8.0, r.center().y);
    g.circle_stroke(ring, 3.5, stroke(TEXT));
    if matches!(source, InputSource::Stereo(_)) {
        g.circle_stroke(ring + vec2(3.0, 0.0), 3.5, stroke(TEXT));
    }
    let resp = ui.interact(r, id, Sense::click());
    if resp.clicked() {
        inputs.refresh();
    }
    let channels = inputs.channels();
    let (mut picked, mut device) = (None, None);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(150.0);
        let mut item = |ui: &mut Ui, s: InputSource| {
            if ui.selectable_label(s == source, input_label(s)).clicked() {
                picked = Some(s);
                ui.close();
            }
        };
        for c in 0..channels {
            item(ui, InputSource::Mono(c));
        }
        ui.separator();
        for c in (0..channels.saturating_sub(1)).step_by(2) {
            item(ui, InputSource::Stereo(c));
        }
        ui.separator();
        ui.menu_button(tr("Input Device"), |ui| {
            if ui
                .selectable_label(inputs.device.is_none(), tr("System Default"))
                .clicked()
            {
                device = Some(None);
                ui.close();
            }
            for d in &inputs.devices {
                let on = inputs.device.as_deref() == Some(d.id.as_str());
                if ui.selectable_label(on, &d.name).clicked() {
                    device = Some(Some(d.id.clone()));
                    ui.close();
                }
            }
            if inputs.devices.is_empty() {
                ui.label(tr("No audio input found"));
            }
        });
    });
    if let Some(s) = picked {
        p.tracks[i].input = s;
    }
    if let Some(d) = device {
        inputs.pick(d);
    }
}

fn group_slot(ui: &Ui, g: &Painter, r: Rect, p: &mut Project, i: usize, id: egui::Id) {
    let group = p.tracks[i].group.filter(|g| *g < p.groups.len());
    let name = match group {
        Some(g) => p.groups[g].name.clone(),
        None => p.vca_of(i).map(|v| v.name.clone()).unwrap_or_default(),
    };
    let fill = if name.is_empty() {
        SLOT_EMPTY
    } else {
        SLOT_GRAY
    };
    slot(
        g,
        r,
        &elide(g, &name, &FontId::proportional(10.5), r.width() - 8.0),
        fill,
        TEXT,
    );
    let vcas: Vec<(usize, String)> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Vca)
        .map(|(j, t)| (j, t.name.clone()))
        .collect();
    let resp = ui.interact(r, id, Sense::click());
    let current = p.tracks[i].vca;
    let mut picked = None;
    let mut group_pick: Option<Option<usize>> = None;
    let mut new_group = false;
    let mut delete = None;
    let names: Vec<String> = p.groups.iter().map(|g| g.name.clone()).collect();
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(150.0);
        if ui
            .selectable_label(group.is_none(), tr("No Group"))
            .clicked()
        {
            group_pick = Some(None);
            ui.close();
        }
        for (k, name) in names.iter().enumerate() {
            if ui.selectable_label(group == Some(k), name).clicked() {
                group_pick = Some(Some(k));
                ui.close();
            }
        }
        if ui.button(tr("New Group")).clicked() {
            new_group = true;
            ui.close();
        }
        if let Some(k) = group {
            ui.menu_button(tr("Group Settings"), |ui| {
                let grp = &mut p.groups[k];
                ui.checkbox(&mut grp.volume, tr("Volume"));
                ui.checkbox(&mut grp.pan, tr("Pan"));
                ui.checkbox(&mut grp.mute, tr("Mute"));
                ui.checkbox(&mut grp.solo, tr("Solo"));
            });
            if ui.button(tr("Delete Group")).clicked() {
                delete = Some(k);
                ui.close();
            }
        }
        if !vcas.is_empty() {
            ui.separator();
            if ui
                .selectable_label(current.is_none(), tr("No VCA"))
                .clicked()
            {
                picked = Some(None);
                ui.close();
            }
            for (j, name) in &vcas {
                if ui.selectable_label(current == Some(*j), name).clicked() {
                    picked = Some(Some(*j));
                    ui.close();
                }
            }
        }
    });
    if let Some(vca) = picked {
        p.assign_vca(i, vca);
    }
    if let Some(pick) = group_pick {
        p.assign_group(i, pick);
    }
    if new_group {
        let n = p.groups.len() + 1;
        if let Some(k) = p.add_group(&format!("Group {n}")) {
            p.assign_group(i, Some(k));
        }
    }
    if let Some(k) = delete {
        p.delete_group(k);
    }
}

fn toolbar(ui: &Ui, p: &mut Project, s: &mut UiState, bar: Rect) {
    const NS: &str = "mixer_toolbar";
    let g = ui.painter_at(bar);
    g.rect_filled(bar, 0.0, TOOLBAR_BG);
    g.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x24)),
    );
    let cy = bar.center().y;
    back_chevron(&g, pos2(bar.left() + 16.0, cy));
    let (can_undo, can_redo) = (s.can_undo, s.can_redo);
    let mut undo_pick = None;
    let v = &mut s.mixer;

    let mut x = bar.left() + 32.0;
    let (edit, w) = menu_title(ui, &g, x, cy, tr("Edit"), id(NS, "Edit"));
    x += w + 2.0;
    egui::Popup::menu(&edit).show(|ui| {
        ui.set_min_width(220.0);
        crate::widgets::undo_items(ui, can_undo, can_redo, &mut undo_pick);
        if ui.button(tr("Copy Channel Strip")).clicked() {
            if let Some(t) = p.tracks.get(p.selected_track) {
                v.copied = Some(CopiedStrip {
                    inserts: t.inserts.clone(),
                    sends: t.sends.clone(),
                    volume_db: t.volume_db,
                    pan: t.pan,
                });
            }
            ui.close();
        }
        let can_paste = v.copied.is_some() && !p.tracks.is_empty();
        if ui
            .add_enabled(can_paste, egui::Button::new(tr("Paste Channel Strip")))
            .clicked()
        {
            if let (Some(c), Some(t)) = (v.copied.clone(), p.tracks.get_mut(p.selected_track)) {
                t.inserts = c.inserts;
                t.sends = c.sends;
                t.volume_db = c.volume_db;
                t.pan = c.pan;
            }
            ui.close();
        }
        todo_item(ui, tr("Select Audio Channel Strips"));
    });
    if undo_pick.is_some() {
        s.undo_cmd = undo_pick;
    }
    let (options, w) = menu_title(ui, &g, x, cy, tr("Options"), id(NS, "Options"));
    x += w + 2.0;
    egui::Popup::menu(&options).show(|ui| {
        ui.set_min_width(220.0);
        if ui
            .button(tr("Create New Auxiliary Channel Strip"))
            .clicked()
        {
            p.add_track(TrackKind::Aux);
            ui.close();
        }
        todo_item(ui, tr("Create New Output Channel Strip"));
        if ui.button(tr("Create New VCA")).clicked() {
            p.add_track(TrackKind::Vca);
            ui.close();
        }
        if ui.button(tr("Create Group…")).clicked() {
            let n = p.groups.len() + 1;
            if let Some(k) = p.add_group(&format!("Group {n}")) {
                let sel = p.selected_track;
                p.assign_group(sel, Some(k));
            }
            ui.close();
        }
    });
    let (view, w) = menu_title(ui, &g, x, cy, tr("View"), id(NS, "View"));
    x += w + 12.0;
    egui::Popup::menu(&view).show(|ui| {
        ui.set_min_width(220.0);
        if ui
            .selectable_label(v.wide, tr("Wide Channel Strips"))
            .clicked()
        {
            v.wide = !v.wide;
            ui.close();
        }
        todo_item(ui, tr("Show Signal Flow Channel Strips"));
    });

    let menus_end = x;
    // Right-hand side first (strip width buttons, then filters), so the rest can be fitted
    // into what is left.
    let mut rx = bar.right() - 8.0;
    for (wide, key) in [(true, "wide"), (false, "narrow")] {
        let r = Rect::from_min_size(pos2(rx - 26.0, cy - 10.0), vec2(26.0, 20.0));
        let resp = ui.interact(r, id(NS, key), Sense::click());
        if v.wide == wide {
            g.rect_filled(r, 4.0, Color32::from_gray(0x5a));
        }
        let c = r.center();
        let iw = if wide { 13.0 } else { 9.0 };
        g.rect_stroke(
            Rect::from_center_size(c, vec2(iw, 11.0)),
            1.5,
            stroke(TEXT),
            StrokeKind::Middle,
        );
        g.line_segment([c + vec2(0.0, -5.5), c + vec2(0.0, 5.5)], stroke(TEXT));
        if resp.clicked() {
            v.wide = wide;
        }
        rx = r.left() - 4.0;
    }
    rx -= 10.0;
    let filter_widths: Vec<f32> = FILTERS
        .iter()
        .map(|label| {
            g.layout_no_wrap(tr(label).into(), FontId::proportional(12.5), TEXT)
                .size()
                .x
                + 16.0
        })
        .collect();
    let filters_w = filter_widths.iter().map(|w| w + 3.0).sum::<f32>();
    let fit = fit_toolbar(menus_end, bar.center().x, rx, filters_w);

    if fit.filters_inline {
        for (i, label) in FILTERS.iter().enumerate().rev() {
            let w = filter_widths[i];
            let r = Rect::from_min_size(pos2(rx - w, cy - 10.0), vec2(w, 20.0));
            let resp = ui.interact(r, id(NS, ("filter", i)), Sense::click());
            let on = v.filters[i];
            g.rect_filled(r, 4.0, if on { BLUE } else { Color32::from_gray(0x50) });
            g.text(
                r.center(),
                Align2::CENTER_CENTER,
                tr(label),
                FontId::proportional(12.5),
                if on { Color32::WHITE } else { TEXT_DIM },
            );
            if resp.clicked() {
                v.filters[i] = !v.filters[i];
            }
            rx = r.left() - 3.0;
        }
    } else {
        // Not enough room for a button per strip type: one menu with a check for each.
        let r = Rect::from_min_size(
            pos2(rx - FILTER_MENU_W, cy - 10.0),
            vec2(FILTER_MENU_W, 20.0),
        );
        let resp = popup_button(ui, &g, r, id(NS, "filters_menu"), tr("Show"));
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(160.0);
            for (i, label) in FILTERS.iter().enumerate() {
                if ui.checkbox(&mut v.filters[i], tr(label)).clicked() {
                    ui.close();
                }
            }
        });
    }

    if fit.show_sends {
        draw_sends_on_faders(ui, &g, menus_end, cy, &mut v.sends_on_faders);
    }
    let left = fit.modes_left;

    // Single | Tracks | All
    let modes = [
        (MixerMode::Single, tr("Single")),
        (MixerMode::Tracks, tr("Tracks")),
        (MixerMode::All, tr("All")),
    ];
    let seg_w = MODE_W / 3.0;
    for (i, (m, label)) in modes.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(left + i as f32 * seg_w, cy - 10.0),
            vec2(seg_w - 2.0, 20.0),
        );
        let resp = ui.interact(r, id(NS, ("mode", *label)), Sense::click());
        let on = v.mode == *m;
        if on {
            g.rect_filled(r, 4.0, BLUE);
        } else if resp.hovered() {
            g.rect_filled(r, 4.0, Color32::from_white_alpha(14));
        }
        g.text(
            r.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(12.5),
            if on { Color32::WHITE } else { TEXT },
        );
        if resp.clicked() {
            v.mode = *m;
        }
    }
}

/// Width of the Single | Tracks | All switch, of the "Sends on Faders" group and of the
/// "Show" menu that replaces the filter buttons when they do not fit.
const MODE_W: f32 = 174.0;
const SENDS_W: f32 = 236.0;
const FILTER_MENU_W: f32 = 70.0;
const TOOLBAR_GAP: f32 = 10.0;

/// Where the Mixer toolbar's groups go so that none overlaps another: the mode switch at the
/// centre when there is room, else just left of the filters; the filters as buttons when they
/// fit, else as one menu; "Sends on Faders" only in the room left over.
#[derive(Clone, Copy, PartialEq, Debug)]
struct ToolbarFit {
    modes_left: f32,
    filters_inline: bool,
    show_sends: bool,
}

fn fit_toolbar(menus_end: f32, center: f32, right_end: f32, filters_w: f32) -> ToolbarFit {
    let place = |filters_left: f32| {
        let centred = center - MODE_W / 2.0 + 60.0;
        centred.min(filters_left - TOOLBAR_GAP - MODE_W)
    };
    let mut filters_inline = true;
    let mut modes_left = place(right_end - filters_w);
    if modes_left < menus_end + TOOLBAR_GAP {
        filters_inline = false;
        modes_left = place(right_end - FILTER_MENU_W);
    }
    // When even that is too tight, the modes stay just after the menus (the panel has a
    // minimum width, so this only happens in very narrow windows).
    modes_left = modes_left.max(menus_end + TOOLBAR_GAP);
    let show_sends = menus_end + SENDS_W + TOOLBAR_GAP <= modes_left;
    ToolbarFit {
        modes_left,
        filters_inline,
        show_sends,
    }
}

fn draw_sends_on_faders(ui: &Ui, g: &egui::Painter, x: f32, cy: f32, bus: &mut Option<u16>) {
    const NS: &str = "mixer_toolbar";
    // Sends on Faders: the faders set the sends to a bus.
    g.text(
        pos2(x, cy),
        Align2::LEFT_CENTER,
        tr("Sends on Faders:"),
        FontId::proportional(12.5),
        TEXT_DIM,
    );
    let pw = pos2(x + 112.0, cy + 1.0);
    g.circle_stroke(pw, 5.5, stroke(TEXT_DIM));
    g.line_segment(
        [pw + vec2(0.0, -7.5), pw + vec2(0.0, -1.5)],
        Stroke::new(3.0, TOOLBAR_BG),
    );
    g.line_segment(
        [pw + vec2(0.0, -7.0), pw + vec2(0.0, -2.0)],
        stroke(TEXT_DIM),
    );
    let sof = Rect::from_min_size(pos2(x + 126.0, cy - 10.0), vec2(110.0, 20.0));
    let label = match bus {
        Some(b) => trf("Bus {}", &[b]),
        None => tr("Off").to_string(),
    };
    let resp = popup_button(ui, g, sof, id(NS, "sends_on_faders"), &label);
    egui::Popup::menu(&resp).show(|ui| {
        if ui.selectable_label(bus.is_none(), tr("Off")).clicked() {
            *bus = None;
            ui.close();
        }
        for b in 1..=8u16 {
            if ui
                .selectable_label(*bus == Some(b), trf("Bus {}", &[&b]))
                .clicked()
            {
                *bus = Some(b);
                ui.close();
            }
        }
    });
}

/// Whether a strip of `kind` is shown with the toolbar's filter buttons set as `filters`
/// (Audio, Inst, Aux, Bus, Input, Output, Master/VCA, MIDI).
fn strip_visible(kind: TrackKind, filters: &[bool; 8]) -> bool {
    match kind {
        TrackKind::Audio => filters[0],
        TrackKind::Instrument | TrackKind::Drummer | TrackKind::Aria => filters[1],
        TrackKind::Aux => filters[2],
        TrackKind::Bus => filters[3],
        TrackKind::Output => filters[5],
        TrackKind::Vca => filters[6],
        TrackKind::ExternalMidi => filters[7],
        // A folder is only a way to group tracks; it has no channel strip.
        TrackKind::Folder => false,
    }
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState, meters: &Meters) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let bar = Rect::from_min_size(area.min, vec2(area.width(), TOOLBAR_H));
    toolbar(ui, p, s, bar);
    let v = &mut s.mixer;

    let body = Rect::from_min_max(pos2(area.left(), bar.bottom()), area.max);
    let labels = Rect::from_min_max(body.min, pos2(body.left() + LABEL_W, body.bottom()));
    let strips_area = Rect::from_min_max(pos2(labels.right(), body.top()), body.max);
    let g = ui.painter_at(body);
    g.rect_filled(body, 0.0, MIXER_BG);

    // Which strips, in order.
    let keys = strip_keys(p, v);

    let strip_w = if v.wide { 96.0 } else { 80.0 };
    let total_w = keys.len() as f32 * (strip_w + GAP);
    if ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| strips_area.contains(pt))
    {
        let d = ui.input(|i| i.smooth_scroll_delta);
        v.scroll_x -= d.x + d.y;
    }
    v.scroll_x = v
        .scroll_x
        .clamp(0.0, (total_w - strips_area.width() + 8.0).max(0.0));
    let r = rows(body.top(), fx_rows_for(p, &keys), send_rows_for(p, &keys));

    // Row labels.
    let gl = ui.painter_at(labels);
    let lx = labels.right() - 6.0;
    let label_at = |y: f32, h: f32, t: &str| {
        gl.text(
            pos2(lx, y + h / 2.0),
            Align2::RIGHT_CENTER,
            t,
            FontId::proportional(10.5),
            TEXT_DIM,
        );
    };
    label_at(r.setting, 16.0, tr("Setting"));
    label_at(r.gain_red, 8.0, tr("Gain Reduction"));
    label_at(r.eq, 24.0, "EQ");
    label_at(r.input, 16.0, tr("Input"));
    label_at(r.fx, 15.0, tr("Audio FX"));
    label_at(r.sends, 16.0, tr("Sends"));
    label_at(r.output, 16.0, tr("Output"));
    label_at(r.group, 16.0, tr("Group"));
    label_at(r.automation, 16.0, tr("Automation"));
    label_at(r.pan, 24.0, tr("Pan"));
    label_at(r.db, 14.0, "dB");

    let gs = ui.painter_at(strips_area);
    for (n, key) in keys.iter().enumerate() {
        let x = strips_area.left() + 4.0 + n as f32 * (strip_w + GAP) - v.scroll_x;
        let strip = Rect::from_min_max(
            pos2(x, body.top() + 2.0),
            pos2(x + strip_w, body.bottom() - 2.0),
        );
        if strip.right() < strips_area.left() || strip.left() > strips_area.right() {
            continue;
        }
        channel_strip(
            ui,
            &gs,
            strip,
            *key,
            p,
            v,
            meters,
            &r,
            "mixer",
            NameStyle::Coloured,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin_ui_prefs::PluginUiMode;
    use egui::{PointerButton, Pos2};
    use prowave_engine::FxKind;

    #[test]
    fn mixer_defaults_to_the_saved_plugin_ui_mode() {
        // `default()` must read the persisted preference rather than hard-code sliders. The
        // round-trip of that file is covered in `plugin_ui_prefs`; this checks the wiring.
        assert_eq!(
            MixerView::default().preferred_plugin_ui,
            crate::plugin_ui_prefs::load()
        );
        assert_eq!(
            MixerView::with_plugin_ui(PluginUiMode::Editor).preferred_plugin_ui,
            PluginUiMode::Editor
        );
    }

    /// A project with an audio-style track and an Aux track, and its mixer drawn in a window
    /// 1400 by 700 points.
    fn mixer_project() -> Project {
        let mut p = Project::empty();
        p.add_track(TrackKind::Aux);
        p.selected_track = 0;
        p
    }

    /// Where the fader cap of the first strip sits at `db`, and the rows of the mixer.
    fn fader_at(p: &Project, db: f32) -> egui::Pos2 {
        let keys: Vec<StripKey> = (0..p.tracks.len())
            .map(StripKey::Track)
            .chain([StripKey::StereoOut, StripKey::Master])
            .collect();
        let r = rows(TOOLBAR_H, fx_rows_for(p, &keys), send_rows_for(p, &keys));
        let strip_bottom = 700.0 - 2.0;
        let top = r.fader_top + 8.0;
        let bottom = strip_bottom - 26.0 - 22.0 - 6.0;
        let sx = LABEL_W + 4.0 + 4.0;
        pos2(sx + 22.0, bottom - db_to_frac(db) * (bottom - top))
    }

    fn run(h: &mut crate::ui_test::Harness, p: &mut Project, s: &mut UiState, n: usize) {
        for _ in 0..n {
            h.frame(vec![], |ui| show(ui, p, s, &Meters::default()));
        }
    }

    #[test]
    fn the_fader_moves_the_level_unless_the_strip_plays_its_automation() {
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let mut s = UiState::new();
        let mut p = mixer_project();
        run(&mut h, &mut p, &mut s, 2);
        let cap = fader_at(&p, 0.0);
        let up = cap - vec2(0.0, 40.0);
        let frame = |h: &mut crate::ui_test::Harness, p: &mut Project, s: &mut UiState| {
            h.drag(
                &[cap, cap - vec2(0.0, 20.0), up],
                PointerButton::Primary,
                |ui| show(ui, p, s, &Meters::default()),
            )
        };
        frame(&mut h, &mut p, &mut s);
        assert!(p.tracks[0].volume_db > 0.5, "{}", p.tracks[0].volume_db);

        // Read mode with a lane: the fader shows the lane and cannot be moved.
        p.tracks[0].volume_db = -6.0;
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(AutoTarget::Volume, 0.0, -6.0);
        let cap = fader_at(&p, -6.0);
        h.drag(
            &[cap, cap - vec2(0.0, 40.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert_eq!(p.tracks[0].volume_db, -6.0);

        // Touch: the same drag holds the control for its length and lets go after.
        p.tracks[0].auto.mode = AutoMode::Touch;
        h.press(cap, PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        h.frame(
            vec![egui::Event::PointerMoved(cap - vec2(0.0, 30.0))],
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert_eq!(p.tracks[0].auto.held, Some(AutoTarget::Volume));
        assert!(p.tracks[0].volume_db > -6.0);
        h.release(cap - vec2(0.0, 30.0), PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s, &Meters::default())
        });
        run(&mut h, &mut p, &mut s, 2);
        assert_eq!(p.tracks[0].auto.held, None);
    }

    #[test]
    fn all_fader_caps_use_the_same_dark_metal_even_when_locked_or_hovered() {
        let cap_colours = |editable: bool, hover: bool| {
            let ctx = egui::Context::default();
            let rect = Rect::from_min_size(pos2(30., 40.), vec2(90., 220.));
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(240., 340.))),
                    events: if hover {
                        vec![egui::Event::PointerMoved(pos2(57., 140.))]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
                |ui| {
                    fader_and_meter(
                        ui,
                        &ui.painter_at(rect),
                        rect,
                        egui::Id::unique("cap_test"),
                        -6.,
                        editable,
                        (-60., -60.),
                        !editable,
                    );
                },
            );
            let colours = out
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Mesh(mesh) if mesh.vertices.len() == 18 => Some(
                        mesh.vertices
                            .iter()
                            .map(|vertex| vertex.color)
                            .collect::<Vec<_>>(),
                    ),
                    _ => None,
                })
                .expect("actual satin metal gradient mesh");
            out.textures_delta.clear();
            colours
        };
        let normal = cap_colours(true, false);
        assert!(normal
            .iter()
            .all(|c| c.r() == c.g() && c.g() == c.b() && c.r() <= 0x88));
        assert_eq!(normal, cap_colours(false, false));
        assert_eq!(normal, cap_colours(true, true));
    }

    #[test]
    fn fader_double_click_returns_to_unity_with_new_faceplate() {
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let mut s = UiState::new();
        let mut p = mixer_project();
        p.tracks[0].volume_db = -12.0;
        run(&mut h, &mut p, &mut s, 2);
        let cap = fader_at(&p, -12.0);
        h.click(cap, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        h.click(cap, |ui| show(ui, &mut p, &mut s, &Meters::default()));
        assert_eq!(p.tracks[0].volume_db, 0.0);
    }

    #[test]
    fn sends_on_faders_set_the_send_to_the_bus_and_a_fader_at_the_bottom_takes_it_away() {
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let mut s = UiState::new();
        let mut p = mixer_project();
        s.mixer.sends_on_faders = Some(2);
        run(&mut h, &mut p, &mut s, 2);
        let bottom = fader_at(&p, -60.0);
        let top = fader_at(&p, 0.0);
        h.drag(
            &[bottom, bottom - vec2(0.0, 20.0), top],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        let sends = &p.tracks[0].sends;
        assert_eq!(sends.len(), 1);
        assert_eq!(sends[0].bus, Some(2));
        assert!(sends[0].level > 0.3, "{}", sends[0].level);
        // The track's own level was not touched.
        assert_eq!(p.tracks[0].volume_db, 0.0);
        // The conversions agree both ways, and the bottom of the scale removes the send.
        let mut list = vec![];
        set_send_level(&mut list, 3, 0.0);
        assert!((prowave_engine::send_gain(list[0].level) - 1.0).abs() < 0.01);
        set_send_level(&mut list, 3, -60.0);
        assert_eq!(list[0].level, 0.0);
        set_send_level(&mut list, 4, -60.0);
        assert_eq!(list.len(), 1, "nothing to add for a silent send");
    }

    #[test]
    fn a_fader_moves_its_whole_group_by_the_same_amount() {
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let mut s = UiState::new();
        let mut p = mixer_project();
        // Track 0 (the instrument) and a new second track are one group; the aux is not.
        let second = p.add_track(TrackKind::Instrument);
        let g = p.add_group("Keys").unwrap_or(0);
        p.assign_group(0, Some(g));
        p.assign_group(second, Some(g));
        p.tracks[second].volume_db = -10.0;
        run(&mut h, &mut p, &mut s, 2);
        let cap = fader_at(&p, 0.0);
        let up = cap - vec2(0.0, 30.0);
        h.drag(
            &[cap, cap - vec2(0.0, 15.0), up],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        let moved = p.tracks[0].volume_db;
        assert!(moved > 0.5, "{moved}");
        assert!(
            (p.tracks[second].volume_db - (-10.0 + moved)).abs() < 0.01,
            "{} vs {}",
            p.tracks[second].volume_db,
            moved
        );
        assert_eq!(
            p.tracks[1].volume_db, 0.0,
            "the Aux strip is not in the group"
        );
        // With Volume off in the group the others stay.
        p.groups[g].volume = false;
        let cap = fader_at(&p, moved);
        let before = p.tracks[second].volume_db;
        h.drag(
            &[cap, cap + vec2(0.0, 10.0), cap + vec2(0.0, 20.0)],
            PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s, &Meters::default()),
        );
        assert!(p.tracks[0].volume_db < moved);
        assert_eq!(p.tracks[second].volume_db, before);
    }

    /// The actual Audio FX slot/plug-in picker, painted and fed mouse events as it is in both
    /// Mixer and Inspector. Locate menu rows from rendered text, not from assumptions about
    /// the width or the direction the nested menus open in on a particular screen.
    struct SlotHarness {
        ctx: egui::Context,
        project: Project,
        state: UiState,
        strip: usize,
        rect: Rect,
        time: f64,
        text: Vec<(String, Pos2)>,
    }

    impl SlotHarness {
        fn new(strip: usize, near_bottom: bool) -> Self {
            let mut project = Project::empty();
            if strip == MASTER_STRIP {
                project.master_inserts = vec![Insert::new(FxKind::Delay)];
            } else {
                project.tracks[strip].inserts = vec![Insert::new(FxKind::Delay)];
            }
            Self {
                ctx: egui::Context::default(),
                project,
                state: UiState::new(),
                strip,
                rect: Rect::from_min_size(
                    pos2(20.0, if near_bottom { 650.0 } else { 20.0 }),
                    vec2(120.0, 20.0),
                ),
                time: 0.0,
                text: Vec::new(),
            }
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 1.0 / 60.0;
            let mut output = self.ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
                    time: Some(self.time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    insert_slot(
                        ui,
                        ui.painter(),
                        self.rect,
                        &mut self.project,
                        &mut self.state.mixer,
                        self.strip,
                        0,
                        egui::Id::unique("actual_fx_slot"),
                        false,
                    );
                    crate::fx_ui::show(
                        ui.ctx(),
                        &mut self.project,
                        &mut self.state,
                        &Meters::default(),
                    );
                },
            );
            fn collect(shape: &egui::Shape, clip: Rect, text: &mut Vec<(String, Pos2)>) {
                match shape {
                    egui::Shape::Text(t) => {
                        let center = t.visual_bounding_rect().center();
                        if clip.contains(center) {
                            text.push((t.galley.text().into(), center));
                        }
                    }
                    egui::Shape::Vec(shapes) => {
                        for shape in shapes {
                            collect(shape, clip, text);
                        }
                    }
                    _ => {}
                }
            }
            self.text.clear();
            for shape in &output.shapes {
                collect(&shape.shape, shape.clip_rect, &mut self.text);
            }
            output.textures_delta.clear();
        }

        fn settle(&mut self) {
            for _ in 0..3 {
                self.frame(Vec::new());
            }
        }

        fn locate(&self, label: &str) -> Pos2 {
            self.text
                .iter()
                .rev()
                .find_map(|(text, at)| (text == label && !self.rect.contains(*at)).then_some(*at))
                .unwrap_or_else(|| panic!("menu row {label:?} not visible: {:?}", self.text))
        }

        fn hover(&mut self, label: &str) {
            let at = self.locate(label);
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.settle();
        }

        fn click(&mut self, at: Pos2) {
            self.frame(vec![egui::Event::PointerMoved(at)]);
            for pressed in [true, false] {
                self.frame(vec![egui::Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            self.settle();
        }

        fn replace_native(&mut self, kind: FxKind) {
            self.settle();
            self.click(self.rect.center());
            self.hover(tr("Replace With"));
            self.hover(tr(crate::plugin_picker::category(kind)));
            self.click(self.locate(crate::plugin_picker::effect_label(kind)));
        }

        fn assert_editor(&self, label: &str) {
            assert_eq!(self.state.mixer.fx_window, Some((self.strip, 0)), "{label}");
            let painted = |(_, at): &&(String, egui::Pos2)| !self.rect.contains(*at);
            // Some faces set their title in capitals, and one places each letter by itself.
            let letters: String = self
                .text
                .iter()
                .filter(painted)
                .map(|(text, _)| text.as_str())
                .collect();
            assert!(
                self.text
                    .iter()
                    .filter(painted)
                    .any(|(text, _)| text.eq_ignore_ascii_case(label))
                    || letters.contains(&label.to_uppercase()),
                "{label} editor was not painted: {:?}",
                self.text
            );
        }

        fn assert_native_editor(&self, kind: FxKind) {
            // These three panels paint their static title from raster art. Their track name and
            // live parameter values are still typeset, so check that the correct panel is drawn.
            if matches!(kind, FxKind::Compressor | FxKind::MultiComp | FxKind::Gate) {
                let owner = if self.strip == MASTER_STRIP {
                    tr("Stereo Out")
                } else {
                    &self.project.tracks[self.strip].name
                };
                self.assert_editor(owner);
                assert!(
                    self.text
                        .iter()
                        .filter(|(_, at)| !self.rect.contains(*at))
                        .count()
                        > 5
                );
            } else {
                self.assert_editor(crate::plugin_picker::effect_label(kind));
            }
        }
    }

    #[test]
    fn replace_with_every_native_plugin_opens_the_regenerated_editor() {
        for (i, kind) in FxKind::ALL.into_iter().enumerate() {
            for strip in [0, MASTER_STRIP] {
                let mut h = SlotHarness::new(strip, i % 2 == 0);
                // A previous third-party Controls view/search must not carry into a new effect.
                h.state.mixer.plugin_view_override = Some(PluginUiMode::Sliders);
                h.state.mixer.plugin_search = "old hidden parameter".to_string();
                h.replace_native(kind);
                assert_eq!(
                    strip_inserts(&h.project, strip),
                    &[Insert::new(kind)],
                    "{kind:?}"
                );
                assert_eq!(h.state.mixer.plugin_view_override, None);
                assert!(h.state.mixer.plugin_search.is_empty());
                h.assert_native_editor(kind);
                // Close then explicitly re-open the same effect from the slot's Open action.
                h.state.mixer.fx_window = None;
                h.settle();
                h.click(h.rect.center());
                h.click(h.locate(tr("Open")));
                h.assert_native_editor(kind);
            }
        }
    }

    #[test]
    fn every_bundled_plugin_replacement_opens_its_real_loaded_editor_and_reopens() {
        crate::hosted_plugins::scan(false);
        let effects = prowave_plugin_host::bundled_effects();
        let catalog = crate::hosted_plugins::catalog();
        for (i, info) in effects.into_iter().enumerate() {
            assert!(
                catalog.contains(&info),
                "{} is missing from the picker",
                info.name
            );
            let strip = if i % 2 == 0 { 0 } else { MASTER_STRIP };
            let mut h = SlotHarness::new(strip, i % 3 == 0);
            let insert = pick_insert(crate::plugin_picker::Pick::Hosted(info.clone()));
            let plugin = insert.hosted;
            h.state.mixer.plugin_view_override = Some(PluginUiMode::Sliders);
            h.state.mixer.plugin_search = "old hidden parameter".to_string();
            apply_insert(
                &mut h.project,
                &mut h.state.mixer,
                strip,
                0,
                InsertAct::Replace(insert),
            );
            let effect = crate::hosted_plugins::fx(plugin, false, 48_000.0);
            let instance = crate::hosted_plugins::instance(plugin).unwrap_or_else(|| {
                panic!(
                    "{} did not load: {:?}",
                    info.name,
                    crate::hosted_plugins::error(plugin)
                )
            });
            let before: Vec<_> = (0..instance.params().len())
                .map(|i| instance.param(i))
                .collect();
            h.settle();
            h.assert_editor(&info.name);
            assert_eq!(h.state.mixer.plugin_view_override, None);
            assert!(h.state.mixer.plugin_search.is_empty());
            h.state.mixer.fx_window = None;
            h.settle();
            h.click(h.rect.center());
            h.click(h.locate(tr("Open")));
            h.assert_editor(&info.name);
            assert_eq!(
                before,
                (0..instance.params().len())
                    .map(|i| instance.param(i))
                    .collect::<Vec<_>>(),
                "{}: opening changed a parameter",
                info.name
            );
            assert_eq!(strip_inserts(&h.project, strip), &[insert]);
            drop(instance);
            drop(effect);
            crate::hosted_plugins::release_test_instance(plugin);
        }
    }

    #[test]
    fn the_nested_bundled_vendor_and_group_picker_opens_an_actual_effect() {
        let effects = prowave_plugin_host::bundled_effects();
        let group = "Modulation";
        let picked = effects
            .into_iter()
            .filter(|info| {
                info.vendor == "Guitarix" && prowave_plugin_host::bundled_group(&info.id) == group
            })
            .min_by_key(|info| info.name.clone())
            .expect("a Guitarix modulation effect");
        let mut h = SlotHarness::new(0, true);
        h.settle();
        h.click(h.rect.center());
        h.hover(tr("Replace With"));
        h.hover(crate::hosted_plugins::Format::Bundled.name());
        h.hover(&picked.vendor);
        h.hover(group);
        h.click(h.locate(&picked.name));
        let insert = h.project.tracks[0].inserts[0];
        assert_eq!(
            crate::hosted_plugins::info(insert.hosted),
            Some(picked.clone())
        );
        let effect = crate::hosted_plugins::fx(insert.hosted, false, 48_000.0);
        assert!(crate::hosted_plugins::instance(insert.hosted).is_some());
        h.settle();
        h.assert_editor(&picked.name);
        drop(effect);
        crate::hosted_plugins::release_test_instance(insert.hosted);
    }

    #[test]
    fn even_unavailable_ladspa_and_external_effects_open_an_explanatory_window() {
        let mut h = SlotHarness::new(0, false);
        let ladspa = crate::plugins::intern(&crate::plugins::PluginRef {
            library: "/nowhere/prowave-reopen-test.so".into(),
            label: "unavailable".into(),
            unique_id: 0x7f01,
            name: "Missing LADSPA".into(),
        });
        let insert = pick_insert(crate::plugin_picker::Pick::Plugin(ladspa));
        apply_insert(
            &mut h.project,
            &mut h.state.mixer,
            0,
            0,
            InsertAct::Replace(insert),
        );
        h.settle();
        h.assert_editor("Missing LADSPA");
        assert!(h.text.iter().any(|(text, _)| text
            == tr("This plug-in is not on this computer; the sound passes through.")));
        let hosted = crate::hosted_plugins::PluginInfo {
            format: crate::hosted_plugins::Format::Clap,
            id: "org.prowave.test.missing-effect".into(),
            name: "Missing external effect".into(),
            vendor: "Pro Wave test".into(),
            path: "/nowhere/prowave-reopen-test.clap".into(),
        };
        let insert = pick_insert(crate::plugin_picker::Pick::Hosted(hosted));
        apply_insert(
            &mut h.project,
            &mut h.state.mixer,
            0,
            0,
            InsertAct::Replace(insert),
        );
        let _fx = crate::hosted_plugins::fx(insert.hosted, false, 48_000.0);
        let error = crate::hosted_plugins::error(insert.hosted).expect("missing file");
        h.settle();
        h.assert_editor("Missing external effect");
        assert!(
            h.text.iter().any(|(text, _)| text == &error),
            "the loading error is visible"
        );
    }

    #[test]
    fn the_slot_menus_add_replace_move_bypass_and_remove_effects() {
        let mut p = mixer_project();
        let mut v = MixerView::default();
        for kind in [FxKind::ChannelEq, FxKind::Compressor, FxKind::Reverb] {
            apply_insert(&mut p, &mut v, 0, 99, InsertAct::Add(Insert::new(kind)));
        }
        let kinds = |p: &Project| {
            p.tracks[0]
                .inserts
                .iter()
                .map(|x| x.kind)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            kinds(&p),
            [FxKind::ChannelEq, FxKind::Compressor, FxKind::Reverb]
        );
        assert_eq!(v.fx_window, Some((0, 2)), "a new effect opens its window");
        apply_insert(&mut p, &mut v, 0, 2, InsertAct::Move(-1));
        assert_eq!(
            kinds(&p),
            [FxKind::ChannelEq, FxKind::Reverb, FxKind::Compressor]
        );
        assert_eq!(v.fx_window, Some((0, 1)), "the window follows its effect");
        apply_insert(&mut p, &mut v, 0, 0, InsertAct::Move(-1));
        apply_insert(&mut p, &mut v, 0, 2, InsertAct::Move(1));
        assert_eq!(kinds(&p).len(), 3, "moving past an end does nothing");
        apply_insert(&mut p, &mut v, 0, 1, InsertAct::Bypass);
        assert!(p.tracks[0].inserts[1].bypass);
        apply_insert(
            &mut p,
            &mut v,
            0,
            1,
            InsertAct::Replace(Insert::new(FxKind::Delay)),
        );
        assert_eq!(p.tracks[0].inserts[1], Insert::new(FxKind::Delay));
        apply_insert(&mut p, &mut v, 0, 0, InsertAct::Remove);
        assert_eq!(
            v.fx_window,
            Some((0, 0)),
            "the window moved up with the others"
        );
        apply_insert(&mut p, &mut v, 0, 0, InsertAct::Remove);
        assert_eq!(v.fx_window, None, "its effect is gone");
        apply_insert(&mut p, &mut v, 0, 5, InsertAct::Remove);
        apply_insert(&mut p, &mut v, 9, 0, InsertAct::Open);
        for _ in 0..20 {
            apply_insert(
                &mut p,
                &mut v,
                0,
                0,
                InsertAct::Add(Insert::new(FxKind::Chorus)),
            );
        }
        assert_eq!(p.tracks[0].inserts.len(), prowave_engine::MAX_INSERTS);
    }

    #[test]
    fn the_stereo_out_strip_takes_the_audio_fx_menu_like_a_track() {
        let mut p = Project::empty();
        let mut v = MixerView::default();
        apply_insert(
            &mut p,
            &mut v,
            MASTER_STRIP,
            0,
            InsertAct::Add(Insert::new(FxKind::Reverb)),
        );
        apply_insert(
            &mut p,
            &mut v,
            MASTER_STRIP,
            1,
            InsertAct::Add(Insert::new(FxKind::Compressor)),
        );
        assert_eq!(p.master_inserts.len(), 2);
        assert!(p.tracks[0].inserts.is_empty(), "no track was touched");
        assert_eq!(
            v.fx_window,
            Some((MASTER_STRIP, 1)),
            "the new effect's window opens"
        );
        apply_insert(&mut p, &mut v, MASTER_STRIP, 0, InsertAct::Bypass);
        assert!(p.master_inserts[0].bypass);
        apply_insert(&mut p, &mut v, MASTER_STRIP, 0, InsertAct::Move(1));
        assert_eq!(p.master_inserts[1].kind, FxKind::Reverb);
        assert_eq!(
            v.fx_window,
            Some((MASTER_STRIP, 0)),
            "the window follows its effect"
        );
        apply_insert(
            &mut p,
            &mut v,
            MASTER_STRIP,
            0,
            InsertAct::Replace(Insert::new(FxKind::Delay)),
        );
        assert_eq!(p.master_inserts[0], Insert::new(FxKind::Delay));
        apply_insert(&mut p, &mut v, MASTER_STRIP, 0, InsertAct::Remove);
        assert_eq!(p.master_inserts.len(), 1);
        assert_eq!(
            fx_rows_for(&p, &[StripKey::StereoOut]),
            2,
            "one effect and an empty slot"
        );
    }

    #[test]
    fn rows_make_room_for_every_send_and_the_strip_draws_with_all_of_it() {
        let mut p = mixer_project();
        p.tracks[0].sends = vec![
            SendSlot {
                bus: Some(1),
                level: 0.5,
                pre: true,
            },
            SendSlot {
                bus: Some(2),
                level: 0.7,
                pre: false,
            },
        ];
        p.tracks[0].inserts = vec![
            Insert::new(FxKind::ChannelEq),
            Insert::new(FxKind::Compressor),
        ];
        p.tracks[0].auto.mode = AutoMode::Latch;
        p.tracks[0].auto.set_point(AutoTarget::Pan, 0.0, 0.5);
        let keys = [StripKey::Track(0), StripKey::Track(1)];
        assert_eq!(send_rows_for(&p, &keys), 3);
        assert_eq!(send_rows_for(&Project::empty(), &[StripKey::Track(0)]), 1);
        let r = rows(0.0, 3, 3);
        assert!(r.output - r.sends >= 3.0 * 17.0);
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let mut s = UiState::new();
        let meters = Meters {
            tracks: vec![(0.5, 0.4), (0.0, 0.0)],
            reduction: vec![6.0, 0.0],
            pitch: Vec::new(),
            fx_input: vec![],
            master_reduction: 0.0,
            master_fx_input: 0.0,
            master: (0.3, 0.3),
        };
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
    }

    #[test]
    fn the_mixer_panel_keeps_a_whole_strip_visible_on_a_short_screen() {
        let mut p = mixer_project();
        let s = UiState::new();

        // A 768-point screen leaves about 600 points under the control bar. Half of it (288)
        // cut the fader off: only the Pan knob and the top of the fader showed (issue #36).
        let room = 600.0;
        let height = panel_height(room, &p, &s.mixer);
        let keys = strip_keys(&p, &s.mixer);
        let r = rows(0.0, fx_rows_for(&p, &keys), send_rows_for(&p, &keys));
        assert!(
            height - TOOLBAR_H - STRIP_FOOTER_H - r.fader_top >= MIN_FADER_H,
            "a {height}-point panel left no fader"
        );
        // It never takes more than the room there is, however short the window.
        assert!(panel_height(300.0, &p, &s.mixer) <= 300.0);
        // A tall window keeps the familiar half-the-room panel, 500 at most.
        assert_eq!(panel_height(2000.0, &p, &s.mixer), 500.0);
        // More sends make the strips taller, and the panel grows with them.
        let before = min_panel_height(&p, &s.mixer);
        p.tracks[0].sends = vec![
            SendSlot {
                bus: Some(1),
                level: 0.5,
                pre: false,
            },
            SendSlot {
                bus: Some(2),
                level: 0.5,
                pre: false,
            },
        ];
        assert!(min_panel_height(&p, &s.mixer) > before);
    }

    #[test]
    fn toolbar_groups_never_overlap_and_give_way_in_order() {
        // Wide panel: modes centred, every filter a button, Sends on Faders shown.
        let f = fit_toolbar(200.0, 1200.0, 2300.0, 520.0);
        assert!(f.filters_inline && f.show_sends);
        assert_eq!(f.modes_left, 1200.0 - MODE_W / 2.0 + 60.0);

        // Narrower: the modes move left of the filters, Sends on Faders goes first.
        let f = fit_toolbar(200.0, 700.0, 1100.0, 520.0);
        assert!(f.filters_inline && !f.show_sends);
        assert!(f.modes_left + MODE_W + TOOLBAR_GAP <= 1100.0 - 520.0);
        assert!(f.modes_left >= 200.0 + TOOLBAR_GAP);

        // Narrower still: the filters fold into one menu.
        let f = fit_toolbar(200.0, 500.0, 700.0, 520.0);
        assert!(!f.filters_inline);
        assert!(f.modes_left + MODE_W + TOOLBAR_GAP <= 700.0 - FILTER_MENU_W);
    }

    #[test]
    fn strips_follow_the_filter_buttons_and_folders_have_none() {
        let all = [true; 8];
        let mut only_aux = [false; 8];
        only_aux[2] = true;
        assert!(strip_visible(TrackKind::Aux, &all));
        assert!(strip_visible(TrackKind::Aux, &only_aux));
        assert!(!strip_visible(TrackKind::Audio, &only_aux));
        assert!(!strip_visible(TrackKind::Instrument, &only_aux));
        assert!(!strip_visible(TrackKind::Aux, &[false; 8]));
        assert!(
            !strip_visible(TrackKind::Folder, &all),
            "a folder has no channel strip"
        );
    }

    #[test]
    fn a_plug_in_that_is_not_installed_is_orange_unless_it_is_silent() {
        assert_eq!(insert_fill(false, false), PLUGIN_BLUE);
        assert_eq!(insert_fill(false, true), PLUGIN_NOT_FOUND);
        assert_eq!(
            (
                PLUGIN_NOT_FOUND.r(),
                PLUGIN_NOT_FOUND.g(),
                PLUGIN_NOT_FOUND.b()
            ),
            (0xe0, 0x8a, 0x1c)
        );
        assert_eq!(insert_fill(true, true), PLUGIN_OFF, "bypass wins");
        assert_eq!(insert_fill(true, false), PLUGIN_OFF);
    }
}
