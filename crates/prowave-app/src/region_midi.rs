//! Logic Pro's MIDI region parameters that change what a region plays without changing its
//! notes: Q-Swing, Q-Strength, Q-Range, Q-Flam, Dynamics, Gate Time, Clip Length and Score.
use egui::{pos2, vec2, Painter, Rect, Ui};
pub(crate) use prowave_document::region_midi::*;

use crate::i18n::tr;
use crate::inspector::{checkbox, drag_value, label, popup, ROW_H};
use crate::model::{Project, RegionParams};
use prowave_studio::inspector::choices::{value_items, RegionFlag};
use prowave_studio::inspector::number::{dynamics_text, gate_text, RegionKind, RegionNum};

/// Where the Region Inspector's rows go: the panel's left edge, the value column and its width.
pub(crate) struct Columns {
    pub left: f32,
    pub vx: f32,
    pub vw: f32,
}

impl Columns {
    pub(crate) fn field(&self, y: f32) -> Rect {
        Rect::from_min_size(pos2(self.vx, y + 2.0), vec2(self.vw, ROW_H - 4.0))
    }
}

/// A number row: a label and a field dragged up and down.
#[allow(clippy::too_many_arguments)]
pub(crate) fn number(
    ui: &Ui,
    g: &Painter,
    c: &Columns,
    y: &mut f32,
    (name, key): (&str, &str),
    num: RegionNum,
    params: &mut RegionParams,
    kind: &RegionKind,
) {
    let n = num.get(params, kind);
    label(g, c.left, *y, name, n.enabled);
    let new = drag_value(
        ui,
        g,
        c.field(*y),
        key,
        n.value,
        n.range,
        n.default,
        n.text,
        n.enabled,
    );
    if let Some(v) = new {
        num.set(params, v);
    }
    *y += ROW_H;
}

/// A check box row of the region.
#[allow(clippy::too_many_arguments)]
pub(crate) fn flag(
    ui: &Ui,
    g: &Painter,
    c: &Columns,
    y: &mut f32,
    (name, key): (&str, &str),
    flag: RegionFlag,
    params: &mut RegionParams,
    enabled: bool,
    at: (&Project, Option<(usize, usize)>),
) {
    label(g, c.left, *y, name, enabled);
    if checkbox(ui, g, pos2(c.vx, *y), key, flag.get(params), enabled) {
        flag.toggle(params, at.0, at.1);
    }
    *y += ROW_H;
}

/// A pick-one row.
#[allow(clippy::too_many_arguments)]
fn choice<T: Copy + PartialEq>(
    ui: &Ui,
    g: &Painter,
    c: &Columns,
    y: &mut f32,
    (name, key): (&str, &str),
    value: &mut T,
    all: &[T],
    text: impl Fn(T) -> String,
    enabled: bool,
) {
    label(g, c.left, *y, name, enabled);
    if let Some(resp) = popup(ui, g, c.field(*y), key, &text(*value), enabled) {
        egui::Popup::menu(&resp).show(|ui| {
            if let Some(item) = crate::native_popup::lines(ui, &value_items(all, *value, &text)) {
                *value = item;
            }
        });
    }
    *y += ROW_H;
}

/// The rows under More. Q-Velocity and Q-Length shape what a groove template gives, so they
/// stay dim until the region is quantized to one.
pub(crate) fn more_rows(
    ui: &Ui,
    g: &Painter,
    c: &Columns,
    y: &mut f32,
    params: &mut RegionParams,
    kind: &RegionKind,
    at: (&Project, Option<(usize, usize)>),
) {
    let enabled = kind.midi;
    let row = (tr("Dynamics:"), "region_dynamics");
    let dynamics = &mut params.midi.dynamics;
    choice(
        ui,
        g,
        c,
        y,
        row,
        dynamics,
        &DYNAMICS,
        dynamics_text,
        enabled,
    );
    let row = (tr("Gate Time:"), "region_gate");
    let gate = &mut params.midi.gate;
    choice(ui, g, c, y, row, gate, &GATES, gate_text, enabled);
    for (name, key, which) in [
        (
            tr("Clip Length:"),
            "region_clip_length",
            RegionFlag::ClipLength,
        ),
        (tr("Score:"), "region_score", RegionFlag::Score),
    ] {
        flag(ui, g, c, y, (name, key), which, params, enabled, at);
    }
    for (row, num) in [
        (
            (tr("Q-Velocity:"), "region_q_velocity"),
            RegionNum::QVelocity,
        ),
        ((tr("Q-Length:"), "region_q_length"), RegionNum::QLength),
        ((tr("Q-Flam:"), "region_q_flam"), RegionNum::Flam),
        ((tr("Q-Range:"), "region_q_range"), RegionNum::QRange),
        (
            (tr("Q-Strength:"), "region_q_strength"),
            RegionNum::Strength,
        ),
    ] {
        number(ui, g, c, y, row, num, params, kind);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::Note;

    fn note(start: f32, len: f32, pitch: u8, vel: u8) -> Note {
        Note {
            start,
            len,
            pitch,
            vel,
            ..Default::default()
        }
    }

    fn starts(notes: &[Note]) -> Vec<f32> {
        notes.iter().map(|n| n.start).collect()
    }

    #[test]
    fn swing_strength_and_range_move_notes_to_the_grid() {
        let notes = [note(0.1, 0.25, 60, 100), note(0.55, 0.25, 60, 100)];
        let mut m = MidiParams::default();
        assert_eq!(starts(&m.play(&notes, Some(0.5), &[])), [0.0, 0.5]);
        assert_eq!(starts(&m.play(&notes, None, &[])), [0.1, 0.55]);
        // Off-beats at two thirds of the pair.
        m.q_swing = 66;
        assert_eq!(starts(&m.play(&notes, Some(0.5), &[])), [0.0, 0.66]);
        m.q_swing = 50;
        m.q_strength = 50;
        let half = starts(&m.play(&notes, Some(0.5), &[]));
        assert!((half[0] - 0.05).abs() < 1e-6 && (half[1] - 0.525).abs() < 1e-6);
        m.q_strength = 100;
        // 0.1 of a quarter is 96 ticks, 0.05 is 48.
        m.q_range = 60;
        assert_eq!(starts(&m.play(&notes, Some(0.5), &[])), [0.1, 0.5]);
        m.q_range = -60;
        assert_eq!(starts(&m.play(&notes, Some(0.5), &[])), [0.0, 0.55]);
    }

    #[test]
    fn flam_rolls_a_chord_from_the_bottom_or_the_top() {
        let chord = [note(1.0, 1.0, 64, 90), note(1.0, 1.0, 60, 90)];
        let mut m = MidiParams {
            q_flam: 96,
            ..MidiParams::default()
        };
        assert_eq!(starts(&m.play(&chord, None, &[])), [1.1, 1.0]);
        m.q_flam = -96;
        assert_eq!(starts(&m.play(&chord, None, &[])), [1.0, 1.1]);
    }

    #[test]
    fn gate_time_and_dynamics_shape_length_and_velocity() {
        let notes = [note(0.0, 0.5, 60, 104), note(2.0, 0.5, 62, 24)];
        let played = |gate, dynamics| {
            let m = MidiParams {
                gate,
                dynamics,
                ..MidiParams::default()
            };
            let out = m.play(&notes, None, &[]);
            (
                out.iter().map(|n| n.len).collect::<Vec<_>>(),
                out.iter().map(|n| n.vel).collect::<Vec<_>>(),
            )
        };
        let same = Dynamics::Percent(100);
        assert_eq!(played(Gate::Percent(200), same).0, [1.0, 1.0]);
        assert_eq!(played(Gate::Legato, same).0, [2.0, 0.5]);
        assert_eq!(played(Gate::Fixed, same).0, [FIXED_LEN, FIXED_LEN]);
        let gate = Gate::Percent(100);
        assert_eq!(played(gate, Dynamics::Percent(50)).1, [84, 44]);
        assert_eq!(played(gate, Dynamics::Percent(200)).1, [127, 1]);
        assert_eq!(played(gate, Dynamics::Fixed).1, [64, 64]);
    }

    #[test]
    fn a_region_plays_them_and_the_inspector_edits_them() {
        use crate::model::{Project, TrackKind};
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_midi_region(0, 1.0, 1.0).unwrap();
        p.add_midi_region(0, 3.0, 1.0).unwrap();
        p.tracks[0].regions[0].notes = vec![note(3.0, 4.0, 60, 100)];
        let played = |p: &Project| {
            let notes = crate::engine_sync::song_notes_for_test(p);
            (notes[0].start_beat, notes[0].end_beat, notes[0].vel)
        };
        assert_eq!(played(&p), (3.0, 7.0, 100));
        let midi = &mut p.tracks[0].regions[0].params.midi;
        (midi.clip_length, midi.dynamics) = (true, Dynamics::Fixed);
        assert_eq!(played(&p), (3.0, 4.0, 64));

        // The Inspector's Loop box fills up to the next region, and More edits Score.
        let mut s = crate::UiState::new();
        s.tracks.select_only(0, 0);
        s.inspector.more_open = true;
        let meters = crate::mixer::Meters::default();
        let mut h = Harness::new(400.0, 900.0);
        h.settle(|ui| crate::inspector::show(ui, &mut p, &mut s, &meters));
        for key in ["region_loop", "region_score"] {
            let box_id = egui::Id::unique(("inspector", ("check", key)));
            let at = h.ctx.read_response(box_id).expect(key).rect.center();
            h.click(at, |ui| crate::inspector::show(ui, &mut p, &mut s, &meters));
        }
        let params = p.tracks[0].regions[0].params;
        assert_eq!(params.loop_beats, 4.0);
        assert!(!params.midi.score);
    }

    #[test]
    fn the_project_file_keeps_them_and_clamps_nonsense() {
        assert_eq!(MidiParams::default().to_doc(), None);
        let m = MidiParams {
            q_swing: 62,
            q_strength: 80,
            q_range: -12,
            q_flam: 30,
            dynamics: Dynamics::Fixed,
            gate: Gate::Legato,
            clip_length: true,
            score: false,
            groove: Some(2),
            q_velocity: -40,
            q_length: 100,
        };
        assert_eq!(MidiParams::from_doc(m.to_doc().as_ref()), m);
        let odd = prowave_project::RegionMidiDoc {
            q_swing: 200,
            q_strength: 250,
            q_range: i16::MIN,
            q_flam: i16::MAX,
            dynamics: 9000,
            gate: 9000,
            clip_length: false,
            score: true,
            groove: None,
            q_velocity: i8::MIN,
            q_length: i8::MAX,
        };
        let m = MidiParams::from_doc(Some(&odd));
        assert_eq!((m.q_velocity, m.q_length), (-100, 100));
        assert_eq!(
            (m.q_swing, m.q_strength, m.q_range, m.q_flam),
            (75, 100, -960, 960)
        );
        assert_eq!(
            (m.dynamics, m.gate),
            (Dynamics::Percent(400), Gate::Percent(400))
        );
    }
}
