//! The interface of [`prowave_studio::close_window`].
pub(crate) use prowave_studio::close_window::*;

#[cfg(test)]
use crate::file_commands::FileCmd;
#[cfg(test)]
use crate::UiState;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Project;

    #[test]
    fn close_shuts_the_window_opened_last_then_the_project() {
        let (mut p, mut s) = (Project::demo(), UiState::new());
        s.show_groups = true;
        crate::menu_features::draw(
            crate::menu_features::WindowId::CloseWindow,
            &egui::Context::default(),
            &mut p,
            &mut s,
        );
        s.show_plugin_manager = true;
        crate::menu_features::draw(
            crate::menu_features::WindowId::CloseWindow,
            &egui::Context::default(),
            &mut p,
            &mut s,
        );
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
        assert!(crate::menus::shortcut_of("Close").is_some());
    }

    #[test]
    fn a_window_opened_and_closed_by_itself_is_forgotten() {
        let (_, mut s) = (Project::demo(), UiState::new());
        s.show_groups = true;
        track(&mut s);
        s.show_groups = false;
        s.show_colors = true;
        close(&mut s);
        assert!(!s.show_colors && s.file_cmd.is_none());
    }
}
