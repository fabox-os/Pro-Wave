//! Piano Roll commands: selecting notes, moving and trimming them, quantize and velocity.
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::model::Note;
pub use crate::model::Project;
use crate::note_select;
use crate::note_select::NoteCommand;
use crate::ViewState;

const GROUP: &str = "Piano Roll";
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const PLAIN: Modifiers = Modifiers::NONE;
const CMD: Modifiers = Modifiers::COMMAND;
const ALT_SHIFT: Modifiers = Modifiers { shift: true, ..ALT };
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::CTRL
};
/// The space Logic's trims leave between two notes: 8 of its ticks (240 to a sixteenth).
const GAP: f32 = 8.0 * 0.25 / 240.0;

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::PianoRoll);
    selecting(&mut reg);
    editing(&mut reg);
    zoom(&mut reg);
}

fn selecting(reg: &mut Reg) {
    reg.cmd("piano.select_following", "Select All Following", |p, s| {
        select(p, s, NoteCommand::Following);
    })
    .key(SHIFT, Key::F);
    reg.cmd(
        "piano.select_following_pitch",
        "Select All Following of Same Pitch",
        |p, s| select(p, s, NoteCommand::FollowingSamePitch),
    )
    .mac_key(CTRL_SHIFT, Key::F);
    reg.cmd("piano.select_equal", "Select Equal Notes", |p, s| {
        select(p, s, NoteCommand::EqualPitches);
    })
    .key(SHIFT, Key::E);
    reg.cmd(
        "piano.select_positions",
        "Select Equal Positions",
        |p, s| {
            select(p, s, NoteCommand::EqualPositions);
        },
    );
    reg.cmd(
        "piano.select_subpositions",
        "Select Same Subpositions",
        |p, s| select(p, s, NoteCommand::EqualSubpositions),
    )
    .key(SHIFT, Key::P);
    reg.cmd(
        "piano.select_colored",
        "Select Same-Colored Notes",
        |p, s| {
            select(p, s, NoteCommand::EqualColors);
        },
    )
    .key(SHIFT, Key::C);
    reg.cmd("piano.select_channels", "Select Same Channels", |p, s| {
        select(p, s, NoteCommand::EqualChannels);
    })
    .key(SHIFT, Key::H);
    reg.cmd(
        "piano.select_articulation",
        "Select Same Articulation",
        |p, s| pick_like(p, s, |a, b| a.art == b.art),
    )
    .key(SHIFT, Key::A);
    reg.cmd("piano.select_highest", "Select Highest Notes", |p, s| {
        select(p, s, NoteCommand::Highest);
    })
    .key(SHIFT, Key::ArrowUp);
    reg.cmd("piano.select_lowest", "Select Lowest Notes", |p, s| {
        select(p, s, NoteCommand::Lowest);
    })
    .key(SHIFT, Key::ArrowDown);
    reg.cmd("piano.invert", "Invert Selection", |p, s| {
        select(p, s, NoteCommand::Invert);
    });
    reg.cmd("piano.deselect", "Deselect All Notes", |p, s| {
        select(p, s, NoteCommand::DeselectAll);
    })
    .key(SHIFT, Key::D);
    reg.cmd("piano.previous", "Select Previous Note", |p, s| {
        step(p, s, false, false);
    })
    .repeats();
    reg.cmd("piano.next", "Select Next Note", |p, s| {
        step(p, s, true, false);
    })
    .repeats();
    reg.cmd("piano.add_previous", "Toggle Previous Note", |p, s| {
        step(p, s, false, true);
    })
    .key(SHIFT, Key::ArrowLeft)
    .repeats();
    reg.cmd("piano.add_next", "Toggle Next Note", |p, s| {
        step(p, s, true, true);
    })
    .key(SHIFT, Key::ArrowRight)
    .repeats();
    reg.cmd("piano.first", "Select First Note", |p, s| end(p, s, false))
        .key(SHIFT, Key::Home);
    reg.cmd("piano.last", "Select Last Note", |p, s| end(p, s, true))
        .key(SHIFT, Key::End);
}

fn editing(reg: &mut Reg) {
    reg.cmd(
        "piano.trim_overlaps",
        "Trim Note End to Remove Overlaps to Following Notes",
        |p, s| trim(p, s, false),
    )
    .key(PLAIN, Key::Backslash);
    reg.cmd(
        "piano.trim_following",
        "Trim Note End to Following Notes",
        |p, s| trim(p, s, true),
    )
    .key(SHIFT, Key::Backslash);
    reg.cmd("piano.force_legato", "Force Legato", |p, s| {
        trim_to(p, s, |_, next| Some(next));
    });
    reg.cmd("piano.repeat", "Repeat Notes", repeat_notes)
        .key(CMD, Key::R);
    reg.cmd(
        "piano.delete_duplicates",
        "Delete Duplicated Notes",
        |p, s| {
            delete_duplicates(p, s);
        },
    )
    .key(ALT, Key::D);
    reg.cmd(
        "piano.nudge_left",
        "Nudge Note Position Left by Nudge Value",
        |p, s| position(p, s, -1.0),
    )
    .key(ALT, Key::ArrowLeft)
    .repeats();
    reg.cmd(
        "piano.nudge_right",
        "Nudge Note Position Right by Nudge Value",
        |p, s| position(p, s, 1.0),
    )
    .key(ALT, Key::ArrowRight)
    .repeats();
    reg.cmd(
        "piano.shorter",
        "Nudge Note Length Left by Nudge Value",
        |p, s| length(p, s, -1.0),
    )
    .key(ALT_SHIFT, Key::ArrowLeft)
    .repeats();
    reg.cmd(
        "piano.longer",
        "Nudge Note Length Right by Nudge Value",
        |p, s| length(p, s, 1.0),
    )
    .key(ALT_SHIFT, Key::ArrowRight)
    .repeats();
    reg.cmd(
        "piano.start_to_playhead",
        "Set Note Start to Playhead Position",
        |p, s| to_playhead(p, s, Edge::Start),
    )
    .key(CMD, Key::OpenBracket);
    reg.cmd(
        "piano.end_to_playhead",
        "Set Note End to Playhead Position",
        |p, s| to_playhead(p, s, Edge::End),
    )
    .key(CMD, Key::CloseBracket);
    reg.cmd("piano.pickup", "Move Note to Playhead Position", |p, s| {
        to_playhead(p, s, Edge::Both)
    })
    .key(PLAIN, Key::Semicolon);
    reg.cmd("piano.velocity_up", "Increase Note Velocity", |p, s| {
        velocity(p, s, 1);
    })
    .repeats();
    reg.cmd("piano.velocity_down", "Decrease Note Velocity", |p, s| {
        velocity(p, s, -1);
    })
    .repeats();
    reg.cmd(
        "piano.velocity_up_10",
        "Increase Note Velocity by 10",
        |p, s| {
            velocity(p, s, 10);
        },
    )
    .repeats();
    reg.cmd(
        "piano.velocity_down_10",
        "Decrease Note Velocity by 10",
        |p, s| velocity(p, s, -10),
    )
    .repeats();
    reg.numbered(
        "piano.quantize_",
        "Quantize Notes to {}",
        [1, 2, 4, 8, 16, 32, 64, 12, 24],
        grid_label,
        |p, s, n| {
            let grid = grid_beats(n);
            change(p, s, |note| {
                note.start = (note.start / grid).round() * grid;
            });
        },
    );
}

fn zoom(reg: &mut Reg) {
    reg.cmd(
        "piano.zoom_in",
        "Piano Roll Zoom In Horizontally",
        |_, s| {
            s.piano.beat_px = (s.piano.beat_px * 1.25).min(640.0);
        },
    )
    .repeats();
    reg.cmd(
        "piano.zoom_out",
        "Piano Roll Zoom Out Horizontally",
        |_, s| {
            s.piano.beat_px = (s.piano.beat_px / 1.25).max(8.0);
        },
    )
    .repeats();
    reg.cmd(
        "piano.zoom_tall",
        "Piano Roll Zoom In Vertically",
        |_, s| {
            s.piano.key_h = (s.piano.key_h * 1.2).min(40.0);
        },
    )
    .repeats();
    reg.cmd(
        "piano.zoom_short",
        "Piano Roll Zoom Out Vertically",
        |_, s| {
            s.piano.key_h = (s.piano.key_h / 1.2).max(5.0);
        },
    )
    .repeats();
    reg.cmd("piano.fit", "Piano Roll Zoom to Fit", |_, s| {
        s.piano.fit_next();
    });
}

/// `4` is a quarter note, `12` an eighth note triplet.
fn grid_beats(n: u16) -> f32 {
    4.0 / f32::from(n)
}

fn grid_label(n: u16) -> String {
    match n {
        12 => "1/8T".into(),
        24 => "1/16T".into(),
        _ => format!("1/{n}"),
    }
}

/// The region the Piano Roll shows.
fn region(p: &Project, s: &ViewState) -> Option<(usize, usize)> {
    crate::piano_roll::target_region(p, s)
}

fn notes<'a>(p: &'a mut Project, s: &ViewState) -> Option<&'a mut Vec<Note>> {
    let (t, r) = region(p, s)?;
    Some(&mut p.tracks[t].regions[r].notes)
}

/// Runs one of the Edit menu's selection commands on the notes.
fn select(p: &mut Project, s: &mut ViewState, command: NoteCommand) {
    let color = s.piano.extras.color;
    let Some((t, r)) = region(p, s) else {
        return;
    };
    let target = note_select::Target {
        notes: &mut p.tracks[t].regions[r].notes,
        selected: &mut s.piano.selected,
        clipboard: &mut s.piano.clipboard,
        paste_at: 0.0,
        color,
    };
    if note_select::run(command, target) {
        p.song_rev += 1;
    }
}

/// The selected notes' indices, or all of them when none is selected.
pub fn picked(notes: &[Note], selected: &[usize]) -> Vec<usize> {
    let mut list: Vec<usize> = selected
        .iter()
        .copied()
        .filter(|&i| i < notes.len())
        .collect();
    if list.is_empty() {
        list = (0..notes.len()).collect();
    }
    list
}

fn change(p: &mut Project, s: &mut ViewState, edit: impl Fn(&mut Note)) {
    let selected = s.piano.selected.clone();
    if let Some(notes) = notes(p, s) {
        for i in picked(notes, &selected) {
            edit(&mut notes[i]);
        }
        p.song_rev += 1;
    }
}

fn pick_like(p: &mut Project, s: &mut ViewState, like: fn(&Note, &Note) -> bool) {
    let selected = s.piano.selected.clone();
    let Some(notes) = notes(p, s) else {
        return;
    };
    let anchors: Vec<Note> = selected
        .iter()
        .filter_map(|&i| notes.get(i))
        .copied()
        .collect();
    s.piano.selected = (0..notes.len())
        .filter(|&i| anchors.iter().any(|a| like(a, &notes[i])))
        .collect();
}

/// The notes in the order they sound.
pub fn in_order(notes: &[Note]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&notes[a], &notes[b]);
        a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch))
    });
    order
}

/// Selects the note before (or after) the selection, keeping the selection when `add`.
fn step(p: &mut Project, s: &mut ViewState, forward: bool, add: bool) {
    let selected = s.piano.selected.clone();
    let Some(notes) = notes(p, s) else {
        return;
    };
    let mut order = in_order(notes);
    if !forward {
        order.reverse();
    }
    let at = order.iter().rposition(|i| selected.contains(i));
    let next = match at {
        Some(at) => order.get(at + 1),
        None => order.first(),
    };
    if let Some(&next) = next {
        if add {
            s.piano.selected.push(next);
        } else {
            s.piano.selected = vec![next];
        }
    }
}

fn end(p: &mut Project, s: &mut ViewState, last: bool) {
    let Some(notes) = notes(p, s) else {
        return;
    };
    let order = in_order(notes);
    let found = if last { order.last() } else { order.first() };
    s.piano.selected = found.into_iter().copied().collect();
}

/// Sets each note's end from the start of the next note of its pitch: with `to_next` also
/// lengthening it, else only where the two overlap.
fn trim(p: &mut Project, s: &mut ViewState, to_next: bool) {
    trim_to(p, s, move |end, next| {
        (to_next || end > next - GAP).then_some(next - GAP)
    });
}

/// `new_end(end, next_start)` gives a note's new end, from the next note that starts later.
fn trim_to(p: &mut Project, s: &mut ViewState, new_end: impl Fn(f32, f32) -> Option<f32>) {
    let selected = s.piano.selected.clone();
    let Some(notes) = notes(p, s) else {
        return;
    };
    for i in picked(notes, &selected) {
        let note = notes[i];
        let next = notes
            .iter()
            .filter(|x| x.pitch == note.pitch && x.start > note.start)
            .map(|x| x.start)
            .fold(f32::INFINITY, f32::min);
        if !next.is_finite() {
            continue;
        }
        if let Some(end) = new_end(note.start + note.len, next) {
            notes[i].len = (end - note.start).max(GAP);
        }
    }
    p.song_rev += 1;
}

/// Copies of the selected notes, straight after them.
fn repeat_notes(p: &mut Project, s: &mut ViewState) {
    let selected = s.piano.selected.clone();
    let Some(notes) = notes(p, s) else {
        return;
    };
    let list = picked(notes, &selected);
    let start = list
        .iter()
        .map(|&i| notes[i].start)
        .fold(f32::INFINITY, f32::min);
    let end = list
        .iter()
        .map(|&i| notes[i].start + notes[i].len)
        .fold(0.0, f32::max);
    if list.is_empty() {
        return;
    }
    let first = notes.len();
    for i in list {
        let mut copy = notes[i];
        copy.start += end - start;
        notes.push(copy);
    }
    s.piano.selected = (first..notes.len()).collect();
    p.song_rev += 1;
}

fn delete_duplicates(p: &mut Project, s: &mut ViewState) {
    if let Some(at) = region(p, s) {
        crate::event_ops::delete_duplicates(p, at);
        s.piano.selected.clear();
    }
}

fn nudge_beats(p: &Project, s: &ViewState) -> f32 {
    let from = region(p, s).map_or(p.position_beats, |at| super::common::span(p, at).0);
    super::nudge::beats(p, s, from) as f32
}

fn position(p: &mut Project, s: &mut ViewState, direction: f32) {
    let by = direction * nudge_beats(p, s);
    change(p, s, |n| n.start = (n.start + by).max(0.0));
}

fn length(p: &mut Project, s: &mut ViewState, direction: f32) {
    let by = direction * nudge_beats(p, s);
    change(p, s, |n| n.len = (n.len + by).max(GAP));
}

#[derive(Clone, Copy)]
enum Edge {
    Start,
    End,
    Both,
}

fn to_playhead(p: &mut Project, s: &mut ViewState, edge: Edge) {
    let Some(at) = region(p, s) else {
        return;
    };
    let here = (p.position_beats - super::common::span(p, at).0) as f32;
    if here < 0.0 {
        return;
    }
    let selected = s.piano.selected.clone();
    let Some(notes) = notes(p, s) else {
        return;
    };
    let list = picked(notes, &selected);
    // Moving keeps the notes' distances: the first one lands on the playhead.
    let first = list
        .iter()
        .map(|&i| notes[i].start)
        .fold(f32::INFINITY, f32::min);
    for i in list {
        let note = &mut notes[i];
        match edge {
            Edge::Both => note.start += here - first,
            Edge::Start if here < note.start + note.len => {
                note.len += note.start - here;
                note.start = here;
            }
            Edge::End if here > note.start => note.len = here - note.start,
            _ => {}
        }
    }
    p.song_rev += 1;
}

fn velocity(p: &mut Project, s: &mut ViewState, by: i32) {
    change(p, s, |n| {
        n.vel = (i32::from(n.vel) + by).clamp(1, 127) as u8;
    });
}
