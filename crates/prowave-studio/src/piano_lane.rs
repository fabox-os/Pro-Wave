//! The lane under the Piano Roll's notes: note velocities, or one controller drawn over the
//! region (Logic Pro: MIDI Draw).
use crate::i18n::{tr, trf};
use crate::model::{Control, Note, CHANNEL_PRESSURE, PITCH_BEND};
use crate::piano_ops;
use crate::piano_roll::Area;

/// The controllers offered by name; any other is under "All Controllers".
pub const NAMED: [u8; 10] = [1, 2, 7, 10, 11, 64, 71, 74, PITCH_BEND, CHANNEL_PRESSURE];
/// How many controller numbers "All Controllers" lists.
pub const CONTROLLERS: u8 = 120;
/// How near a note's start a press takes its velocity, in points.
const VEL_REACH: f32 = 7.0;
/// How far either side of the pointer the right button rubs events out, in points.
const ERASE_REACH: f32 = 4.0;

/// What the lane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LaneParam {
    #[default]
    Velocity,
    /// Events of this `Control::num`.
    Control(u8),
}

#[derive(Default)]
pub struct LaneState {
    pub param: LaneParam,
    /// Note whose velocity stem is being dragged.
    pub vel_drag: Option<usize>,
    /// The last point of a MIDI Draw stroke.
    pub drawing: Option<(f32, u16)>,
}

pub fn name(param: LaneParam) -> String {
    let LaneParam::Control(num) = param else {
        return tr("Note Velocity").to_string();
    };
    match controller_name(num) {
        Some(named) => tr(named).to_string(),
        None => trf("Controller {}", &[&num.to_string()]),
    }
}

/// The English name of a named controller.
pub fn controller_name(num: u8) -> Option<&'static str> {
    Some(match num {
        1 => "Modulation",
        2 => "Breath",
        7 => "Volume",
        10 => "Pan",
        11 => "Expression",
        64 => "Sustain Pedal",
        71 => "Resonance",
        74 => "Cutoff",
        PITCH_BEND => "Pitch Bend",
        CHANNEL_PRESSURE => "Channel Pressure",
        _ => return None,
    })
}

/// Which kinds of event there are among `controls`, by `Control::num`.
pub fn used(controls: &[Control]) -> [bool; 256] {
    let mut used = [false; 256];
    for c in controls {
        used[usize::from(c.num)] = true;
    }
    used
}

/// How beats are laid out in the lane, the same as in the grid above it.
#[derive(Clone, Copy)]
pub struct Axis {
    pub left: f32,
    pub beat_px: f32,
    pub scroll_x: f32,
}

impl Axis {
    pub fn x(&self, beat: f32) -> f32 {
        self.left + beat * self.beat_px - self.scroll_x
    }

    pub fn beat(&self, x: f32) -> f32 {
        (x - self.left + self.scroll_x) / self.beat_px
    }
}

/// The value at height `y` of the lane, 0 at its foot and `most` near its top.
pub fn value_at(lane: Area, y: f32, most: u16) -> u16 {
    let t = ((lane.bottom() - y) / (lane.h - 6.0).max(1.0)).clamp(0.0, 1.0);
    (t * f32::from(most)).round() as u16
}

/// The height of `value` in the lane.
pub fn y_of(lane: Area, value: u16, most: u16) -> f32 {
    lane.bottom() - f32::from(value.min(most)) / f32::from(most) * (lane.h - 6.0)
}

/// Raises or lowers the velocity of the notes `targets`. Returns true if any changed.
pub fn add_velocity(notes: &mut [Note], targets: &[usize], delta: i32) -> bool {
    let mut changed = false;
    for &k in targets {
        if let Some(n) = notes.get_mut(k) {
            let vel = (i32::from(n.vel) + delta).clamp(1, 127) as u8;
            changed |= vel != n.vel;
            n.vel = vel;
        }
    }
    changed
}

/// A press on the velocity lane at `x`: it takes the note starting nearest, within reach, and
/// selects it when it was not.
pub fn velocity_press(
    state: &mut LaneState,
    notes: &[Note],
    selected: &mut Vec<usize>,
    axis: Axis,
    x: f32,
) {
    let near = |n: &Note| (axis.x(n.start) - x).abs();
    state.vel_drag = notes
        .iter()
        .enumerate()
        .filter(|(_, n)| near(n) <= VEL_REACH)
        .min_by(|a, b| near(a.1).total_cmp(&near(b.1)))
        .map(|(i, _)| i);
    if let Some(i) = state.vel_drag {
        if !selected.contains(&i) {
            *selected = vec![i];
        }
    }
}

/// The pointer holding a velocity stem is at height `y`: the note taken, and the rest of the
/// selection with it, move by the same amount. Returns whether any changed.
pub fn velocity_to(
    state: &LaneState,
    notes: &mut [Note],
    selected: &[usize],
    lane: Area,
    y: f32,
) -> bool {
    let Some(i) = state.vel_drag else {
        return false;
    };
    let new = i32::from(value_at(lane, y, 127).max(1));
    let Some(old) = notes.get(i).map(|n| i32::from(n.vel)) else {
        return false;
    };
    if selected.contains(&i) {
        add_velocity(notes, selected, new - old)
    } else {
        add_velocity(notes, &[i], new - old)
    }
}

/// The beat and value a point of a controller lane stands for, in a region `len` beats long.
pub fn control_point(num: u8, axis: Axis, lane: Area, len: f32, (x, y): (f32, f32)) -> (f32, u16) {
    (
        axis.beat(x).clamp(0.0, (len - 1e-3).max(0.0)),
        value_at(lane, y, piano_ops::most(num)),
    )
}

/// The right button at `x` of a controller lane rubs the events there out.
pub fn erase_at(controls: &mut Vec<Control>, num: u8, axis: Axis, x: f32) -> bool {
    let beat = axis.beat(x);
    let reach = ERASE_REACH / axis.beat_px;
    piano_ops::erase_controls(controls, num, beat - reach, beat + reach)
}

/// MIDI Draw: a stroke goes on to `to`, one event every `step` beats.
pub fn draw_to(
    state: &mut LaneState,
    controls: &mut Vec<Control>,
    num: u8,
    to: (f32, u16),
    step: f32,
) -> bool {
    let Some(from) = state.drawing else {
        return false;
    };
    piano_ops::draw_controls(controls, num, from, to, step);
    state.drawing = Some(to);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANE: Area = Area {
        x: 0.0,
        y: 100.0,
        w: 400.0,
        h: 70.0,
    };
    const AXIS: Axis = Axis {
        left: 0.0,
        beat_px: 40.0,
        scroll_x: 0.0,
    };

    #[test]
    fn a_height_reads_back_as_its_value() {
        assert_eq!(value_at(LANE, 170.0, 127), 0);
        assert_eq!(value_at(LANE, 90.0, 127), 127);
        let y = y_of(LANE, 64, 127);
        assert_eq!(value_at(LANE, y, 127), 64);
    }

    #[test]
    fn a_stem_moves_its_note_and_the_selection() {
        let note = |start, vel| Note {
            start,
            vel,
            ..Note::default()
        };
        let mut notes = [note(0.0, 50), note(1.0, 60), note(2.0, 70)];
        let mut state = LaneState::default();
        let mut selected = vec![1, 2];
        velocity_press(&mut state, &notes, &mut selected, AXIS, 41.0);
        assert_eq!(
            (state.vel_drag, selected.as_slice()),
            (Some(1), &[1, 2][..])
        );
        assert!(velocity_to(
            &state,
            &mut notes,
            &selected,
            LANE,
            y_of(LANE, 80, 127)
        ));
        assert_eq!(notes.map(|n| n.vel), [50, 80, 90]);
        velocity_press(&mut state, &notes, &mut selected, AXIS, 0.0);
        assert_eq!(selected, [0]);
        velocity_press(&mut state, &notes, &mut selected, AXIS, 20.0);
        assert_eq!(state.vel_drag, None);
    }
}
