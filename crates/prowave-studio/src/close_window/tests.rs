use super::*;
use crate::file_commands::FileCmd;
use crate::model::Project;
use crate::ViewState;

#[test]
fn a_window_opened_and_closed_by_itself_is_forgotten() {
    let (_, mut s) = (Project::demo(), ViewState::new());
    s.show_groups = true;
    track(&mut s);
    s.show_groups = false;
    s.show_colors = true;
    close(&mut s);
    assert!(!s.show_colors && s.file_cmd.is_none());
}

#[test]
fn close_shuts_the_window_opened_last_then_the_project() {
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    s.show_groups = true;
    track(&mut s);
    s.show_plugin_manager = true;
    track(&mut s);
    crate::menus::apply("Close", &mut p, &mut s);
    assert!(!s.show_plugin_manager && s.show_groups, "the newest first");
    crate::menus::apply("Close", &mut p, &mut s);
    assert!(!s.show_groups);
    assert_eq!(
        s.file_cmd, None,
        "no project closed while windows were open"
    );
    crate::menus::apply("Close", &mut p, &mut s);
    assert_eq!(s.file_cmd, Some(FileCmd::Close));
    assert!(crate::keys::shortcut_of("Close").is_some());
}
