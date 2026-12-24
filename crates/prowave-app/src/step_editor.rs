//! The interface of [`prowave_studio::step_editor`].
pub(crate) use prowave_studio::step_editor::*;

use crate::drummers;
use crate::egui_edge::ToColor32;
use crate::i18n::{tr, trf};
#[cfg(test)]
use crate::model::Track;
#[cfg(test)]
use crate::model::TrackKind;
use crate::model::{Generator, Project};
#[cfg(test)]
use crate::pattern::{drums, PatternParams};
use crate::pattern::{parts, Direction, DrumStyle, DrummerParams, StepRate, MAX_ROWS};
use crate::piano_color::velocity_color;
use crate::piano_roll::Area;
use crate::widgets::{BLUE, TEXT, TEXT_DIM};
use crate::UiState;
pub(crate) mod grid;
pub(crate) mod library;
use egui::{
    pos2, vec2, Align, Align2, Color32, FontId, Layout, Rect, Sense, Stroke, StrokeKind, Ui,
    UiBuilder,
};
use prowave_studio::step_editor::{drummer, edit};
pub(crate) use values::EditMode;

const BG: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
const STRIP_BG: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x3c);
const STRIP_H: f32 = 32.0;
const ROW_H: f32 = 24.0;
const LABEL_W: f32 = 124.0;
/// Width of the Drummer's controls.
const PANEL_W: f32 = 330.0;
/// Width of the Pattern Browser.
const BROWSER_W: f32 = 170.0;

/// Draws the editor for the Pattern or Drummer region `ri` of track `ti` in `body`.
pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize, ri: usize, body: Rect) {
    let g = ui.painter_at(body);
    g.rect_filled(body, 0.0, BG);
    let drummer = matches!(
        p.tracks[ti].regions[ri]
            .generated
            .as_ref()
            .map(|g| &g.source),
        Some(Generator::Drummer(_))
    );
    if drummer {
        show_drummer(ui, p, s, ti, ri, body);
    } else {
        show_pattern(ui, p, s, ti, ri, body);
    }
}

fn strip(ui: &Ui, body: Rect) -> Rect {
    let strip = Rect::from_min_size(body.min, vec2(body.width(), STRIP_H));
    let g = ui.painter_at(strip);
    g.rect_filled(strip, 0.0, STRIP_BG);
    g.line_segment(
        [strip.left_bottom(), strip.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x24)),
    );
    strip
}

/// A child of `ui` limited to `rect`, laying out left to right.
fn row_ui(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            add(ui);
        },
    );
}

// ------------------------------------------------------------------------- pattern

fn show_pattern(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize, ri: usize, body: Rect) {
    let Some(Generator::Pattern(mut pat)) = p.tracks[ti].regions[ri]
        .generated
        .as_ref()
        .map(|g| g.source.clone())
    else {
        return;
    };
    let strip = strip(ui, body);
    let drums = is_drum_track(&p.tracks[ti]);
    let mut changed = false;
    let mut convert = false;
    let mut mode = s.steps.mode;

    // ---- settings
    row_ui(ui, strip.shrink2(vec2(10.0, 4.0)), |ui| {
        ui.label(tr("Steps:"));
        let mut steps = pat.steps as u32;
        if ui
            .add(egui::DragValue::new(&mut steps).range(1..=64))
            .changed()
        {
            pat.steps = steps as usize;
            changed = true;
        }
        ui.label(tr("Rate:"));
        egui::ComboBox::from_id_salt("pattern_rate")
            .selected_text(pat.rate.name())
            .width(64.0)
            .show_ui(ui, |ui| {
                for r in StepRate::ALL {
                    if ui.selectable_label(pat.rate == r, r.name()).clicked() {
                        pat.rate = r;
                        changed = true;
                    }
                }
            });
        ui.label(tr("Swing:"));
        let mut swing = (pat.swing * 100.0).round() as u32;
        if ui
            .add(egui::DragValue::new(&mut swing).range(0..=50).suffix(" %"))
            .changed()
        {
            pat.swing = swing as f32 / 100.0;
            changed = true;
        }
        ui.label(tr("Gate:"));
        let mut gate = (pat.gate * 100.0).round() as u32;
        if ui
            .add(egui::DragValue::new(&mut gate).range(5..=100).suffix(" %"))
            .changed()
        {
            pat.gate = gate as f32 / 100.0;
            changed = true;
        }
        ui.label(tr("Direction:"));
        egui::ComboBox::from_id_salt("pattern_direction")
            .selected_text(direction_name(pat.direction))
            .width(84.0)
            .show_ui(ui, |ui| {
                for d in Direction::ALL {
                    if ui
                        .selectable_label(pat.direction == d, direction_name(d))
                        .clicked()
                    {
                        pat.direction = d;
                        changed = true;
                    }
                }
            });
        ui.label(tr("Edit:"));
        egui::ComboBox::from_id_salt("pattern_mode")
            .selected_text(mode.name())
            .width(110.0)
            .show_ui(ui, |ui| {
                for m in EditMode::ALL {
                    if ui.selectable_label(mode == m, m.name()).clicked() {
                        mode = m;
                    }
                }
            });
        for (on, label) in [
            (&mut s.steps.browser, tr("Browser")),
            (&mut s.steps.learn, tr("Learn")),
            (&mut s.steps.live, tr("Live Record")),
        ] {
            if ui.selectable_label(*on, label).clicked() {
                *on = !*on;
            }
        }
        if ui.selectable_label(pat.mono, tr("Mono")).clicked() {
            edit::toggle_mono(&mut pat);
            changed = true;
        }
        if edit::can_vary(&pat) && ui.button(tr("New Variation")).clicked() {
            pat.seed = pat.seed.wrapping_add(1);
            changed = true;
        }
        let room = pat.rows.len() < MAX_ROWS;
        if ui
            .add_enabled(room, egui::Button::new(tr("Add Row")))
            .clicked()
        {
            changed |= edit::add_row(&mut pat, drums);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(tr("Convert to MIDI Region")).clicked() {
                convert = true;
            }
        });
    });

    s.steps.mode = mode;

    let mut area = Rect::from_min_max(pos2(body.left(), strip.bottom()), body.max);
    if s.steps.browser {
        let side = Rect::from_min_max(area.min, pos2(area.left() + BROWSER_W, area.bottom()));
        area.min.x = side.right();
        if let Some(chosen) = library::show(ui, &mut s.steps.library, side) {
            pat = chosen;
            changed = true;
        }
    }
    changed |= grid::show(ui, p, s, (ti, ri), area, &mut pat);

    if changed {
        edit::commit(p, (ti, ri), pat);
    }
    if convert {
        p.convert_to_midi_region(ti, ri);
    }
}

// ------------------------------------------------------------------------- drummer

fn show_drummer(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize, ri: usize, body: Rect) {
    let Some(Generator::Drummer(mut d)) = p.tracks[ti].regions[ri]
        .generated
        .as_ref()
        .map(|g| g.source.clone())
    else {
        return;
    };
    let _ = s;
    let mut changed = false;
    let mut convert = false;
    let g = ui.painter_at(body);

    // ---- the controls on the left
    let panel = Rect::from_min_size(body.min, vec2(PANEL_W, body.height()));
    g.rect_filled(panel, 0.0, STRIP_BG);
    g.line_segment(
        [panel.right_top(), panel.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x24)),
    );
    let pad = Rect::from_min_size(
        pos2(panel.left() + 14.0, panel.top() + 12.0),
        vec2(176.0, 128.0),
    );
    changed |= xy_pad(ui, &g, pad, &mut d, (ti, ri));
    let followable = drummer::followable(p, ti);

    // Style and variation beside the pad.
    let side = Rect::from_min_max(
        pos2(pad.right() + 12.0, pad.top()),
        pos2(panel.right() - 12.0, pad.bottom()),
    );
    ui.scope_builder(UiBuilder::new().max_rect(side), |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        egui::ComboBox::from_id_salt("drummer_name")
            .selected_text(drummers::drummer(d.drummer).name)
            .width(side.width() - 8.0)
            .show_ui(ui, |ui| {
                for (i, who) in drummers::DRUMMERS.iter().enumerate() {
                    let on = usize::from(d.drummer) == i;
                    if ui.selectable_label(on, who.name).clicked() {
                        drummers::pick(&mut d, i as u8);
                        changed = true;
                    }
                }
            });
        egui::ComboBox::from_id_salt("drummer_style")
            .selected_text(style_name(d.style))
            .width(side.width() - 8.0)
            .show_ui(ui, |ui| {
                for style in DrumStyle::ALL {
                    if ui
                        .selectable_label(d.style == style, style_name(style))
                        .clicked()
                    {
                        drummer::set_style(&mut d, style);
                        changed = true;
                    }
                }
            });
        ui.label(trf("Variation {}", &[&d.seed]));
        if ui.button(tr("New Variation")).clicked() {
            drummer::new_variation(&mut d);
            changed = true;
        }
    });

    let lower = Rect::from_min_max(
        pos2(panel.left() + 14.0, pad.bottom() + 28.0),
        pos2(panel.right() - 14.0, panel.bottom() - 6.0),
    );
    ui.scope_builder(UiBuilder::new().max_rect(lower), |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.spacing_mut().slider_width = 150.0;
        let mut swing = d.swing as u32;
        if ui
            .add(egui::Slider::new(&mut swing, 0..=100).text(tr("Swing")))
            .changed()
        {
            d.swing = swing as u8;
            changed = true;
        }
        let mut fills = d.fills as u32;
        if ui
            .add(egui::Slider::new(&mut fills, 0..=100).text(tr("Fills")))
            .changed()
        {
            d.fills = fills as u8;
            changed = true;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for part in parts::LIST {
                let on = d.parts & part != 0;
                if ui.selectable_label(on, part_name(part)).clicked() {
                    drummer::toggle_part(&mut d, part);
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Follow:"));
            egui::ComboBox::from_id_salt("drummer_follow")
                .selected_text(d.follow.as_deref().unwrap_or(tr("None")))
                .width(140.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(d.follow.is_none(), tr("None"))
                        .clicked()
                    {
                        d.follow = None;
                        changed = true;
                    }
                    for name in &followable {
                        let on = d.follow.as_ref() == Some(name);
                        if ui.selectable_label(on, name).clicked() {
                            d.follow = Some(name.clone());
                            changed = true;
                        }
                    }
                });
        });
        if ui.button(tr("Convert to MIDI Region")).clicked() {
            convert = true;
        }
    });

    lanes_view(ui, p, (ti, ri), body, panel, &d);

    if changed {
        drummer::commit(p, (ti, ri), d);
    }
    if convert {
        p.convert_to_midi_region(ti, ri);
    }
}

/// What the Drummer plays, one lane for each piece of the kit, right of the controls.
fn lanes_view(
    ui: &Ui,
    p: &Project,
    (ti, ri): (usize, usize),
    body: Rect,
    panel: Rect,
    d: &DrummerParams,
) {
    let area = Rect::from_min_max(pos2(panel.right() + 8.0, body.top() + 8.0), body.max);
    let at = Area::new(area.left(), area.top(), area.width(), area.height());
    let shown = drummer::lanes(p, (ti, ri), at, 92.0);
    let rect = |a: Area| Rect::from_min_max(pos2(a.x, a.y), pos2(a.right(), a.bottom()));
    let lg = ui.painter_at(area);
    for &(part, lane) in &shown.lanes {
        let lane = rect(lane);
        lg.rect_filled(lane, 3.0, Color32::from_gray(0x33));
        let on = d.parts & part != 0;
        lg.text(
            lane.left_center() + vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            part_name(part),
            FontId::proportional(12.0),
            if on { TEXT } else { TEXT_DIM },
        );
    }
    let grid = Rect::from_min_max(pos2(area.left() + 92.0, area.top()), area.max);
    let lg = lg.with_clip_rect(grid.intersect(area));
    for &x in &shown.bars {
        lg.line_segment(
            [pos2(x, area.top()), pos2(x, shown.bottom)],
            Stroke::new(1.0, Color32::from_gray(0x5a)),
        );
    }
    for &(note, vel) in &shown.notes {
        lg.rect_filled(rect(note), 1.0, velocity_color(vel).color32());
    }
    if let Some(x) = shown.playhead {
        lg.line_segment(
            [pos2(x, area.top()), pos2(x, shown.bottom)],
            Stroke::new(1.0, Color32::WHITE),
        );
    }
}

/// The Drummer's pad: busyness across, loudness up. Returns whether a drag changed them.
fn xy_pad(
    ui: &mut Ui,
    g: &egui::Painter,
    pad: Rect,
    d: &mut DrummerParams,
    (ti, ri): (usize, usize),
) -> bool {
    g.rect_filled(pad, 4.0, Color32::from_gray(0x22));
    for k in 1..4 {
        let t = k as f32 / 4.0;
        let line = Stroke::new(1.0, Color32::from_gray(0x34));
        g.line_segment(
            [
                pos2(pad.left() + pad.width() * t, pad.top()),
                pos2(pad.left() + pad.width() * t, pad.bottom()),
            ],
            line,
        );
        g.line_segment(
            [
                pos2(pad.left(), pad.top() + pad.height() * t),
                pos2(pad.right(), pad.top() + pad.height() * t),
            ],
            line,
        );
    }
    g.rect_stroke(
        pad,
        4.0,
        Stroke::new(1.0, Color32::from_gray(0x50)),
        StrokeKind::Inside,
    );
    let small = FontId::proportional(10.5);
    g.text(
        pad.left_top() + vec2(5.0, 3.0),
        Align2::LEFT_TOP,
        tr("Loud"),
        small.clone(),
        TEXT_DIM,
    );
    g.text(
        pad.left_bottom() + vec2(5.0, -3.0),
        Align2::LEFT_BOTTOM,
        tr("Soft"),
        small.clone(),
        TEXT_DIM,
    );
    g.text(
        pad.left_bottom() + vec2(0.0, 3.0),
        Align2::LEFT_TOP,
        tr("Simple"),
        small.clone(),
        TEXT_DIM,
    );
    g.text(
        pad.right_bottom() + vec2(0.0, 3.0),
        Align2::RIGHT_TOP,
        tr("Complex"),
        small,
        TEXT_DIM,
    );
    let resp = ui.interact(
        pad,
        ui.scope_id().with(("drummer_pad", ti, ri)),
        Sense::click_and_drag(),
    );
    let mut changed = false;
    if let (true, Some(pt)) = (
        resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on(),
        resp.interact_pointer_pos(),
    ) {
        let x = (pt.x - pad.left()) / pad.width();
        let y = (pt.y - pad.top()) / pad.height();
        changed |= drummer::set_pad(d, x, y);
    }
    let dot = pos2(
        pad.left() + pad.width() * d.complexity.min(100) as f32 / 100.0,
        pad.bottom() - pad.height() * d.loudness.min(100) as f32 / 100.0,
    );
    g.circle_filled(dot, 7.0, BLUE);
    g.circle_stroke(dot, 7.0, Stroke::new(1.5, Color32::WHITE));
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piano_roll::Audition;
    use edit::{next_row_pitch, velocity_at};
    use prowave_studio::step_editor::{drum_name, row_name};

    #[test]
    fn rows_are_named_after_drums_or_notes() {
        assert_eq!(note_name(60), "C3");
        assert_eq!(note_name(61), "C#3");
        assert_eq!(note_name(0), "C-2");
        assert_eq!(row_name(36, true), "Kick");
        assert_eq!(row_name(36, false), "C1");
        assert_eq!(row_name(37, true), "C#1", "no drum there: its note");
        // Every pitch the Drummer plays has a name.
        for pitch in [
            36, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 54, 56,
        ] {
            assert!(drum_name(pitch).is_some(), "{pitch}");
        }
    }

    #[test]
    fn a_new_row_takes_the_next_drum_or_a_lower_pitch() {
        let mut p = PatternParams::drums();
        // The drum pattern already has a kick, snare, clap, hats, tom and crash.
        assert_eq!(next_row_pitch(&p, true), drums::RIDE);
        assert_eq!(next_row_pitch(&p, false), 34);
        p.rows.clear();
        assert_eq!(next_row_pitch(&p, true), drums::KICK);
        assert_eq!(next_row_pitch(&p, false), 60);
        let m = PatternParams::melodic();
        assert_eq!(next_row_pitch(&m, false), 53);
    }

    #[test]
    fn the_height_of_a_click_is_its_velocity() {
        let cell = Area::new(0.0, 100.0, 30.0, 24.0);
        assert_eq!(velocity_at(100.0, cell), 127);
        assert_eq!(
            velocity_at(124.0, cell),
            16,
            "the bottom is soft, not silent"
        );
        assert!(velocity_at(112.0, cell) > 55 && velocity_at(112.0, cell) < 75);
        assert_eq!(velocity_at(0.0, cell), 127);
    }

    #[test]
    fn drum_tracks_are_the_drummer_and_kit_instruments() {
        let drummer = Track::new("D", TrackKind::Drummer);
        assert!(is_drum_track(&drummer));
        let mut synth = Track::new("S", TrackKind::Instrument);
        assert!(!is_drum_track(&synth));
        synth.instrument = Some("Drum Machine");
        assert!(is_drum_track(&synth));
    }

    // ---- the editors with a pointer, in a headless egui (see ui_test.rs)

    use crate::ui_test::Harness;
    use egui::PointerButton;

    const W: f32 = 1000.0;
    const H: f32 = 420.0;

    fn body() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(W, H))
    }

    /// Where a step of the pattern editor is, in a `body()` scrolled to the top.
    fn pattern_cell(steps: usize, row: usize, step: usize) -> Rect {
        let grid_left = LABEL_W;
        let cw = ((W - grid_left - 12.0) / steps as f32).clamp(10.0, 64.0);
        Rect::from_min_size(
            pos2(
                grid_left + step as f32 * cw,
                STRIP_H + 4.0 + row as f32 * ROW_H,
            ),
            vec2(cw, ROW_H),
        )
    }

    struct Rig {
        p: Project,
        s: UiState,
        h: Harness,
        t: usize,
        r: usize,
    }

    impl Rig {
        fn pattern() -> Self {
            let mut p = Project::empty();
            let t = p.add_track(TrackKind::Instrument);
            let r = p.add_generated_region(t, false, 1.0).unwrap();
            Self::with(p, t, r)
        }

        fn drummer() -> Self {
            let mut p = Project::empty();
            let t = p.add_track(TrackKind::Drummer);
            let r = p.add_generated_region(t, true, 1.0).unwrap();
            Self::with(p, t, r)
        }

        fn with(p: Project, t: usize, r: usize) -> Self {
            let mut rig = Self {
                p,
                s: UiState::new(),
                h: Harness::new(W, H),
                t,
                r,
            };
            rig.settle();
            rig
        }

        fn settle(&mut self) {
            let (p, s, t, r) = (&mut self.p, &mut self.s, self.t, self.r);
            self.h.settle(|ui| show(ui, p, s, t, r, body()));
        }

        fn click(&mut self, pos: egui::Pos2) {
            let (p, s, t, r) = (&mut self.p, &mut self.s, self.t, self.r);
            self.h.click(pos, |ui| show(ui, p, s, t, r, body()));
        }

        fn right_click(&mut self, pos: egui::Pos2) {
            let (p, s, t, r) = (&mut self.p, &mut self.s, self.t, self.r);
            self.h.right_click(pos, |ui| show(ui, p, s, t, r, body()));
        }

        fn drag(&mut self, path: &[egui::Pos2], button: PointerButton) {
            let (p, s, t, r) = (&mut self.p, &mut self.s, self.t, self.r);
            self.h.drag(path, button, |ui| show(ui, p, s, t, r, body()));
        }

        fn pattern_params(&self) -> PatternParams {
            match &self.p.tracks[self.t].regions[self.r]
                .generated
                .as_ref()
                .unwrap()
                .source
            {
                Generator::Pattern(p) => p.clone(),
                other => panic!("{other:?}"),
            }
        }

        fn drummer_params(&self) -> DrummerParams {
            match &self.p.tracks[self.t].regions[self.r]
                .generated
                .as_ref()
                .unwrap()
                .source
            {
                Generator::Drummer(d) => d.clone(),
                other => panic!("{other:?}"),
            }
        }

        fn notes(&self) -> usize {
            self.p.tracks[self.t].regions[self.r].notes.len()
        }
    }

    #[test]
    fn clicking_an_empty_step_switches_it_on_and_the_notes_follow() {
        let mut rig = Rig::pattern();
        assert_eq!(rig.notes(), 0);
        // Near the top of the cell: a hard step.
        let c = pattern_cell(16, 2, 4);
        rig.click(pos2(c.center().x, c.top() + 2.0));
        let pat = rig.pattern_params();
        assert!(pat.rows[2].steps[4] >= 110, "{}", pat.rows[2].steps[4]);
        assert_eq!(pat.rows[2].steps.iter().filter(|v| **v > 0).count(), 1);
        // Four bars of 4/4 loop the one bar of 16 steps four times.
        let notes = &rig.p.tracks[rig.t].regions[rig.r].notes;
        assert_eq!(notes.len(), 4);
        assert_eq!(notes[0].start, 1.0);
        assert_eq!(notes[0].pitch, pat.rows[2].pitch);
        // Near the bottom: soft.
        let c = pattern_cell(16, 3, 9);
        rig.click(pos2(c.center().x, c.bottom() - 2.0));
        assert!(rig.pattern_params().rows[3].steps[9] < 40);
    }

    #[test]
    fn clicking_a_step_that_is_on_switches_it_off_and_dragging_in_it_sets_its_velocity() {
        let mut rig = Rig::pattern();
        let c = pattern_cell(16, 0, 1);
        rig.click(c.center());
        assert!(rig.pattern_params().rows[0].steps[1] > 0);
        rig.click(c.center());
        assert_eq!(
            rig.pattern_params().rows[0].steps[1],
            0,
            "a click switched it off"
        );
        assert_eq!(rig.notes(), 0);
        // On again; dragging down inside it makes it softer instead of switching it off.
        rig.click(pos2(c.center().x, c.top() + 2.0));
        let loud = rig.pattern_params().rows[0].steps[1];
        rig.drag(
            &[
                pos2(c.center().x, c.top() + 3.0),
                pos2(c.center().x, c.top() + 12.0),
                pos2(c.center().x, c.bottom() - 1.0),
            ],
            PointerButton::Primary,
        );
        let soft = rig.pattern_params().rows[0].steps[1];
        assert!(soft > 0 && soft < loud / 2, "{loud} -> {soft}");
    }

    #[test]
    fn dragging_across_steps_paints_them_and_a_right_drag_clears_them() {
        let mut rig = Rig::pattern();
        let y = pattern_cell(16, 1, 0).center().y;
        let x = |k: usize| pattern_cell(16, 1, k).center().x;
        rig.drag(
            &[pos2(x(3), y), pos2(x(4), y), pos2(x(5), y), pos2(x(6), y)],
            PointerButton::Primary,
        );
        let on: Vec<usize> = (0..16)
            .filter(|k| rig.pattern_params().rows[1].steps[*k] > 0)
            .collect();
        assert_eq!(on, [3, 4, 5, 6]);
        rig.drag(&[pos2(x(4), y), pos2(x(5), y)], PointerButton::Secondary);
        let on: Vec<usize> = (0..16)
            .filter(|k| rig.pattern_params().rows[1].steps[*k] > 0)
            .collect();
        assert_eq!(on, [3, 6]);
        rig.right_click(pos2(x(3), y));
        assert_eq!(rig.pattern_params().rows[1].steps[3], 0);
    }

    #[test]
    fn the_edit_modes_set_chance_repeat_and_tie_on_steps_that_are_on() {
        let mut rig = Rig::pattern();
        for k in [2, 3] {
            rig.click(pattern_cell(16, 0, k).center());
        }
        // Chance: a drag to the bottom of the step lowers it; an empty step is left alone.
        rig.s.steps.mode = EditMode::Chance;
        let c = pattern_cell(16, 0, 2);
        rig.drag(
            &[
                pos2(c.center().x, c.top() + 3.0),
                pos2(c.center().x, c.top() + 10.0),
                pos2(c.center().x, c.bottom() - 4.0),
            ],
            PointerButton::Primary,
        );
        let chance = rig.pattern_params().rows[0].chance[2];
        assert!(chance < 30, "{chance}");
        rig.click(pattern_cell(16, 0, 7).center());
        assert_eq!(
            rig.pattern_params().rows[0].steps[7],
            0,
            "no step made in this mode"
        );
        assert_eq!(rig.pattern_params().rows[0].chance[7], 100);
        // Repeat: each click counts up to 4 and round to 1; a right-click resets.
        rig.s.steps.mode = EditMode::Repeat;
        let c = pattern_cell(16, 0, 3).center();
        let seen: Vec<u8> = (0..5)
            .map(|_| {
                rig.click(c);
                rig.pattern_params().rows[0].repeat[3]
            })
            .collect();
        assert_eq!(seen, [2, 3, 4, 1, 2]);
        rig.right_click(c);
        assert_eq!(rig.pattern_params().rows[0].repeat[3], 1);
        // Tie: a click ties the step to the one before, another unties it.
        rig.s.steps.mode = EditMode::Tie;
        rig.click(c);
        assert!(rig.pattern_params().rows[0].tie[3]);
        // (The chance of step 2 is put back, so every bar plays.)
        if let Some(g) = rig.p.tracks[rig.t].regions[rig.r].generated.as_mut() {
            if let Generator::Pattern(pat) = &mut g.source {
                pat.rows[0].chance[2] = 100;
            }
        }
        rig.p.regenerate(rig.t, rig.r);
        // Steps 2 and 3 are tied: one note a bit longer than two steps' worth, repeated in
        // each of the four bars.
        let notes = &rig.p.tracks[rig.t].regions[rig.r].notes;
        assert_eq!(notes.len(), 4);
        assert!(
            notes[0].len > 0.25 && notes[0].len < 0.6,
            "{}",
            notes[0].len
        );
        rig.click(c);
        assert!(!rig.pattern_params().rows[0].tie[3]);
        assert_eq!(rig.notes(), 8);
    }

    #[test]
    fn dragging_a_rows_name_changes_its_pitch_and_it_sounds_while_held() {
        let mut rig = Rig::pattern();
        let before = rig.pattern_params().rows[1].pitch;
        let y = STRIP_H + 4.0 + 1.0 * ROW_H + ROW_H / 2.0;
        let x = 40.0;
        let (p, s, t, r) = (&mut rig.p, &mut rig.s, rig.t, rig.r);
        rig.h.press(pos2(x, y), PointerButton::Primary, |ui| {
            show(ui, p, s, t, r, body())
        });
        assert!(
            rig.s
                .audition
                .iter()
                .any(|a| matches!(a, Audition::On { pitch, .. } if *pitch == before)),
            "it sounds"
        );
        let (p, s, t, r) = (&mut rig.p, &mut rig.s, rig.t, rig.r);
        for dy in [-6.0, -12.0, -20.0] {
            rig.h
                .frame(vec![egui::Event::PointerMoved(pos2(x, y + dy))], |ui| {
                    show(ui, p, s, t, r, body())
                });
        }
        rig.h
            .release(pos2(x, y - 20.0), PointerButton::Primary, |ui| {
                show(ui, p, s, t, r, body())
            });
        rig.h.frame(vec![], |ui| show(ui, p, s, t, r, body()));
        // egui starts a drag after a few points of movement, so 20 points up is one or two
        // semitones.
        let moved = rig.pattern_params().rows[1].pitch as i32 - before as i32;
        assert!((1..=2).contains(&moved), "{moved}");
        assert!(
            rig.s
                .audition
                .iter()
                .any(|a| matches!(a, Audition::Off { .. })),
            "and it stops"
        );
    }

    #[test]
    fn the_drummer_pad_sets_complexity_and_loudness_and_the_notes_follow() {
        let mut rig = Rig::drummer();
        let pad = Rect::from_min_size(pos2(14.0, 12.0), vec2(176.0, 128.0));
        rig.click(pad.center());
        let d = rig.drummer_params();
        assert!(
            (48..=52).contains(&d.complexity) && (48..=52).contains(&d.loudness),
            "{d:?}"
        );
        rig.drag(
            &[
                pad.center(),
                pad.right_top() + vec2(-10.0, 10.0),
                pad.right_top() + vec2(30.0, -30.0),
            ],
            PointerButton::Primary,
        );
        let d = rig.drummer_params();
        assert_eq!(
            (d.complexity, d.loudness),
            (100, 100),
            "dragged past the corner"
        );
        let busy = rig.notes();
        rig.drag(
            &[
                pad.center(),
                pad.left_bottom() + vec2(5.0, -5.0),
                pad.left_bottom() + vec2(-30.0, 30.0),
            ],
            PointerButton::Primary,
        );
        let d = rig.drummer_params();
        assert_eq!((d.complexity, d.loudness), (0, 0));
        assert!(
            rig.notes() < busy,
            "a simple, soft drummer plays less ({} vs {busy})",
            rig.notes()
        );
    }

    #[test]
    fn both_editors_draw_at_small_sizes_without_trouble() {
        for (w, h) in [(1000.0, 420.0), (640.0, 200.0), (300.0, 120.0)] {
            for drummer in [false, true] {
                let mut rig = if drummer {
                    Rig::drummer()
                } else {
                    Rig::pattern()
                };
                rig.h = Harness::new(w, h);
                let body = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h));
                let (p, s, t, r) = (&mut rig.p, &mut rig.s, rig.t, rig.r);
                for _ in 0..3 {
                    rig.h.frame(vec![], |ui| show(ui, p, s, t, r, body));
                }
            }
        }
    }

    #[test]
    fn a_drum_machine_track_is_a_drum_track_and_its_rows_are_named_after_its_pads() {
        use crate::drum_kit::DrumsUse;
        let mut t = Track::new("Beats", TrackKind::Instrument);
        assert!(!is_drum_track(&t));
        t.drums = Some(DrumsUse::new());
        assert!(is_drum_track(&t));
        let mut kit = DrumsUse::new();
        assert_eq!(row_label(36, true, Some(&kit)), "Kick");
        assert_eq!(row_label(46, true, Some(&kit)), "Open Hi-Hat");
        kit.pads[1].set_sound(1, std::path::Path::new("/kits/snap.wav"));
        assert_eq!(row_label(37, true, Some(&kit)), "snap.wav");
        // Outside the pads it falls back to the General MIDI name, then the note.
        assert_eq!(row_label(84, true, Some(&kit)), "C5");
        assert_eq!(row_label(36, true, None), "Kick");
    }

    #[test]
    fn value_modes_are_set_with_the_pointer_in_the_grid() {
        let mut rig = Rig::pattern();
        // A melodic pattern starts with a note to work on.
        rig.click(pattern_cell(16, 0, 1).center());
        let steps = rig.pattern_params().steps;
        rig.s.steps.mode = EditMode::Loop;
        rig.click(pattern_cell(steps, 0, 7).center());
        assert_eq!(rig.pattern_params().rows[0].opts.loop_range(steps), 0..8);
        rig.right_click(pattern_cell(steps, 0, 2).center());
        assert_eq!(rig.pattern_params().rows[0].opts.loop_range(steps), 2..8);

        rig.s.steps.mode = EditMode::Note;
        let on = rig.pattern_params().rows[0]
            .steps
            .iter()
            .position(|&v| v > 0)
            .unwrap();
        let cell = pattern_cell(steps, 0, on);
        rig.click(pos2(cell.center().x, cell.top() + 0.5));
        assert_eq!(rig.pattern_params().rows[0].opts.note_at(on), 12);

        // The value lanes under a row set their own value in any mode.
        if let Some(g) = rig.p.tracks[rig.t].regions[rig.r].generated.as_mut() {
            if let Generator::Pattern(pat) = &mut g.source {
                pat.rows[0].opts.subrows = true;
            }
        }
        let lane = cell.bottom() + 1.5 * grid::SUB_H;
        rig.click(pos2(cell.center().x, lane));
        let gate = rig.pattern_params().rows[0].opts.gate_at(on);
        assert!((30..=70).contains(&gate), "{gate}");
    }
}
