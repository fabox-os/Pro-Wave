//! Track automation: what can be automated, where a control stands, and what moving one writes
//! in the automation mode of the track.
mod targets;

use crate::model::{AutoMode, AutoTarget, Project, Track};
use targets::set_control;
pub use targets::{current, frac_of, lane_label, natural, of_the_strip, value_of, value_text};

/// Once a frame, after the playhead was read from the engine: writes what the strips that
/// record (Write, and Touch or Latch with a control held) have now.
pub fn tick(p: &mut Project) {
    let (beat, playing) = (p.position_beats, p.playing);
    for t in p.tracks.iter_mut() {
        if !playing {
            // Latch stops writing when playback stops; the next pass starts afresh.
            if t.auto.mode == AutoMode::Latch {
                t.auto.held = None;
            }
            t.auto.end_pass();
            continue;
        }
        let target = match t.auto.mode {
            AutoMode::Write => Some(t.auto.shown),
            AutoMode::Touch | AutoMode::Latch => t.auto.held,
            AutoMode::Off | AutoMode::Read => None,
        };
        if let Some(target) = target {
            if matches!(target, AutoTarget::Position { .. }) {
                crate::atmos::write_position(t, beat, false);
                continue;
            }
            if trims(t, target) {
                crate::trim::write(t, target, beat);
                continue;
            }
            let value = current(t, target);
            t.auto.write(target, beat, value, false);
        }
    }
}

/// Whether holding `target`'s control trims its lane rather than replacing it.
pub fn trims(t: &Track, target: AutoTarget) -> bool {
    t.auto.trim
        && matches!(t.auto.mode, AutoMode::Touch | AutoMode::Latch)
        && !t.auto.lane(target).is_empty()
}

/// Whether the user can move the control: not while the strip plays its lane in Read mode.
pub fn editable(t: &Track, target: AutoTarget) -> bool {
    !(t.auto.mode == AutoMode::Read && !t.auto.lane(target).is_empty())
}

/// The value the control shows, in its lane's units: the lane's at `beat` when the strip
/// plays it, else its own.
pub fn shown_value(t: &Track, target: AutoTarget, beat: f64) -> f32 {
    t.auto
        .played(target, beat)
        .unwrap_or_else(|| current(t, target))
}

/// The user moved a control of the strip to `value`: dB for the fader, -1..1 for the pan,
/// the parameter's own value for an effect. In Touch and Latch the control is now held: the
/// strip stops playing its lane and writes.
pub fn moved(t: &mut Track, target: AutoTarget, value: f32) {
    if matches!(t.auto.mode, AutoMode::Touch | AutoMode::Latch) && t.auto.held != Some(target) {
        t.auto.held = Some(target);
    }
    set_control(t, target, value);
}

/// The user let go of a control. Touch returns to the lane (after writing the last value);
/// Latch keeps writing until playback stops.
pub fn released(t: &mut Track, target: AutoTarget, beat: f64, playing: bool) {
    if t.auto.mode == AutoMode::Touch && t.auto.held == Some(target) {
        if playing && matches!(target, AutoTarget::Position { .. }) {
            crate::atmos::write_position(t, beat, true);
        } else if playing && trims(t, target) {
            crate::trim::write(t, target, beat);
        } else if playing {
            let value = current(t, target);
            t.auto.write(target, beat, value, true);
        }
        t.auto.end_pass();
        t.auto.held = None;
    }
}

/// Changes the strip's automation mode. Leaving a mode that plays the lanes, the controls
/// keep the value the lanes had at `beat`, as in Logic.
pub fn set_mode(t: &mut Track, mode: AutoMode, beat: f64) {
    if t.auto.mode == mode {
        return;
    }
    let targets: Vec<AutoTarget> = t.auto.lanes().map(|(target, _)| target).collect();
    for target in targets {
        if let Some(v) = t.auto.played(target, beat) {
            let own = natural(t, target, v);
            set_control(t, target, own);
        }
    }
    t.auto.mode = mode;
    t.auto.held = None;
    t.auto.end_pass();
}
