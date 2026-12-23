//! The Rename Project window; see [`prowave_studio::rename_project`].

#[cfg(test)]
use crate::file_commands::content;
use crate::file_commands::FileCmd;
use crate::i18n::tr;
use crate::model::Project;
use crate::prompts::{self, Reply};
#[cfg(test)]
use crate::App;
use crate::UiState;

fn answer(s: &mut UiState, reply: Reply) {
    let Some(mut w) = s.file_menu.rename.window.take() else {
        return;
    };
    if reply == Reply::Cancel {
        return;
    }
    match prompts::valid_name(&w.name) {
        Some(name) => {
            s.file_menu.rename.pending = Some(name);
            s.file_cmd = Some(FileCmd::Rename);
        }
        None => {
            w.error = Some(prompts::name_help().to_string());
            s.file_menu.rename.window = Some(w);
        }
    }
}

pub(crate) fn show(ctx: &egui::Context, _: &mut Project, s: &mut UiState) {
    let Some(w) = s.file_menu.rename.window.as_mut() else {
        return;
    };
    let reply = prompts::name_window(
        ctx,
        "rename-project",
        tr("Rename Project"),
        &mut w.name,
        tr("Rename"),
        w.error.as_deref(),
    );
    if let Some(reply) = reply {
        answer(s, reply);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::file_commands::tests::app;

    fn rename(a: &mut App, name: &str) {
        crate::menus::apply("Rename Project…", &mut a.session.project, &mut a.session.ui);
        a.session.ui.file_menu.rename.window.as_mut().unwrap().name = name.into();
        answer(&mut a.session.ui, Reply::Ok);
        if let Some(cmd) = a.session.ui.file_cmd.take() {
            a.run_file_cmd(cmd, &egui::Context::default());
        }
    }

    #[test]
    fn renaming_a_saved_project_renames_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        assert!(a.save_to(&dir.path().join("Old")));
        rename(&mut a, "New v2.0");
        let new = dir.path().join("New v2.0.prowave");
        assert!(new.is_file() && !dir.path().join("Old.prowave").exists());
        assert_eq!(a.session.path.as_deref(), Some(new.as_path()));
        assert_eq!(a.session.project.name, "New v2.0");
        assert_eq!(
            content(&a.session.project),
            a.session.saved,
            "nothing left to save"
        );
    }

    #[test]
    fn renaming_keeps_unsaved_changes_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app();
        std::fs::write(dir.path().join("Taken.prowave"), b"other").unwrap();
        assert!(a.save_to(&dir.path().join("Mine")));
        a.session.project.tempo += 1.0;
        rename(&mut a, "Taken");
        assert!(a.session.ui.file_menu.rename.is_open(), "says why");
        assert_eq!(a.session.project.name, "Mine");
        assert_eq!(
            std::fs::read(dir.path().join("Taken.prowave")).unwrap(),
            b"other"
        );

        rename(&mut a, "Free");
        assert_eq!(a.session.project.name, "Free");
        assert_ne!(content(&a.session.project), a.session.saved);
    }

    #[test]
    fn an_unsaved_project_only_takes_the_name() {
        let mut a = app();
        rename(&mut a, "Sketch");
        assert_eq!(a.session.project.name, "Sketch");
        assert_eq!(a.session.path, None);
    }
}
