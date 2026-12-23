//! The Piano Roll's Edit commands (Logic Pro: Edit > Select, Delete, Cut, Copy, Paste) on a
//! region's notes, and the Edit menu of the menu bar while the Piano Roll has key focus. The
//! selection is a list of note indices; no UI except the Select submenu.
use crate::i18n::tr;
use crate::model::Note;
use crate::piano_color::NoteColor;
use crate::UiState;
use egui::Ui;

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

/// The Select submenu, in Logic's order, and whether each needs a selection.
const SELECT_MENU: [(&str, NoteCommand, bool); 11] = [
    ("Invert Selection", NoteCommand::Invert, false),
    ("Select All Following", NoteCommand::Following, true),
    (
        "Select All Following of Same Pitch",
        NoteCommand::FollowingSamePitch,
        true,
    ),
    ("Select Equal Pitches", NoteCommand::EqualPitches, true),
    ("Select Equal Positions", NoteCommand::EqualPositions, true),
    (
        "Select Equal Subpositions",
        NoteCommand::EqualSubpositions,
        true,
    ),
    ("Select Equal Colors", NoteCommand::EqualColors, true),
    ("Select Equal Channels", NoteCommand::EqualChannels, true),
    ("Select Highest Notes", NoteCommand::Highest, false),
    ("Select Lowest Notes", NoteCommand::Lowest, false),
    ("Deselect All", NoteCommand::DeselectAll, true),
];

/// The entries of the Select submenu; returns the one picked.
fn select_menu(ui: &mut Ui, has_selection: bool) -> Option<NoteCommand> {
    let mut picked = None;
    ui.menu_button(tr("Select"), |ui| {
        ui.set_min_width(230.0);
        for (label, command, needs) in SELECT_MENU {
            if ui
                .add_enabled(has_selection || !needs, egui::Button::new(tr(label)))
                .clicked()
            {
                picked = Some(command);
                ui.close();
            }
        }
    });
    picked
}

/// The toolbar's Edit menu entries for the notes; returns the one picked.
pub fn edit_menu(ui: &mut Ui, has_selection: bool, can_paste: bool) -> Option<NoteCommand> {
    let delete = crate::keys::hint(ui.ctx(), "piano.delete");
    let all = crate::keys::hint(ui.ctx(), "piano.select_all");
    let mut picked = None;
    for (label, command, on, keys) in [
        ("Cut", NoteCommand::Cut, has_selection, String::new()),
        ("Copy", NoteCommand::Copy, has_selection, String::new()),
        ("Paste", NoteCommand::Paste, can_paste, String::new()),
        ("Delete", NoteCommand::Delete, has_selection, delete),
        ("Select All", NoteCommand::SelectAll, true, all),
    ] {
        let button = egui::Button::new(tr(label)).shortcut_text(keys);
        if ui.add_enabled(on, button).clicked() {
            picked = Some(command);
            ui.close();
        }
    }
    select_menu(ui, has_selection).or(picked)
}

/// The command of this frame's key press, taken out of the input. Command+C, X and V arrive
/// as clipboard events.
pub fn keys(ui: &Ui) -> Option<NoteCommand> {
    if crate::keys::take(ui, "piano.delete") {
        return Some(NoteCommand::Delete);
    }
    if crate::keys::take(ui, "piano.select_all") {
        return Some(NoteCommand::SelectAll);
    }
    ui.input_mut(|i| {
        let at = i.events.iter().position(|e| {
            matches!(
                e,
                egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)
            )
        })?;
        Some(match i.events.remove(at) {
            egui::Event::Copy => NoteCommand::Copy,
            egui::Event::Cut => NoteCommand::Cut,
            _ => NoteCommand::Paste,
        })
    })
}

/// Paste only reaches the app when the system clipboard holds something.
pub fn claim_clipboard(ctx: &egui::Context, command: NoteCommand) {
    if matches!(command, NoteCommand::Copy | NoteCommand::Cut) {
        ctx.copy_text("Pro Wave".into());
    }
}

/// While the Piano Roll has key focus, the menu bar's Edit entries act on its notes. Returns
/// true when `label` is one of them.
pub fn menu(label: &str, s: &mut UiState) -> bool {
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
pub fn menu_enabled(label: &str, s: &UiState) -> Option<bool> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f32, pitch: u8, chan: u8) -> Note {
        Note {
            start,
            len: 0.5,
            pitch,
            vel: 90,
            chan,
            ..Note::default()
        }
    }

    fn notes() -> Vec<Note> {
        vec![
            note(0.0, 60, 0),
            note(0.0, 64, 1),
            note(1.5, 60, 0),
            note(2.0, 67, 0),
        ]
    }

    fn selected(command: NoteCommand, from: &[usize]) -> Vec<usize> {
        let (mut n, mut sel, mut clip) = (notes(), from.to_vec(), Vec::new());
        assert!(!run(
            command,
            Target {
                notes: &mut n,
                selected: &mut sel,
                clipboard: &mut clip,
                paste_at: 0.0,
                color: NoteColor::Velocity,
            }
        ));
        sel
    }

    #[test]
    fn each_command_selects_what_logic_does() {
        use NoteCommand::*;
        assert_eq!(selected(SelectAll, &[]), [0, 1, 2, 3]);
        assert_eq!(selected(DeselectAll, &[1]), [0usize; 0]);
        assert_eq!(selected(Invert, &[0, 2]), [1, 3]);
        assert_eq!(selected(Following, &[2]), [2, 3]);
        assert_eq!(selected(FollowingSamePitch, &[0]), [0, 2]);
        assert_eq!(selected(EqualPitches, &[2]), [0, 2]);
        assert_eq!(selected(EqualPositions, &[1]), [0, 1]);
        assert_eq!(selected(EqualSubpositions, &[2]), [2]);
        assert_eq!(selected(EqualSubpositions, &[3]), [0, 1, 3]);
        assert_eq!(selected(EqualChannels, &[1]), [1]);
        assert_eq!(selected(EqualColors, &[1]), [0, 1, 2, 3]);
        assert_eq!(selected(Highest, &[]), [1, 2, 3]);
        assert_eq!(selected(Lowest, &[]), [0, 2, 3]);
    }

    #[test]
    fn cut_and_paste_move_notes_to_the_playhead() {
        let (mut n, mut sel, mut clip) = (notes(), vec![2, 3], Vec::new());
        let go = |c, n: &mut Vec<Note>, sel: &mut Vec<usize>, clip: &mut Vec<Note>| {
            run(
                c,
                Target {
                    notes: n,
                    selected: sel,
                    clipboard: clip,
                    paste_at: 4.0,
                    color: NoteColor::Velocity,
                },
            )
        };
        assert!(go(NoteCommand::Cut, &mut n, &mut sel, &mut clip));
        assert_eq!(n.len(), 2);
        assert_eq!(clip.iter().map(|x| x.start).collect::<Vec<_>>(), [0.0, 0.5]);
        assert!(go(NoteCommand::Paste, &mut n, &mut sel, &mut clip));
        assert_eq!(sel, [2, 3]);
        assert_eq!((n[2].start, n[2].pitch, n[3].start), (4.0, 60, 4.5));
    }
}
