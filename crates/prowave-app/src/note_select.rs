//! The interface of [`prowave_studio::note_select`].
pub(crate) use prowave_studio::note_select::*;

use crate::i18n::tr;
#[cfg(test)]
use crate::model::Note;
#[cfg(test)]
use crate::piano_color::NoteColor;
use egui::Ui;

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
