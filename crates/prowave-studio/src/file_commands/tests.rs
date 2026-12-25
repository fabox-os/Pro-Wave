use super::*;
use crate::model::Project;

#[test]
fn playhead_and_selection_are_not_unsaved_changes() {
    let mut p = Project::demo();
    let before = content(&p);
    p.position_beats = 12.0;
    p.selected_track = 2;
    assert_eq!(content(&p), before);
    p.tempo += 1.0;
    assert_ne!(content(&p), before);
}

#[test]
fn menu_entries_and_key_commands() {
    assert_eq!(FileCmd::from_menu("Save As…"), Some(FileCmd::SaveAs));
    assert_eq!(FileCmd::from_menu("Bounce"), None);
    assert_eq!(FileCmd::from_menu("Close Project"), Some(FileCmd::Close));
    let save_as = FileCmd::SaveAs.shortcut().unwrap();
    assert!(save_as.modifiers.shift && save_as.key == Key::S);
    assert!(!FileCmd::Save.shortcut().unwrap().modifiers.shift);
    assert_eq!(
        FileCmd::from_menu("Save A Copy As…"),
        Some(FileCmd::SaveCopy)
    );
    assert_eq!(FileCmd::from_menu("Revert to Saved"), Some(FileCmd::Revert));
    assert!(FileCmd::SaveCopy.shortcut().is_none() && FileCmd::OpenRecent.shortcut().is_none());
}
