//! The nudge value and the commands that move things by it: positions, lengths, and what is
//! inside a region (slip and rotate).
use super::common::each_region;
use super::common::selection;
use super::common::set_span;
use super::common::span;
use super::memory::Nudge;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::ViewState;

const GROUP: &str = "Nudge";
const ALT: Modifiers = Modifiers::ALT;
const CMD: Modifiers = Modifiers::COMMAND;
const ALT_SHIFT: Modifiers = Modifiers { shift: true, ..ALT };
const CTRL_ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::CTRL
};
const CTRL_ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ctrl: true,
    ..CMD
};

/// A nudge value's command: its id, name, key and what it does.
type Value = (
    &'static str,
    &'static str,
    Key,
    fn(&mut Project, &mut ViewState),
);

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    let values: [Value; 9] = [
        (
            "nudge.value_bar",
            "Set Nudge Value to Bar",
            Key::M,
            |_, s| set_value(s, Nudge::Bar),
        ),
        (
            "nudge.value_beat",
            "Set Nudge Value to Beat",
            Key::B,
            |_, s| set_value(s, Nudge::Beat),
        ),
        (
            "nudge.value_division",
            "Set Nudge Value to Division",
            Key::D,
            |_, s| set_value(s, Nudge::Division),
        ),
        (
            "nudge.value_tick",
            "Set Nudge Value to Tick",
            Key::T,
            |_, s| set_value(s, Nudge::Tick),
        ),
        (
            "nudge.value_frame",
            "Set Nudge Value to SMPTE Frame",
            Key::F,
            |_, s| set_value(s, Nudge::Frame),
        ),
        (
            "nudge.value_half_frame",
            "Set Nudge Value to 0.5 SMPTE Frame",
            Key::H,
            |_, s| set_value(s, Nudge::HalfFrame),
        ),
        (
            "nudge.value_sample",
            "Set Nudge Value to Sample",
            Key::S,
            |_, s| set_value(s, Nudge::Sample),
        ),
        (
            "nudge.value_1ms",
            "Set Nudge Value to 1 ms",
            Key::Num1,
            |_, s| set_value(s, Nudge::Ms1),
        ),
        (
            "nudge.value_10ms",
            "Set Nudge Value to 10 ms",
            Key::Num0,
            |_, s| set_value(s, Nudge::Ms10),
        ),
    ];
    for (id, title, key, run) in values {
        reg.cmd(id, title, run).mac_key(CTRL_ALT, key);
    }

    let mut reg = Reg::new(out, "Regions", Scope::Tracks);
    reg.cmd(
        "nudge.length_left",
        "Nudge Region Length Left by Nudge Value",
        |p, s| length(p, s, -1.0),
    )
    .key(ALT_SHIFT, Key::ArrowLeft)
    .repeats();
    reg.cmd(
        "nudge.length_right",
        "Nudge Region Length Right by Nudge Value",
        |p, s| length(p, s, 1.0),
    )
    .key(ALT_SHIFT, Key::ArrowRight)
    .repeats();
    reg.cmd(
        "nudge.start_left",
        "Nudge Region Start Left by Nudge Value",
        |p, s| start(p, s, -1.0),
    )
    .repeats();
    reg.cmd(
        "nudge.start_right",
        "Nudge Region Start Right by Nudge Value",
        |p, s| start(p, s, 1.0),
    )
    .repeats();
    reg.cmd("nudge.slip_left", "Slip Left by Nudge Value", |p, s| {
        content(p, s, -1.0, false);
    })
    .mac_key(CTRL_ALT, Key::ArrowLeft)
    .repeats();
    reg.cmd("nudge.slip_right", "Slip Right by Nudge Value", |p, s| {
        content(p, s, 1.0, false);
    })
    .mac_key(CTRL_ALT, Key::ArrowRight)
    .repeats();
    reg.cmd("nudge.rotate_left", "Rotate Left by Nudge Value", |p, s| {
        content(p, s, -1.0, true);
    })
    .mac_key(CTRL_ALT_CMD, Key::ArrowLeft)
    .repeats();
    reg.cmd(
        "nudge.rotate_right",
        "Rotate Right by Nudge Value",
        |p, s| {
            content(p, s, 1.0, true);
        },
    )
    .mac_key(CTRL_ALT_CMD, Key::ArrowRight)
    .repeats();
    reg.cmd(
        "nudge.start_to_playhead",
        "Set Region Start to Playhead Position",
        start_to_playhead,
    )
    .key(CMD, Key::OpenBracket);
    reg.cmd(
        "nudge.end_to_playhead",
        "Set Region End to Playhead Position",
        end_to_playhead,
    )
    .key(CMD, Key::CloseBracket);
    reg.cmd(
        "nudge.pickup",
        "Move Region to Playhead Position (Pickup Clock)",
        |p, s| crate::region_edit::move_to_playhead(p, &s.tracks),
    )
    .key(Modifiers::NONE, Key::Semicolon);
    reg.cmd(
        "nudge.pickup_next",
        "Move Region to Playhead Position and Select Next Region",
        |p, s| {
            crate::region_edit::move_to_playhead(p, &s.tracks);
            crate::keys::actions::next_region(p, s);
        },
    )
    .key(Modifiers::SHIFT, Key::Semicolon);
}

pub fn set_value(s: &mut ViewState, value: Nudge) {
    s.key_commands.memory.nudge = value;
}

/// The nudge value at `at`, in quarter notes.
pub fn beats(p: &Project, s: &ViewState, at: f64) -> f64 {
    let seconds = |secs: f64| secs * f64::from(p.tempo_at(at)) / 60.0;
    let frame = 1.0 / p.smpte_rate.frames_per_second().max(1.0);
    match s.key_commands.memory.nudge {
        Nudge::Bar => p.bar_len_at(at),
        Nudge::Beat => p.beat_unit_at(at),
        Nudge::Division => 4.0 / f64::from(s.tracks.mooring.division.max(1)),
        // Logic counts 240 ticks in a sixteenth note.
        Nudge::Tick => 0.25 / 240.0,
        Nudge::Frame => seconds(frame),
        Nudge::HalfFrame => seconds(frame / 2.0),
        Nudge::Sample => {
            let rate = s.audio_info.as_ref().map_or(48_000, |a| a.sample_rate);
            seconds(1.0 / f64::from(rate.max(1)))
        }
        Nudge::Ms1 => seconds(0.001),
        Nudge::Ms10 => seconds(0.01),
    }
}

/// Moves the selected regions by the nudge value.
pub fn position(p: &mut Project, s: &mut ViewState, direction: f64) {
    let mut changed = false;
    for (t, r) in selection(p, s) {
        let (from, _) = span(p, (t, r));
        let to = (from + direction * beats(p, s, from)).max(0.0);
        p.tracks[t].regions[r].start_bar = p.beats_to_bar(to) as f32 + 1.0;
        changed |= to != from;
    }
    if changed {
        p.song_rev += 1;
    }
}

fn length(p: &mut Project, s: &mut ViewState, direction: f64) {
    for at in selection(p, s) {
        let (start, end) = span(p, at);
        set_span(p, at, start, end + direction * beats(p, s, end));
    }
}

pub fn start(p: &mut Project, s: &mut ViewState, direction: f64) {
    for at in selection(p, s) {
        let (start, end) = span(p, at);
        set_span(p, at, start + direction * beats(p, s, start), end);
    }
}

fn start_to_playhead(p: &mut Project, s: &mut ViewState) {
    for at in selection(p, s) {
        let (_, end) = span(p, at);
        set_span(p, at, p.position_beats, end);
    }
}

fn end_to_playhead(p: &mut Project, s: &mut ViewState) {
    for at in selection(p, s) {
        let (start, _) = span(p, at);
        set_span(p, at, start, p.position_beats);
    }
}

/// Slip (or, with `rotate`, turn round) what is in the selected regions.
fn content(p: &mut Project, s: &mut ViewState, direction: f64, rotate: bool) {
    let mut refused = None;
    for at in selection(p, s) {
        let (from, _) = span(p, at);
        let by = direction * beats(p, s, from);
        if let Err(why) = crate::tracks_content::shift(p, at, by, rotate) {
            refused = Some(why);
        }
    }
    if refused.is_some() {
        s.status = refused;
    }
    each_region(p, s, |_| true);
}
