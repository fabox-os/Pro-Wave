//! What the Library's rows and buttons do: load a patch, save the track's strip as one, delete
//! one, and answer its two dialogs.
use super::{load, user, Dialog, Hit, LibraryView};
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::waker::Waker;
use crate::ViewState;

/// Loads the clicked patch onto the selected track.
pub fn load_hit(p: &mut Project, s: &mut ViewState, hit: &Hit, waker: &Waker) {
    let v = &mut s.library;
    let result = match hit {
        Hit::Factory(c, pi) => {
            let dir = v.sound_dir();
            load::factory_patch(p, v, *c, *pi, &dir)
        }
        Hit::User(i) => match v.user_patches().get(*i).cloned() {
            Some(patch) => user::load(&patch.path, waker)
                .map(|strip| load::user_strip(p, v, &strip, &patch.path)),
            None => Ok(()),
        },
    };
    if let Err(e) = result {
        s.status = Some(trf("Cannot load the patch: {}", &[&e]));
    }
}

/// Saves the selected track's strip as the user patch `name`.
pub fn save_as(p: &Project, s: &mut ViewState, name: &str) -> bool {
    if p.tracks.get(p.selected_track).is_none() {
        return false;
    }
    let v = &mut s.library;
    let Some(dir) = v.patch_dir() else {
        s.status = Some(tr("Cannot save the patch: there is no config folder").into());
        return false;
    };
    match user::save_track(&dir, name, p, p.selected_track) {
        Ok(path) => {
            v.user = None;
            v.loaded = None;
            v.loaded_user = Some(path);
            s.status = Some(trf("Patch saved: {}", &[&name]));
            true
        }
        Err(e) => {
            s.status = Some(trf("Cannot save the patch: {}", &[&e]));
            false
        }
    }
}

/// Removes the user patch's file.
pub fn delete(s: &mut ViewState, patch: &user::UserPatch) {
    let v = &mut s.library;
    match std::fs::remove_file(&patch.path) {
        Ok(()) => {
            v.user = None;
            v.loaded_user = None;
            s.status = Some(trf("Patch deleted: {}", &[&patch.name]));
        }
        Err(e) => s.status = Some(trf("Cannot delete the patch: {}", &[&e.to_string()])),
    }
}

/// The user patch that Delete would remove: the one last loaded or saved.
pub fn deletable(v: &mut LibraryView) -> Option<user::UserPatch> {
    let path = v.loaded_user.clone()?;
    v.user_patches().iter().find(|p| p.path == path).cloned()
}

/// The Delete button: asks before anything is removed.
pub fn ask_delete(v: &mut LibraryView) {
    v.dialog = deletable(v).map(Dialog::Delete);
}

/// The Save… button: asks for the patch's name, the track's to start with.
pub fn ask_save(p: &Project, v: &mut LibraryView) {
    let name = p
        .tracks
        .get(p.selected_track)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    v.dialog = Some(Dialog::Save { name, error: false });
}

/// The confirming button of the dialog that is up. A name that no file can have keeps it up,
/// with the reason shown.
pub fn confirm(p: &Project, s: &mut ViewState) {
    let open = match s.library.dialog.take() {
        Some(Dialog::Save { name, .. }) => match crate::prompts::valid_name(&name) {
            Some(valid) => (!save_as(p, s, &valid)).then_some(Dialog::Save { name, error: false }),
            None => Some(Dialog::Save { name, error: true }),
        },
        Some(Dialog::Delete(patch)) => {
            delete(s, &patch);
            None
        }
        None => None,
    };
    s.library.dialog = open;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn a_bad_name_keeps_the_dialog_up_and_a_good_one_saves() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Project::demo();
        let ti = p.add_track(TrackKind::Instrument);
        p.selected_track = ti;
        let mut s = ViewState::new();
        s.library.patch_dir = Some(dir.path().join("patches"));
        ask_save(&p, &mut s.library);
        let Some(Dialog::Save { name, .. }) = &mut s.library.dialog else {
            panic!("asked for a name");
        };
        assert_eq!(*name, p.tracks[ti].name);
        *name = "../escape".into();
        confirm(&p, &mut s);
        assert!(matches!(
            s.library.dialog,
            Some(Dialog::Save { error: true, .. })
        ));
        assert!(!dir.path().join("escape.pwpatch").exists());
        if let Some(Dialog::Save { name, .. }) = &mut s.library.dialog {
            *name = " Night Keys ".into();
        }
        confirm(&p, &mut s);
        assert!(s.library.dialog.is_none());
        assert_eq!(s.library.user_patches()[0].name, "Night Keys");
        ask_delete(&mut s.library);
        assert!(matches!(s.library.dialog, Some(Dialog::Delete(_))));
        confirm(&p, &mut s);
        assert!(s.library.user_patches().is_empty());
    }
}
