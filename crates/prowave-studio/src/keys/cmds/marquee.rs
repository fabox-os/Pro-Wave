//! The Marquee tool's commands: make, move and resize the marquee, and work on what it holds.
use super::common::recording_transients;
use super::common::set_span;
use super::common::span;
use super::marquee_ops as ops;
use super::nudge::beats;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
pub use crate::model::Project;
use crate::ViewState;

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "Marquee", Scope::Tracks);
    reg.cmd(
        "marquee.start_to_playhead",
        "Set Marquee Start to Playhead",
        |p, s| ops::start_to(p, &mut s.tracks, p.position_beats),
    );
    reg.cmd(
        "marquee.end_to_playhead",
        "Set Marquee End to Playhead",
        |p, s| ops::end_to(p, &mut s.tracks, p.position_beats),
    );
    reg.cmd("marquee.clear", "Clear Marquee", |_, s| {
        s.tracks.marquee.range = None;
    });
    reg.cmd(
        "marquee.from_regions",
        "Set Marquee to Selected Regions",
        |p, s| ops::around_regions(p, &mut s.tracks),
    );
    reg.cmd(
        "marquee.from_locators",
        "Set Marquee to Cycle Locators",
        |p, s| ops::from_locators(p, &mut s.tracks),
    );
    reg.cmd(
        "marquee.to_locators",
        "Set Cycle Locators by Marquee",
        |p, s| ops::to_locators(p, &s.tracks),
    );
    reg.cmd(
        "marquee.select_regions",
        "Select Regions in Marquee",
        |p, s| ops::select_regions(p, &mut s.tracks),
    );
    tracks(&mut reg);
    lengths(&mut reg);
    contents(&mut reg);
}

fn tracks(reg: &mut Reg) {
    reg.cmd("marquee.up", "Move Marquee Up", |p, s| {
        ops::move_tracks(p, &mut s.tracks, -1);
    })
    .repeats();
    reg.cmd("marquee.down", "Move Marquee Down", |p, s| {
        ops::move_tracks(p, &mut s.tracks, 1);
    })
    .repeats();
    reg.cmd("marquee.extend_up", "Extend Marquee Up", |p, s| {
        ops::extend_tracks(p, &mut s.tracks, -1);
    })
    .repeats();
    reg.cmd("marquee.extend_down", "Extend Marquee Down", |p, s| {
        ops::extend_tracks(p, &mut s.tracks, 1);
    })
    .repeats();
    reg.cmd(
        "marquee.all_tracks",
        "Extend Marquee to All Tracks",
        |p, s| ops::all_tracks(p, &mut s.tracks),
    );
}

fn lengths(reg: &mut Reg) {
    reg.cmd(
        "marquee.left",
        "Move Marquee Left by Nudge Value",
        |p, s| nudge(p, s, -1.0, -1.0),
    )
    .repeats();
    reg.cmd(
        "marquee.right",
        "Move Marquee Right by Nudge Value",
        |p, s| nudge(p, s, 1.0, 1.0),
    )
    .repeats();
    reg.cmd("marquee.start_left", "Nudge Marquee Start Left", |p, s| {
        nudge(p, s, -1.0, 0.0);
    })
    .repeats();
    reg.cmd(
        "marquee.start_right",
        "Nudge Marquee Start Right",
        |p, s| {
            nudge(p, s, 1.0, 0.0);
        },
    )
    .repeats();
    reg.cmd("marquee.end_left", "Nudge Marquee End Left", |p, s| {
        nudge(p, s, 0.0, -1.0);
    })
    .repeats();
    reg.cmd("marquee.end_right", "Nudge Marquee End Right", |p, s| {
        nudge(p, s, 0.0, 1.0);
    })
    .repeats();
    reg.cmd(
        "marquee.start_previous_transient",
        "Move Marquee Start to Previous Transient",
        |p, s| transient(p, s, false, false),
    )
    .repeats();
    reg.cmd(
        "marquee.start_next_transient",
        "Move Marquee Start to Next Transient",
        |p, s| transient(p, s, false, true),
    )
    .repeats();
    reg.cmd(
        "marquee.end_previous_transient",
        "Move Marquee End to Previous Transient",
        |p, s| transient(p, s, true, false),
    )
    .repeats();
    reg.cmd(
        "marquee.end_next_transient",
        "Move Marquee End to Next Transient",
        |p, s| transient(p, s, true, true),
    )
    .repeats();
    reg.cmd("marquee.back", "Move Marquee Back by Its Length", |p, s| {
        by_length(p, s, -1.0)
    })
    .repeats();
    reg.cmd(
        "marquee.forward",
        "Move Marquee Forward by Its Length",
        |p, s| by_length(p, s, 1.0),
    )
    .repeats();
    reg.cmd("marquee.double", "Double Marquee Length", |p, s| {
        ops::scale(p, &mut s.tracks, 2.0);
    });
    reg.cmd("marquee.halve", "Halve Marquee Length", |p, s| {
        ops::scale(p, &mut s.tracks, 0.5);
    });
    reg.cmd(
        "marquee.to_start",
        "Extend Marquee to Project Start",
        |p, s| ops::extend_to_start(p, &mut s.tracks),
    );
    reg.cmd("marquee.to_end", "Extend Marquee to Project End", |p, s| {
        ops::extend_to_end(p, &mut s.tracks);
    });
}

fn contents(reg: &mut Reg) {
    reg.cmd("marquee.crop", "Crop Regions to Marquee", crop);
    reg.cmd("marquee.repeat", "Repeat Marquee Contents", |p, s| {
        ops::repeat_contents(p, &mut s.tracks);
    });
    reg.cmd(
        "marquee.automation",
        "Create Automation Points at Marquee Borders",
        automation,
    );
}

/// Moves the start and end by `start` and `end` nudge values.
fn nudge(p: &mut Project, s: &mut ViewState, start: f64, end: f64) {
    let Some(r) = s.tracks.marquee.active() else {
        return;
    };
    let (a, b) = (beats(p, s, r.start), beats(p, s, r.end));
    if start == end {
        ops::shift(p, &mut s.tracks, start * a);
    } else {
        ops::resize(p, &mut s.tracks, start * a, end * b);
    }
}

fn by_length(p: &mut Project, s: &mut ViewState, direction: f64) {
    if let Some(r) = s.tracks.marquee.active() {
        ops::shift(p, &mut s.tracks, direction * (r.end - r.start));
    }
}

/// The audio regions on the marquee's tracks.
fn audio_regions(p: &Project, s: &ViewState) -> Vec<(usize, usize)> {
    let Some(r) = s.tracks.marquee.active() else {
        return Vec::new();
    };
    p.tracks
        .iter()
        .enumerate()
        .filter(|(t, _)| (r.first..=r.last).contains(t))
        .flat_map(|(t, track)| {
            (0..track.regions.len())
                .filter(|&i| track.regions[i].audio.is_some())
                .map(move |i| (t, i))
        })
        .collect()
}

/// Moves one end to the transient before or after it, of the audio on its tracks.
fn transient(p: &mut Project, s: &mut ViewState, end: bool, forward: bool) {
    let mut marks = Vec::new();
    for at in audio_regions(p, s) {
        marks.extend(recording_transients(p, s, at));
    }
    ops::edge_to_mark(p, &mut s.tracks, &marks, end, forward);
}

/// Cuts the regions crossing the marquee down to what lies inside it.
fn crop(p: &mut Project, s: &mut ViewState) {
    let Some(r) = s.tracks.marquee.active() else {
        return;
    };
    for t in r.first..=r.last.min(p.tracks.len().saturating_sub(1)) {
        for i in 0..p.tracks[t].regions.len() {
            let (start, end) = span(p, (t, i));
            if start < r.end && end > r.start {
                set_span(p, (t, i), start.max(r.start), end.min(r.end));
            }
        }
    }
    s.tracks.clear_selection();
}

fn automation(p: &mut Project, s: &mut ViewState) {
    let Some(r) = s.tracks.marquee.active() else {
        return;
    };
    for t in r.first..=r.last.min(p.tracks.len().saturating_sub(1)) {
        crate::automation_menu::points_at_borders(p, t, (r.start, r.end), false);
    }
    s.auto_lanes.shown = Some(crate::automation_lanes::LaneKind::Track);
}
