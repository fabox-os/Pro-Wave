//! The user's own patches: `.pwpatch` files in the patch folder of the config folder, listed
//! under "User Patches" and found by the search.
pub use crate::model::Project;
use crate::model::Track;
pub use crate::model::TrackKind;
use crate::waker::Waker;
use prowave_project::PatchDoc;
use prowave_project::ProjectDoc;
use prowave_project::PATCH_EXTENSION;
use std::path::Path;
use std::path::PathBuf;

/// More patch files than this are not listed.
const MAX_FILES: usize = 2000;

/// One saved patch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserPatch {
    pub name: String,
    pub path: PathBuf,
}

/// Where user patches are kept, if there is a config folder.
pub fn default_dir() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("patches"))
}

/// The patches in `dir`, by name. The file's name is the patch's name.
pub fn list(dir: &Path) -> Vec<UserPatch> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut patches: Vec<UserPatch> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == PATCH_EXTENSION))
        .filter_map(|path| {
            let name = path.file_stem()?.to_str()?.to_string();
            Some(UserPatch { name, path })
        })
        .take(MAX_FILES)
        .collect();
    patches.sort_by_key(|p| p.name.to_lowercase());
    patches
}

/// The file of the patch called `name` in `dir`.
pub fn path_of(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{PATCH_EXTENSION}"))
}

/// Saves the strip of `track` as the patch `name`, replacing one of that name.
#[cfg(any(test, feature = "test-support"))]
pub fn save(dir: &Path, name: &str, track: &Track) -> Result<PathBuf, String> {
    write(dir, name, crate::project_io::track_doc(track))
}

/// [`save`] for track `ti` of `p`; a Drum Machine's patch keeps its pads' strips too.
pub fn save_track(dir: &Path, name: &str, p: &Project, ti: usize) -> Result<PathBuf, String> {
    let track = p.tracks.get(ti).ok_or("no track")?;
    let mut doc = crate::project_io::track_doc(track);
    if let Some(drums) = &mut doc.drums {
        crate::instruments::pad_docs::strips_into(p, ti, drums);
    }
    write(dir, name, doc)
}

/// The pads' strips a patch file holds, for a Drum Machine.
pub fn pad_strips(path: &Path) -> Option<prowave_project::DrumsDoc> {
    prowave_project::load_patch(path).ok()?.track.drums
}

fn write(dir: &Path, name: &str, track: prowave_project::TrackDoc) -> Result<PathBuf, String> {
    let patch = PatchDoc::new(name, track);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = path_of(dir, name);
    prowave_project::save_patch(&path, &patch).map_err(|e| e.to_string())?;
    Ok(path)
}

/// The track (strip only) a patch file describes. Its values are checked as those of a project.
pub fn load(path: &Path, waker: &Waker) -> Result<Track, String> {
    let patch = prowave_project::load_patch(path).map_err(|e| e.to_string())?;
    let doc = ProjectDoc {
        tracks: vec![patch.track],
        ..ProjectDoc::default()
    };
    let (mut p, _) = crate::project_io::from_doc(&doc, Path::new(""), waker);
    if p.tracks.is_empty() {
        return Err("no strip in the patch".into());
    }
    let mut track = p.tracks.remove(0);
    track.regions.clear();
    track.name = patch.name;
    Ok(track)
}

/// Whether a strip can be saved as a patch: a Folder or VCA track has no channel strip.
pub fn can_save(p: &Project) -> bool {
    p.tracks
        .get(p.selected_track)
        .is_some_and(|t| !matches!(t.kind, TrackKind::Folder | TrackKind::Vca))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SendSlot;

    #[test]
    fn a_saved_strip_lists_and_loads_again() {
        let dir = tempfile::tempdir().expect("dir");
        let mut t = Track::new("Keys", TrackKind::Instrument);
        t.volume_db = -4.5;
        t.pan = 0.25;
        t.sends = vec![SendSlot {
            bus: Some(2),
            level: 0.5,
            pre: true,
            tap: Default::default(),
        }];
        t.inserts = crate::model::inserts_from_names(&["Channel EQ", "Chorus"]);
        crate::library::factory::install(
            &mut t,
            &crate::library::factory::voice("Vintage Clav", "Funky Clav"),
            dir.path(),
        )
        .expect("clav");
        save(dir.path(), "My Clav", &t).expect("save");
        assert_eq!(
            list(dir.path())
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["My Clav"]
        );
        let got = load(&path_of(dir.path(), "My Clav"), &Waker::default()).expect("load");
        assert_eq!(got.name, "My Clav");
        assert_eq!(
            (got.volume_db, got.pan, got.sends.clone()),
            (-4.5, 0.25, t.sends.clone())
        );
        assert_eq!(got.inserts, t.inserts);
        assert_eq!(got.synth, t.synth);
        assert!(got.regions.is_empty());
        std::fs::write(dir.path().join("broken.pwpatch"), b"{").expect("write");
        assert!(load(&dir.path().join("broken.pwpatch"), &Waker::default()).is_err());
    }

    #[test]
    fn the_sampler_patches_survive_saving() {
        let dir = tempfile::tempdir().expect("dir");
        let waker = Waker::default();
        for (category, name) in [
            ("Vintage Mellotron", "Tape Flutes"),
            ("Quick Sampler", "Sliced Breakbeat"),
            ("Electronic Drum Kit", "Classic 808 Kit"),
            ("Drum Kit", "Brushed Jazz Kit"),
            ("Keyboards", "Suitcase Tremolo"),
        ] {
            let mut t = Track::new(name, TrackKind::Instrument);
            let voice = crate::library::factory::voice(category, name);
            crate::library::factory::install(&mut t, &voice, dir.path()).expect("install");
            save(dir.path(), name, &t).expect("save");
            let got = load(&path_of(dir.path(), name), &waker).expect("load");
            assert_eq!(
                crate::instrument_slot::current(&got),
                crate::instrument_slot::current(&t),
                "{name}"
            );
            assert_eq!(got.sampler, t.sampler, "{name}");
            assert_eq!(got.drums, t.drums, "{name}");
            assert_eq!(got.acoustic, t.acoustic, "{name}");
            assert_eq!(got.epiano, t.epiano, "{name}");
        }
    }

    #[test]
    fn a_patch_of_a_drum_machine_keeps_its_pads_strips() {
        let mut p = crate::model::Project::empty();
        let i = p.add_track(crate::model::TrackKind::Instrument);
        p.tracks[i].drums = Some(crate::drum_kit::DrumsUse::new());
        assert!(p.sync_pad_tracks());
        let kick = p.pad_track(i, 0).expect("kick");
        p.tracks[kick].volume_db = -7.0;
        let dir = tempfile::tempdir().expect("dir");
        let path = save_track(dir.path(), "Kit", &p, i).expect("save");
        let strips = pad_strips(&path).expect("a drum patch");
        assert_eq!(strips.pads[0].level_db, -7.0);
        p.tracks[kick].volume_db = 0.0;
        crate::instruments::pad_docs::strips_from(&mut p, i, &strips);
        assert_eq!(p.tracks[kick].volume_db, -7.0);
    }
}
