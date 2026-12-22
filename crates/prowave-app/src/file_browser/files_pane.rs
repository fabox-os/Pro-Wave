//! All Files (Logic: the All Files browser): walks the disk like the Finder. It lists folders,
//! audio, MIDI files, movies, patches and projects, sorted by name, date, size or kind. A
//! click prelistens audio, a double-click opens a folder or adds a file, and files can be
//! dragged onto the Tracks area.
use super::row::{Row, PLAIN};
use super::scan::{self, Entry, Sort};
use super::{other_kind, Other};
use crate::i18n::tr;
use std::path::{Path, PathBuf};

/// Folders kept for Back.
const MAX_HISTORY: usize = 100;

#[derive(Default)]
pub struct FilesPane {
    dir: Option<PathBuf>,
    /// The folder and order `entries` are of.
    listed: Option<(PathBuf, Sort)>,
    entries: Vec<Entry>,
    history: Vec<PathBuf>,
    search: String,
    sort: Sort,
}

impl FilesPane {
    /// Reads the folder again the next time the pane is shown.
    pub fn reset(&mut self) {
        self.listed = None;
    }

    fn go(&mut self, to: PathBuf) {
        if let Some(from) = self.dir.replace(to) {
            if self.history.len() >= MAX_HISTORY {
                self.history.remove(0);
            }
            self.history.push(from);
        }
        self.search.clear();
    }

    fn back(&mut self) {
        if let Some(to) = self.history.pop() {
            self.dir = Some(to);
            self.search.clear();
        }
    }
}

/// The top of the disk the home folder is on.
fn computer() -> PathBuf {
    super::home()
        .as_deref()
        .and_then(|h| h.ancestors().last())
        .map_or_else(|| PathBuf::from("/"), Path::to_path_buf)
}

fn wanted(path: &Path) -> bool {
    crate::import::is_audio_path(path)
        || crate::midi_file::is_midi_path(path)
        || other_kind(path).is_some()
}

/// What kind of file, as the list says it.
fn kind(e: &Entry) -> &'static str {
    if e.folder {
        tr("Folder")
    } else if crate::midi_file::is_midi_path(&e.path) {
        tr("MIDI")
    } else {
        match other_kind(&e.path) {
            Some(Other::Movie) => tr("Movie"),
            Some(Other::Patch) => tr("Patch"),
            Some(Other::Project) => tr("Project"),
            None => tr("Audio"),
        }
    }
}

/// A size as the Finder writes it (1 KB = 1000 bytes).
fn size_text(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{} KB", bytes / 1_000),
        1_000_000..1_000_000_000 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

fn sort_name(sort: Sort) -> &'static str {
    match sort {
        Sort::Name => tr("Name"),
        Sort::Date => tr("Date Modified"),
        Sort::Size => tr("Size"),
        Sort::Kind => tr("Kind"),
    }
}

fn header(ui: &mut egui::Ui, v: &mut FilesPane, gain: &mut f32) {
    let dir = v.dir.clone().unwrap_or_default();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.strong(tr("All Files"));
    });
    // Two rows, so that long translations do not wrap unevenly.
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        if ui
            .add_enabled(!v.history.is_empty(), egui::Button::new(tr("Back")))
            .clicked()
        {
            v.back();
        }
        if ui
            .add_enabled(
                dir.parent().is_some(),
                egui::Button::new(tr("Enclosing Folder")),
            )
            .clicked()
        {
            if let Some(parent) = dir.parent() {
                v.go(parent.to_path_buf());
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        if ui.button(tr("Home")).clicked() {
            if let Some(home) = super::home() {
                v.go(home);
            }
        }
        if ui.button(tr("Computer")).clicked() {
            v.go(computer());
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut v.search)
                .hint_text(tr("Search"))
                .desired_width(super::WIDTH - 24.0),
        );
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(tr("Sort by"));
        egui::ComboBox::from_id_salt("files_sort")
            .selected_text(sort_name(v.sort))
            .show_ui(ui, |ui| {
                for sort in Sort::ALL {
                    ui.selectable_value(&mut v.sort, sort, sort_name(sort));
                }
            });
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(tr("Preview Volume"));
        ui.add(egui::Slider::new(gain, 0.0..=1.0).show_value(false));
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        // A long path must not widen the pane.
        let path = dir.display().to_string();
        ui.add(egui::Label::new(egui::RichText::new(path.as_str()).small()).truncate())
            .on_hover_text(path);
    });
}

pub fn show(ui: &mut egui::Ui, s: &mut crate::UiState) {
    let v = &mut s.browser.files;
    let dir = v
        .dir
        .get_or_insert_with(|| super::home().unwrap_or_else(|| PathBuf::from(".")))
        .clone();
    if v.listed.as_ref().is_none_or(|(d, _)| *d != dir) {
        v.entries = scan::list(&dir, wanted);
        scan::order(&mut v.entries, v.sort);
        v.listed = Some((dir, v.sort));
    } else if v.listed.as_ref().is_some_and(|(_, sort)| *sort != v.sort) {
        scan::order(&mut v.entries, v.sort);
        v.listed = Some((dir, v.sort));
    }
    header(ui, v, &mut s.browser.preview.gain);
    ui.separator();
    let needle = v.search.trim().to_lowercase();
    let shown: Vec<usize> = (0..v.entries.len())
        .filter(|&i| v.entries[i].name.to_lowercase().contains(&needle))
        .collect();
    let preview = &mut s.browser.preview;
    let (mut enter, mut add, mut add_loop) = (None, None, None);
    ui.spacing_mut().item_spacing.y = 1.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, PLAIN, shown.len(), |ui, range| {
            for &i in &shown[range] {
                let e = &v.entries[i];
                let name = if e.folder {
                    format!("▸ {}", e.name)
                } else {
                    e.name.clone()
                };
                let right = if e.folder {
                    String::new()
                } else {
                    format!("{} · {}", kind(e), size_text(e.size))
                };
                let audio = !e.folder
                    && crate::import::is_audio_path(&e.path)
                    && other_kind(&e.path).is_none();
                let mut row = Row {
                    name: &name,
                    below: "",
                    right: &right,
                    square: None,
                    selected: preview.is_on(&e.path),
                    height: PLAIN,
                }
                .show(ui);
                if !e.folder {
                    row = crate::loops::drag_source(ui, &row, &e.path, false);
                }
                if row.clicked() && audio {
                    preview.toggle(&e.path);
                }
                if e.folder && (row.double_clicked() || row.clicked()) {
                    enter = Some(e.path.clone());
                } else if row.double_clicked() {
                    // An Apple Loop is matched to the project, as from the Loop Browser.
                    if audio && crate::apple_loops::read_file(&e.path).is_some() {
                        add_loop = Some(e.path.clone());
                    } else {
                        add = Some(e.path.clone());
                    }
                }
            }
        });
    if let Some(to) = enter {
        v.go(to);
    }
    if add.is_some() {
        preview.stop();
    }
    s.open_paths.extend(add);
    s.loop_pick = add_loop.or(s.loop_pick.take());
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn all_files_lists_what_can_be_added_and_says_its_kind() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["b.wav", "song.mid", "notes.txt", "clip.mov", ".hidden.wav"] {
            std::fs::write(dir.path().join(f), b"1234").unwrap();
        }
        std::fs::create_dir(dir.path().join("Drums")).unwrap();
        let mut entries = scan::list(dir.path(), wanted);
        scan::order(&mut entries, Sort::Name);
        let kinds: Vec<_> = entries.iter().map(|e| (e.name.as_str(), kind(e))).collect();
        assert_eq!(
            kinds,
            [
                ("Drums", "Folder"),
                ("b.wav", "Audio"),
                ("clip.mov", "Movie"),
                ("song.mid", "MIDI"),
            ]
        );
        assert_eq!(entries[1].size, 4);
    }

    #[test]
    fn back_returns_to_the_folder_before() {
        let mut v = FilesPane::default();
        v.go(PathBuf::from("/a"));
        v.go(PathBuf::from("/a/b"));
        v.go(PathBuf::from("/c"));
        v.back();
        assert_eq!(v.dir.as_deref(), Some(Path::new("/a/b")));
        v.back();
        v.back();
        assert_eq!(v.dir.as_deref(), Some(Path::new("/a")));
    }

    #[test]
    fn sizes_read_like_the_finder() {
        assert_eq!(size_text(999), "999 B");
        assert_eq!(size_text(12_300), "12 KB");
        assert_eq!(size_text(4_500_000), "4.5 MB");
        assert_eq!(size_text(2_000_000_000), "2.0 GB");
    }

    #[test]
    fn the_pane_draws_a_folder_and_a_click_previews_a_sound() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("hit.wav"), b"RIFF").unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(super::super::Tab::Files);
        s.browser.files.dir = Some(dir.path().to_path_buf());
        let mut h = crate::ui_test::Harness::new(300.0, 500.0);
        h.settle(|ui| show(ui, &mut s));
        let path = dir.path().join("hit.wav");
        for y in (100..300).step_by(6) {
            if s.browser.preview.is_on(&path) {
                break;
            }
            h.click(egui::pos2(60.0, y as f32), |ui| show(ui, &mut s));
        }
        assert!(s.browser.preview.is_on(&path));
    }
}
