//! Logic Pro's MIDI region parameters that change what a region plays without changing its
//! notes: Q-Swing, Q-Strength, Q-Range, Q-Flam, Dynamics, Gate Time, Clip Length and Score.

use egui::{pos2, vec2, Painter, Rect, Ui};

use crate::groove::Saved;
use crate::groove_quantize::{in_range, quantize, Shape};
use crate::i18n::tr;
use crate::inspector::{checkbox, drag_value, label, popup, ROW_H};
use crate::model::Note;

/// Ticks in a quarter note, the unit of Q-Range and Q-Flam.
const TICKS: f32 = 960.0;
/// What Gate Time: Fixed makes every note last, in quarter notes.
const FIXED_LEN: f32 = 1.0 / 16.0;

/// Dynamics: how far velocities stand from the middle (64).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dynamics {
    /// In percent; 100 leaves them as they are.
    Percent(u16),
    /// Every note at 64.
    Fixed,
}

/// Gate Time: how long notes sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// In percent of the written length.
    Percent(u16),
    /// Each note lasts until the next one starts.
    Legato,
    /// Every note very short.
    Fixed,
}

pub const DYNAMICS: [Dynamics; 9] = [
    Dynamics::Percent(25),
    Dynamics::Percent(50),
    Dynamics::Percent(75),
    Dynamics::Percent(100),
    Dynamics::Percent(150),
    Dynamics::Percent(200),
    Dynamics::Percent(300),
    Dynamics::Percent(400),
    Dynamics::Fixed,
];

pub const GATES: [Gate; 10] = [
    Gate::Fixed,
    Gate::Percent(25),
    Gate::Percent(50),
    Gate::Percent(75),
    Gate::Percent(100),
    Gate::Percent(150),
    Gate::Percent(200),
    Gate::Percent(300),
    Gate::Percent(400),
    Gate::Legato,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiParams {
    /// Where every second grid step falls, in percent of a pair of steps (50: even).
    pub q_swing: u8,
    /// How far notes move to the grid, in percent.
    pub q_strength: u8,
    /// In ticks: above 0 only notes this close to the grid move, below 0 only notes further
    /// from it than that; 0 moves all.
    pub q_range: i16,
    /// Ticks between the notes of a chord: above 0 from the lowest, below 0 from the highest.
    pub q_flam: i16,
    pub dynamics: Dynamics,
    pub gate: Gate,
    /// Notes end where the region ends.
    pub clip_length: bool,
    /// The region is shown in the score.
    pub score: bool,
    /// Quantize to this groove template of the project instead of to a grid.
    pub groove: Option<u16>,
    /// How far notes take the groove's velocities and lengths, -100 to 100 percent.
    pub q_velocity: i8,
    pub q_length: i8,
}

impl Default for MidiParams {
    fn default() -> Self {
        Self {
            q_swing: 50,
            q_strength: 100,
            q_range: 0,
            q_flam: 0,
            dynamics: Dynamics::Percent(100),
            gate: Gate::Percent(100),
            clip_length: false,
            score: true,
            groove: None,
            q_velocity: 0,
            q_length: 0,
        }
    }
}

pub const SWING_RANGE: (i32, i32) = (25, 75);
pub const TICK_RANGE: (i32, i32) = (-960, 960);

impl MidiParams {
    /// The values as the project file writes them (none when all are at their defaults).
    pub fn to_doc(self) -> Option<prowave_project::RegionMidiDoc> {
        (self != Self::default()).then_some(prowave_project::RegionMidiDoc {
            q_swing: self.q_swing,
            q_strength: self.q_strength,
            q_range: self.q_range,
            q_flam: self.q_flam,
            dynamics: match self.dynamics {
                Dynamics::Percent(pct) => pct,
                Dynamics::Fixed => 0,
            },
            gate: match self.gate {
                Gate::Percent(pct) => pct,
                Gate::Fixed => 0,
                Gate::Legato => u16::MAX,
            },
            clip_length: self.clip_length,
            score: self.score,
            groove: self.groove,
            q_velocity: self.q_velocity,
            q_length: self.q_length,
        })
    }

    /// The values of a project file, put into range.
    pub fn from_doc(doc: Option<&prowave_project::RegionMidiDoc>) -> Self {
        let Some(d) = doc else {
            return Self::default();
        };
        let ticks = |v: i16| i32::from(v).clamp(TICK_RANGE.0, TICK_RANGE.1) as i16;
        Self {
            q_swing: i32::from(d.q_swing).clamp(SWING_RANGE.0, SWING_RANGE.1) as u8,
            q_strength: d.q_strength.min(100),
            q_range: ticks(d.q_range),
            q_flam: ticks(d.q_flam),
            dynamics: match d.dynamics {
                0 => Dynamics::Fixed,
                pct => Dynamics::Percent(pct.min(400)),
            },
            gate: match d.gate {
                0 => Gate::Fixed,
                u16::MAX => Gate::Legato,
                pct => Gate::Percent(pct.min(400)),
            },
            clip_length: d.clip_length,
            score: d.score,
            groove: d.groove,
            q_velocity: d.q_velocity.clamp(-100, 100),
            q_length: d.q_length.clamp(-100, 100),
        }
    }

    /// Where a note starting at `start` plays on a grid of `q` quarter notes.
    fn quantized(&self, start: f32, q: f32) -> f32 {
        let pair = 2.0 * q;
        let base = (start / pair).floor() * pair;
        let off = base + pair * f32::from(self.q_swing) / 100.0;
        let target = [base, off, base + pair]
            .into_iter()
            .min_by(|a, b| (a - start).abs().total_cmp(&(b - start).abs()))
            .unwrap_or(start);
        let away = (target - start).abs() * TICKS;
        if !in_range(f64::from(away), self.q_range) {
            return start;
        }
        start + (target - start) * f32::from(self.q_strength) / 100.0
    }

    fn velocity(&self, vel: u8) -> u8 {
        match self.dynamics {
            Dynamics::Percent(100) => vel,
            Dynamics::Percent(pct) => {
                let v = 64.0 + (f32::from(vel) - 64.0) * f32::from(pct) / 100.0;
                v.round().clamp(1.0, 127.0) as u8
            }
            Dynamics::Fixed => 64,
        }
    }

    /// `notes` as the region plays them: quantized to the region's groove or else to `grid`
    /// (none: off), then flam, Gate Time and Dynamics. Their order is kept.
    pub fn play(&self, notes: &[Note], grid: Option<f32>, grooves: &[Saved]) -> Vec<Note> {
        let mut out: Vec<Note> = notes.to_vec();
        let groove = self.groove.and_then(|i| grooves.get(usize::from(i)));
        if let Some(groove) = groove {
            let shape = Shape {
                strength: self.q_strength,
                range: self.q_range,
                velocity: self.q_velocity,
                length: self.q_length,
            };
            for n in &mut out {
                quantize(n, &groove.template, shape);
            }
        } else if let Some(q) = grid.filter(|q| *q > 0.0) {
            for n in &mut out {
                n.start = self.quantized(n.start, q);
            }
        }
        if self.q_flam != 0 {
            self.flam(&mut out);
        }
        match self.gate {
            Gate::Percent(100) => {}
            Gate::Percent(pct) => {
                for n in &mut out {
                    n.len = (n.len * f32::from(pct) / 100.0).max(1.0 / TICKS);
                }
            }
            Gate::Fixed => out.iter_mut().for_each(|n| n.len = FIXED_LEN),
            Gate::Legato => {
                let mut starts: Vec<f32> = out.iter().map(|n| n.start).collect();
                starts.sort_by(f32::total_cmp);
                for n in &mut out {
                    let next = starts.partition_point(|&s| s <= n.start + 1e-6);
                    if let Some(&s) = starts.get(next) {
                        n.len = s - n.start;
                    }
                }
            }
        }
        for n in &mut out {
            n.vel = self.velocity(n.vel);
        }
        out
    }

    fn flam(&self, notes: &mut [Note]) {
        let mut order: Vec<usize> = (0..notes.len()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (&notes[a], &notes[b]);
            let by_pitch = a.pitch.cmp(&b.pitch);
            a.start.total_cmp(&b.start).then(if self.q_flam < 0 {
                by_pitch.reverse()
            } else {
                by_pitch
            })
        });
        let step = f32::from(self.q_flam.unsigned_abs()) / TICKS;
        let (mut chord, mut place) = (f32::NEG_INFINITY, 0.0);
        for i in order {
            if (notes[i].start - chord).abs() < 1e-5 {
                place += 1.0;
            } else {
                (chord, place) = (notes[i].start, 0.0);
            }
            notes[i].start = chord + place * step;
        }
    }
}

fn dynamics_text(d: Dynamics) -> String {
    match d {
        Dynamics::Percent(pct) => format!("{pct}%"),
        Dynamics::Fixed => tr("Fixed").into(),
    }
}

fn gate_text(g: Gate) -> String {
    match g {
        Gate::Percent(pct) => format!("{pct}%"),
        Gate::Legato => tr("Legato").into(),
        Gate::Fixed => tr("Fixed").into(),
    }
}

/// Where the Region Inspector's rows go: the panel's left edge, the value column and its width.
pub(crate) struct Columns {
    pub left: f32,
    pub vx: f32,
    pub vw: f32,
}

impl Columns {
    fn field(&self, y: f32) -> Rect {
        Rect::from_min_size(pos2(self.vx, y + 2.0), vec2(self.vw, ROW_H - 4.0))
    }
}

/// A number row: a label and a field dragged up and down.
#[allow(clippy::too_many_arguments)]
fn number(
    ui: &Ui,
    g: &Painter,
    c: &Columns,
    y: &mut f32,
    (name, key): (&str, &str),
    value: i32,
    range: (i32, i32),
    default: i32,
    text: String,
    enabled: bool,
) -> i32 {
    label(g, c.left, *y, name, enabled);
    let new = drag_value(
        ui,
        g,
        c.field(*y),
        key,
        value,
        range,
        default,
        text,
        enabled,
    );
    *y += ROW_H;
    new.unwrap_or(value)
}

/// The Q-Swing row, under Quantize.
pub(crate) fn swing_row(
    ui: &Ui,
    g: &Painter,
    c: &Columns,
    y: &mut f32,
    m: &mut MidiParams,
    enabled: bool,
) {
    let text = format!("{}%", m.q_swing);
    let value = i32::from(m.q_swing);
    let row = (tr("Q-Swing:"), "region_q_swing");
    m.q_swing = number(ui, g, c, y, row, value, SWING_RANGE, 50, text, enabled) as u8;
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
            for &item in all {
                if ui.selectable_label(*value == item, text(item)).clicked() {
                    *value = item;
                    ui.close();
                }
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
    m: &mut MidiParams,
    enabled: bool,
) {
    let row = (tr("Dynamics:"), "region_dynamics");
    choice(
        ui,
        g,
        c,
        y,
        row,
        &mut m.dynamics,
        &DYNAMICS,
        dynamics_text,
        enabled,
    );
    let row = (tr("Gate Time:"), "region_gate");
    choice(ui, g, c, y, row, &mut m.gate, &GATES, gate_text, enabled);
    for (name, key, value) in [
        (tr("Clip Length:"), "region_clip_length", &mut m.clip_length),
        (tr("Score:"), "region_score", &mut m.score),
    ] {
        label(g, c.left, *y, name, enabled);
        if checkbox(ui, g, pos2(c.vx, *y), key, *value, enabled) {
            *value = !*value;
        }
        *y += ROW_H;
    }
    let grooved = enabled && m.groove.is_some();
    for (row, value) in [
        ((tr("Q-Velocity:"), "region_q_velocity"), &mut m.q_velocity),
        ((tr("Q-Length:"), "region_q_length"), &mut m.q_length),
    ] {
        let text = format!("{value}%");
        let now = i32::from(*value);
        *value = number(ui, g, c, y, row, now, (-100, 100), 0, text, grooved) as i8;
    }
    let ticks = |v: i16| {
        if v > 0 {
            format!("+{v}")
        } else {
            v.to_string()
        }
    };
    let text = ticks(m.q_flam);
    let row = (tr("Q-Flam:"), "region_q_flam");
    let value = i32::from(m.q_flam);
    m.q_flam = number(ui, g, c, y, row, value, TICK_RANGE, 0, text, enabled) as i16;
    let text = ticks(m.q_range);
    let row = (tr("Q-Range:"), "region_q_range");
    let value = i32::from(m.q_range);
    m.q_range = number(ui, g, c, y, row, value, TICK_RANGE, 0, text, enabled) as i16;
    let text = format!("{}%", m.q_strength);
    let row = (tr("Q-Strength:"), "region_q_strength");
    let value = i32::from(m.q_strength);
    m.q_strength = number(ui, g, c, y, row, value, (0, 100), 100, text, enabled) as u8;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn note(start: f32, len: f32, pitch: u8, vel: u8) -> Note {
        Note {
            start,
            len,
            pitch,
            vel,
            art: 0,
            chan: 0,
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
