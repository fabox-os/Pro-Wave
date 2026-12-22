//! Logic Pro's user patches: Library > Save… keeps the selected track's channel strip
//! (instrument, effects, sends, fader, pan) under a name, the User Patches column loads it
//! onto a track of the same kind, and Delete removes it. A patch is one JSON file in the
//! `patches` folder of the settings folder; it holds no regions and no audio.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::i18n::{tr, trf};
use crate::model::{Project, Track};

const SUFFIX: &str = "prowavepatch";
/// Larger files are not patches.
const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_PATCHES: usize = 1000;
pub const MAX_NAME: usize = 64;

#[derive(Serialize, Deserialize)]
struct PatchFile {
    track: prowave_project::TrackDoc,
    /// Where each file the track names as `media/…` is.
    #[serde(default)]
    media: BTreeMap<String, PathBuf>,
}

/// The User Patches list and its two windows.
#[derive(Default)]
pub struct UserPatches {
    /// Where the patches are (none: they cannot be saved).
    pub dir: Option<PathBuf>,
    /// The names, sorted; `None` until read.
    names: Option<Vec<String>>,
    /// The name being typed in the Save window.
    pub naming: Option<String>,
    /// The patch the Delete window asks about.
    pub deleting: Option<String>,
}

impl UserPatches {
    /// The patches folder of this computer's settings.
    pub fn standard() -> Self {
        Self {
            dir: crate::recent_files::config_dir().map(|d| d.join("patches")),
            ..Self::default()
        }
    }

    pub fn names(&mut self) -> &[String] {
        let dir = self.dir.as_deref();
        self.names
            .get_or_insert_with(|| dir.map_or_else(Vec::new, list))
    }

    fn file(&self, name: &str) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        (clean_name(name) == name && !name.is_empty()).then(|| dir.join(format!("{name}.{SUFFIX}")))
    }

    /// Saves track `ti` as the patch `name`, over one of that name.
    pub fn save(&mut self, p: &Project, ti: usize, name: &str) -> Result<(), String> {
        let path = self
            .file(name)
            .ok_or_else(|| tr("That name cannot be a file name").to_string())?;
        let track = p.tracks.get(ti).ok_or_else(String::new)?;
        let mut alone = Project::empty();
        let mut copy = track.clone();
        copy.name = name.to_string();
        copy.regions = Vec::new();
        copy.auto = Default::default();
        copy.group = None;
        copy.vca = None;
        alone.tracks = vec![copy];
        let (mut doc, media) = crate::project_io::to_doc(&alone);
        let patch = PatchFile {
            track: doc.tracks.swap_remove(0),
            media: media.into_iter().map(|m| (m.zip_path, m.source)).collect(),
        };
        let json = serde_json::to_vec_pretty(&patch).map_err(|e| e.to_string())?;
        if let Some(dir) = &self.dir {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, json).map_err(|e| e.to_string())?;
        self.names = None;
        Ok(())
    }

    /// The track the patch `name` holds.
    pub fn read(&self, name: &str, ctx: &egui::Context) -> Result<Track, String> {
        let path = self
            .file(name)
            .ok_or_else(|| tr("That name cannot be a file name").to_string())?;
        let mut bytes = Vec::new();
        std::fs::File::open(&path)
            .and_then(|f| f.take(MAX_BYTES).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        let patch: PatchFile = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let (mut doc, _) = crate::project_io::to_doc(&Project::empty());
        doc.tracks = vec![patch.track];
        let folder = self.dir.clone().unwrap_or_default();
        let resolve = |zip: &str| {
            patch
                .media
                .get(zip)
                .cloned()
                .unwrap_or_else(|| folder.join("missing"))
        };
        let (mut p, _) = crate::project_io::from_doc_by(&doc, &resolve, ctx);
        if p.tracks.is_empty() {
            return Err(tr("The patch could not be read").into());
        }
        Ok(p.tracks.swap_remove(0))
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        let path = self
            .file(name)
            .ok_or_else(|| tr("That name cannot be a file name").to_string())?;
        self.names = None;
        std::fs::remove_file(path).map_err(|e| e.to_string())
    }
}

/// `name` without what a file name cannot hold.
pub fn clean_name(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| !c.is_control() && !r#"/\:*?"<>|"#.contains(*c))
        .take(MAX_NAME)
        .collect();
    kept.trim().trim_start_matches('.').to_string()
}

fn list(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == SUFFIX))
        .filter_map(|p| p.file_stem()?.to_str().map(str::to_string))
        .filter(|n| clean_name(n) == *n)
        .take(MAX_PATCHES)
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Gives `track` the channel strip of `from`: what makes its sound, its level and its icon.
/// Its regions, routing, track parameters and place in the project stay.
pub(crate) fn take_sound(track: &mut Track, from: &Track) {
    let kept = std::mem::replace(track, from.clone());
    let sound = track;
    sound.color = kept.color;
    sound.mute = kept.mute;
    sound.solo = kept.solo;
    sound.rec = kept.rec;
    sound.monitor = kept.monitor;
    sound.input = kept.input;
    sound.output = kept.output;
    sound.aux_bus = kept.aux_bus;
    sound.regions = kept.regions;
    sound.params = kept.params;
    sound.auto = kept.auto;
    sound.group = kept.group;
    sound.height = kept.height;
    sound.indent = kept.indent;
    sound.folded = kept.folded;
    sound.vca = kept.vca;
    sound.midi_port = kept.midi_port;
    sound.midi_in_port = kept.midi_in_port;
}

/// The Save and Delete windows. Returns a message for the status line.
pub(crate) fn windows(
    ctx: &egui::Context,
    user: &mut UserPatches,
    p: &Project,
    ti: usize,
) -> Option<String> {
    let mut status = None;
    if let Some(mut name) = user.naming.take() {
        let exists = user.names().contains(&clean_name(&name));
        let mut keep = true;
        let mut save = false;
        egui::Window::new(tr("Save Patch"))
            .id(egui::Id::unique("save_patch"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(tr("Name"));
                let field = ui.text_edit_singleline(&mut name);
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if exists {
                    ui.label(tr("A patch with this name exists. Saving replaces it."));
                }
                ui.horizontal(|ui| {
                    let ok = !clean_name(&name).is_empty();
                    let button = egui::Button::new(tr("Save"));
                    save = ui.add_enabled(ok, button).clicked() || ok && enter;
                    keep = !ui.button(tr("Cancel")).clicked();
                });
            });
        if save {
            let name = clean_name(&name);
            status = Some(match user.save(p, ti, &name) {
                Ok(()) => trf("Patch saved: {}", &[&name]),
                Err(e) => trf("The patch could not be saved: {}", &[&e]),
            });
        } else if keep {
            user.naming = Some(name);
        }
    }
    if let Some(name) = user.deleting.take() {
        let mut keep = true;
        let mut delete = false;
        egui::Window::new(tr("Delete Patch"))
            .id(egui::Id::unique("delete_patch"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(trf("Delete the patch “{}”?", &[&name]));
                ui.horizontal(|ui| {
                    delete = ui.button(tr("Delete")).clicked();
                    keep = !ui.button(tr("Cancel")).clicked();
                });
            });
        if delete {
            if let Err(e) = user.delete(&name) {
                status = Some(trf("The patch could not be deleted: {}", &[&e]));
            }
        } else if keep {
            user.deleting = Some(name);
        }
    }
    status
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn a_patch_is_saved_listed_loaded_onto_a_track_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let mut user = UserPatches {
            dir: Some(dir.path().join("patches")),
            ..UserPatches::default()
        };
        let mut p = Project::empty();
        p.tracks[0].volume_db = -7.0;
        p.tracks[0].pan = 0.25;
        p.tracks[0].inserts = crate::model::inserts_from_names(&["Channel EQ", "Compressor"]);
        p.add_midi_region(0, 1.0, 1.0).unwrap();
        assert!(user.names().is_empty());
        user.save(&p, 0, "My Keys").unwrap();
        assert_eq!(user.names(), ["My Keys"]);

        let patch = user.read("My Keys", &egui::Context::default()).unwrap();
        assert!(patch.regions.is_empty());
        let other = p.add_track(TrackKind::Instrument);
        p.add_midi_region(other, 2.0, 1.0).unwrap();
        take_sound(&mut p.tracks[other], &patch);
        let t = &p.tracks[other];
        assert_eq!(
            (t.name.as_str(), t.volume_db, t.pan),
            ("My Keys", -7.0, 0.25)
        );
        assert_eq!(t.inserts, p.tracks[0].inserts);
        assert_eq!(t.regions.len(), 1, "the track keeps its regions");

        user.delete("My Keys").unwrap();
        assert!(user.names().is_empty());
    }

    #[test]
    fn names_cannot_leave_the_folder_and_broken_files_are_refused() {
        assert_eq!(clean_name("../a/b\\c:d"), "abcd");
        assert_eq!(clean_name("  .hidden "), "hidden");
        assert_eq!(clean_name(&"x".repeat(200)).len(), MAX_NAME);
        let dir = tempfile::tempdir().unwrap();
        let mut user = UserPatches {
            dir: Some(dir.path().to_path_buf()),
            ..UserPatches::default()
        };
        assert!(user.save(&Project::empty(), 0, "../x").is_err());
        std::fs::write(dir.path().join("bad.prowavepatch"), b"not json").unwrap();
        assert_eq!(user.names(), ["bad"]);
        assert!(user.read("bad", &egui::Context::default()).is_err());
        assert!(user.read("../bad", &egui::Context::default()).is_err());
    }
}
