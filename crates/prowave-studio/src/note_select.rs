//! The Piano Roll's Edit commands (Logic Pro: Edit > Select, Delete, Cut, Copy, Paste) on a
//! region's notes, and the Edit menu of the menu bar while the Piano Roll has key focus. The
//! selection is a list of note indices; no UI except the Select submenu.
use crate::model::Note;
use crate::piano_color::NoteColor;
use crate::ViewState;

/// Notes starting within this many beats of each other are at the same position.
const SAME_POSITION: f32 = 1.0 / 64.0;
/// The most notes a clipboard holds.
const MAX_COPIED: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteCommand {
    SelectAll,
    DeselectAll,
    Invert,
    /// Every note from the first selected one on.
    Following,
    FollowingSamePitch,
    EqualPitches,
    /// Notes at the same place in the region as a selected one.
    EqualPositions,
    /// Notes at the same place within their beat as a selected one.
    EqualSubpositions,
    /// Notes of the same colour as a selected one, in the current Note Color.
    EqualColors,
    EqualChannels,
    /// The highest (or lowest) note of each chord.
    Highest,
    Lowest,
    Delete,
    Cut,
    Copy,
    Paste,
}

/// While the Piano Roll has key focus, the menu bar's Edit entries act on its notes. Returns
/// true when `label` is one of them.
pub fn menu(label: &str, s: &mut ViewState) -> bool {
    if !s.piano_focus {
        return false;
    }
    let command = match label {
        "Select All" => NoteCommand::SelectAll,
        "Deselect All" => NoteCommand::DeselectAll,
        "Delete" => NoteCommand::Delete,
        "Cut" => NoteCommand::Cut,
        "Copy" => NoteCommand::Copy,
        "Paste" => NoteCommand::Paste,
        _ => return false,
    };
    s.piano.command = Some(command);
    true
}

/// Whether `label` is on offer while the Piano Roll has key focus (`None`: not one of its
/// entries, or it does not have focus).
pub fn menu_enabled(label: &str, s: &ViewState) -> Option<bool> {
    if !s.piano_focus {
        return None;
    }
    match label {
        "Select All" => Some(true),
        "Deselect All" | "Delete" | "Cut" | "Copy" => Some(!s.piano.selected.is_empty()),
        "Paste" => Some(!s.piano.clipboard.is_empty()),
        _ => None,
    }
}

/// The notes a selection command works on.
pub struct Target<'a> {
    pub notes: &'a mut Vec<Note>,
    pub selected: &'a mut Vec<usize>,
    pub clipboard: &'a mut Vec<Note>,
    /// Where Paste puts the first copied note, in beats from the region's start.
    pub paste_at: f32,
    pub color: NoteColor,
}

/// Runs `command`; returns true when the notes changed.
pub fn run(command: NoteCommand, t: Target<'_>) -> bool {
    let Target {
        notes,
        selected,
        clipboard,
        paste_at,
        color,
    } = t;
    selected.retain(|&i| i < notes.len());
    let anchors: Vec<Note> = selected.iter().map(|&i| notes[i]).collect();
    let matching = |f: &dyn Fn(&Note, &Note) -> bool| -> Vec<usize> {
        (0..notes.len())
            .filter(|&i| anchors.iter().any(|a| f(a, &notes[i])))
            .collect()
    };
    match command {
        NoteCommand::SelectAll => *selected = (0..notes.len()).collect(),
        NoteCommand::DeselectAll => selected.clear(),
        NoteCommand::Invert => {
            *selected = (0..notes.len()).filter(|i| !selected.contains(i)).collect();
        }
        NoteCommand::Following => {
            if let Some(first) = anchors.iter().map(|n| n.start).reduce(f32::min) {
                *selected = (0..notes.len())
                    .filter(|&i| notes[i].start >= first - SAME_POSITION)
                    .collect();
            }
        }
        NoteCommand::FollowingSamePitch => {
            *selected = matching(&|a, n| n.pitch == a.pitch && n.start >= a.start - SAME_POSITION);
        }
        NoteCommand::EqualPitches => *selected = matching(&|a, n| n.pitch == a.pitch),
        NoteCommand::EqualPositions => {
            *selected = matching(&|a, n| (n.start - a.start).abs() < SAME_POSITION);
        }
        NoteCommand::EqualSubpositions => {
            *selected = matching(&|a, n| {
                let d = (n.start.rem_euclid(1.0) - a.start.rem_euclid(1.0)).abs();
                d.min(1.0 - d) < SAME_POSITION
            });
        }
        NoteCommand::EqualColors => {
            let region = crate::rgb::Rgb(160, 160, 160);
            *selected = matching(&|a, n| color.of(a, region) == color.of(n, region));
        }
        NoteCommand::EqualChannels => *selected = matching(&|a, n| n.chan == a.chan),
        NoteCommand::Highest | NoteCommand::Lowest => {
            let highest = command == NoteCommand::Highest;
            *selected = (0..notes.len())
                .filter(|&i| {
                    let n = notes[i];
                    !notes.iter().any(|o| {
                        (o.start - n.start).abs() < SAME_POSITION
                            && if highest {
                                o.pitch > n.pitch
                            } else {
                                o.pitch < n.pitch
                            }
                    })
                })
                .collect();
        }
        NoteCommand::Copy => copy(&anchors, clipboard),
        NoteCommand::Cut => {
            copy(&anchors, clipboard);
            return delete(notes, selected);
        }
        NoteCommand::Delete => return delete(notes, selected),
        NoteCommand::Paste => return paste(notes, selected, clipboard, paste_at),
    }
    false
}

/// Keeps `from` on the clipboard, their starts counted from the earliest one.
fn copy(from: &[Note], clipboard: &mut Vec<Note>) {
    let Some(first) = from.iter().map(|n| n.start).reduce(f32::min) else {
        return;
    };
    *clipboard = from
        .iter()
        .take(MAX_COPIED)
        .map(|&n| Note {
            start: n.start - first,
            ..n
        })
        .collect();
}

fn delete(notes: &mut Vec<Note>, selected: &mut Vec<usize>) -> bool {
    if selected.is_empty() {
        return false;
    }
    selected.sort_unstable();
    selected.dedup();
    for &i in selected.iter().rev() {
        notes.remove(i);
    }
    selected.clear();
    true
}

fn paste(notes: &mut Vec<Note>, selected: &mut Vec<usize>, clipboard: &[Note], at: f32) -> bool {
    if clipboard.is_empty() || !at.is_finite() {
        return false;
    }
    let first = notes.len();
    notes.extend(clipboard.iter().map(|&n| Note {
        start: at.max(0.0) + n.start,
        ..n
    }));
    *selected = (first..notes.len()).collect();
    true
}
