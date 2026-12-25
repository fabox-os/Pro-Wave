//! Score Editor commands: the selected note, its pitch, position and value.
use super::piano::in_order;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::model::Note;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::ViewState;

const GROUP: &str = "Score Editor";
const ALT: Modifiers = Modifiers::ALT;
const PLAIN: Modifiers = Modifiers::NONE;
const ALT_SHIFT: Modifiers = Modifiers { shift: true, ..ALT };

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Score);
    reg.cmd("score.previous", "Select Previous Score Note", |p, s| {
        step(p, s, false);
    })
    .key(PLAIN, Key::ArrowLeft)
    .repeats();
    reg.cmd("score.next", "Select Next Score Note", |p, s| {
        step(p, s, true);
    })
    .key(PLAIN, Key::ArrowRight)
    .repeats();
    reg.cmd("score.delete", "Delete Score Note", delete)
        .key(PLAIN, Key::Delete)
        .key(PLAIN, Key::Backspace);
    reg.cmd("score.up", "Transpose Score Note Up", |p, s| pitch(p, s, 1))
        .key(ALT, Key::ArrowUp)
        .repeats();
    reg.cmd("score.down", "Transpose Score Note Down", |p, s| {
        pitch(p, s, -1);
    })
    .key(ALT, Key::ArrowDown)
    .repeats();
    reg.cmd(
        "score.octave_up",
        "Transpose Score Note Up an Octave",
        |p, s| {
            pitch(p, s, 12);
        },
    )
    .key(ALT_SHIFT, Key::ArrowUp)
    .repeats();
    reg.cmd(
        "score.octave_down",
        "Transpose Score Note Down an Octave",
        |p, s| pitch(p, s, -12),
    )
    .key(ALT_SHIFT, Key::ArrowDown)
    .repeats();
    reg.cmd("score.left", "Nudge Score Note Position Left", |p, s| {
        position(p, s, -1.0);
    })
    .key(ALT, Key::ArrowLeft)
    .repeats();
    reg.cmd("score.right", "Nudge Score Note Position Right", |p, s| {
        position(p, s, 1.0);
    })
    .key(ALT, Key::ArrowRight)
    .repeats();
    reg.numbered(
        "score.length_",
        "Set Score Note Value to {}",
        [1, 2, 4, 8, 16, 32],
        |n| format!("1/{n}"),
        |p, s, n| change(p, s, |note| note.len = 4.0 / f32::from(n)),
    );
    reg.cmd("score.dot", "Dot or Undot Score Note", |p, s| {
        change(p, s, |note| {
            let log = note.len.log2();
            // A plain value is a power of two; anything else is taken as dotted.
            note.len = if (log - log.round()).abs() < 1e-3 {
                note.len * 1.5
            } else {
                note.len / 1.5
            };
        });
    });
    reg.cmd(
        "score.velocity_up",
        "Increase Score Note Velocity",
        |p, s| {
            change(p, s, |n| n.vel = n.vel.saturating_add(8).min(127));
        },
    )
    .repeats();
    reg.cmd(
        "score.velocity_down",
        "Decrease Score Note Velocity",
        |p, s| change(p, s, |n| n.vel = n.vel.saturating_sub(8).max(1)),
    )
    .repeats();
    reg.cmd("score.zoom_in", "Score Zoom In", |_, s| {
        s.score.beat_px = (s.score.beat_px * 1.2).min(200.0);
    })
    .repeats();
    reg.cmd("score.zoom_out", "Score Zoom Out", |_, s| {
        s.score.beat_px = (s.score.beat_px / 1.2).max(20.0);
    })
    .repeats();
}

/// The MIDI region the Score Editor shows.
fn region(p: &Project, s: &ViewState) -> Option<(usize, usize)> {
    crate::editor_pane::region_for(p, s, |r| {
        r.audio.is_none() && r.folder.is_none() && r.generated.is_none()
    })
    .filter(|&(t, _)| p.tracks[t].kind != TrackKind::Audio)
}

/// The selected note and its region: the region on show, or one a lane beside it shows.
fn selected(p: &Project, s: &ViewState) -> Option<((usize, usize), usize)> {
    let at = region(p, s)?;
    let (of, i) = s.score.selected?;
    let shown = of == at
        || crate::score::lanes(p, at.0, at.1)
            .iter()
            .any(|l| (l.ti, l.ri) == of);
    let there = shown && i < p.tracks.get(of.0)?.regions.get(of.1)?.notes.len();
    there.then_some((of, i))
}

pub fn selected_note(p: &Project, s: &ViewState) -> Option<Note> {
    selected(p, s).map(|((t, r), i)| p.tracks[t].regions[r].notes[i])
}

pub fn change(p: &mut Project, s: &mut ViewState, edit: impl FnOnce(&mut Note)) {
    if let Some((at, i)) = selected(p, s) {
        edit(&mut p.tracks[at.0].regions[at.1].notes[i]);
        p.song_rev += 1;
    }
}

fn step(p: &mut Project, s: &mut ViewState, forward: bool) {
    let Some(at) = region(p, s) else {
        return;
    };
    let mut order = in_order(&p.tracks[at.0].regions[at.1].notes);
    if !forward {
        order.reverse();
    }
    let now = selected(p, s).map(|x| x.1);
    let next = match now.and_then(|i| order.iter().position(|&x| x == i)) {
        Some(found) => order.get(found + 1),
        None => order.first(),
    };
    if let Some(&next) = next {
        s.score.selected = Some((at, next));
    }
}

fn delete(p: &mut Project, s: &mut ViewState) {
    if let Some((at, i)) = selected(p, s) {
        p.tracks[at.0].regions[at.1].notes.remove(i);
        s.score.selected = None;
        p.song_rev += 1;
    }
}

fn pitch(p: &mut Project, s: &mut ViewState, by: i32) {
    change(p, s, |n| {
        n.pitch = (i32::from(n.pitch) + by).clamp(0, 127) as u8;
    });
}

/// Moves the note by the grid of the Score Editor, a sixteenth note.
fn position(p: &mut Project, s: &mut ViewState, direction: f32) {
    change(p, s, |n| n.start = (n.start + direction * 0.25).max(0.0));
}
