//! The Loop Browser: every loop of the folder and the folders inside it, with its tags. The
//! search and the Instrument and Genre menus narrow the list. Green loops are software
//! instrument loops (they carry their notes), blue ones audio.
use super::row::{Row, TALL};
use super::scan::{LoopEntry, Scan};
use super::Tab;
use crate::apple_loops::LoopTags;
use crate::i18n::{tr, trf};
use egui::Color32;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::TryRecvError;

const AUDIO_COLOR: Color32 = Color32::from_rgb(0x3f, 0x5f, 0xc0);
const INSTRUMENT_COLOR: Color32 = Color32::from_rgb(0x4e, 0xb0, 0x4a);

#[derive(Default)]
pub struct LoopsPane {
    dir: Option<PathBuf>,
    /// The folder `found` is of.
    scanned: Option<PathBuf>,
    scan: Option<Scan>,
    found: Vec<LoopEntry>,
    search: String,
    /// The category and genre chosen; empty: all of them.
    instrument: String,
    genre: String,
}

impl LoopsPane {
    /// Reads the folder again the next time the pane is shown.
    pub fn reset(&mut self) {
        self.dir = None;
        self.scanned = None;
        self.scan = None;
        self.found.clear();
    }

    /// Takes what the walk of the folder has found so far.
    fn collect(&mut self, ui: &egui::Ui) {
        let dir = self.dir.get_or_insert_with(start_dir).clone();
        if self.scanned.as_ref() != Some(&dir) {
            self.found.clear();
            self.scan = Scan::start(dir.clone());
            self.scanned = Some(dir);
        }
        let Some(scan) = &self.scan else { return };
        // A part each frame, so that a large library does not stall one.
        for _ in 0..2_000 {
            match scan.results.try_recv() {
                Ok(entry) => self.found.push(entry),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.scan = None;
                    return;
                }
            }
        }
        ui.ctx().request_repaint();
    }

    fn shows(&self, entry: &LoopEntry) -> bool {
        let tags = entry.tags.as_ref();
        entry_matches(&entry.name, tags, &self.search)
            && (self.instrument.is_empty() || tags.is_some_and(|t| t.category == self.instrument))
            && (self.genre.is_empty() || tags.is_some_and(|t| t.genre == self.genre))
    }

    /// The categories or genres the loops found have.
    fn choices(&self, of: impl Fn(&LoopTags) -> &str) -> BTreeSet<String> {
        self.found
            .iter()
            .filter_map(|e| e.tags.as_ref())
            .map(|t| of(t).to_string())
            .filter(|v| !v.is_empty())
            .collect()
    }
}

/// Whether a file shows for `search`: its name, or any of its Apple Loops tags, matches.
fn entry_matches(name: &str, tags: Option<&LoopTags>, search: &str) -> bool {
    let needle = search.trim().to_lowercase();
    name.to_lowercase().contains(&needle) || tags.is_some_and(|t| t.matches(&needle))
}

/// The second line of a loop: tempo, key, category and beat count.
fn line(tags: &LoopTags) -> String {
    let mut text = tags.summary();
    if let Some(beats) = tags.beats {
        if !text.is_empty() {
            text.push_str(" · ");
        }
        text.push_str(&trf("{} beats", &[&beats]));
    }
    text
}

fn folder_file() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("loop-folder"))
}

/// The remembered folder, else Pro Wave's loops.
fn start_dir() -> PathBuf {
    folder_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|text| PathBuf::from(text.trim()))
        .filter(|d| d.is_dir())
        .or_else(crate::loops::factory_folder)
        .or_else(super::home)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn remember(folder: &Path) {
    let Some(file) = folder_file() else { return };
    let saved = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&file, folder.to_string_lossy().as_bytes()));
    if let Err(e) = saved {
        tracing::warn!("could not save the loop folder: {e}");
    }
}

/// A menu of `choices` with `all` for none of them.
fn menu(ui: &mut egui::Ui, id: &str, chosen: &mut String, all: &str, choices: &BTreeSet<String>) {
    let shown = if chosen.is_empty() {
        all.to_string()
    } else {
        chosen.clone()
    };
    egui::ComboBox::from_id_salt(id)
        .width(super::WIDTH / 2.0 - 16.0)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(chosen, String::new(), all);
            for choice in choices {
                ui.selectable_value(chosen, choice.clone(), choice.as_str());
            }
        });
}

fn header(ui: &mut egui::Ui, v: &mut LoopsPane, gain: &mut f32) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.strong(tr("Loops"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            if ui.button(tr("Choose Folder…")).clicked() {
                if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                    remember(&picked);
                    v.dir = Some(picked);
                }
            }
        });
    });
    let instruments = v.choices(|t| &t.category);
    let genres = v.choices(|t| &t.genre);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        menu(
            ui,
            "loop_instrument",
            &mut v.instrument,
            tr("All Instruments"),
            &instruments,
        );
        menu(ui, "loop_genre", &mut v.genre, tr("All Genres"), &genres);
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
        ui.label(tr("Preview Volume"));
        ui.add(egui::Slider::new(gain, 0.0..=1.0).show_value(false));
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        // A long path must not widen the pane.
        let path = v
            .dir
            .as_ref()
            .map_or_else(String::new, |d| d.display().to_string());
        ui.add(egui::Label::new(egui::RichText::new(path.as_str()).small()).truncate())
            .on_hover_text(path);
    });
}

pub fn show(ui: &mut egui::Ui, s: &mut crate::UiState) {
    let v = &mut s.browser.loops;
    v.collect(ui);
    header(ui, v, &mut s.browser.preview.gain);
    ui.separator();
    let shown: Vec<usize> = (0..v.found.len())
        .filter(|&i| v.shows(&v.found[i]))
        .collect();
    if shown.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.weak(if v.scan.is_some() {
                tr("Looking for loops…")
            } else {
                tr("No loops found")
            });
        });
    }
    let mut add = None;
    let preview = &mut s.browser.preview;
    ui.spacing_mut().item_spacing.y = 1.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, TALL, shown.len(), |ui, range| {
            for &i in &shown[range] {
                let e = &v.found[i];
                let green = e.tags.as_ref().is_some_and(|t| t.midi);
                let below = e.tags.as_ref().map(line).unwrap_or_default();
                let row = Row {
                    name: &e.name,
                    below: &below,
                    right: "",
                    square: Some(if green { INSTRUMENT_COLOR } else { AUDIO_COLOR }),
                    selected: preview.is_on(&e.path),
                    height: TALL,
                }
                .show(ui);
                let row = crate::loops::drag_source(ui, &row, &e.path, green);
                if row.clicked() {
                    preview.toggle(&e.path);
                }
                if row.double_clicked() {
                    add = Some(e.path.clone());
                }
            }
        });
    debug_assert_eq!(s.browser.open, Some(Tab::Loops));
    s.loop_pick = add.or(s.loop_pick.take());
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tags(category: &str, genre: &str) -> Option<LoopTags> {
        Some(LoopTags {
            category: category.into(),
            genre: genre.into(),
            key: "G".into(),
            beats: Some(8),
            ..LoopTags::default()
        })
    }

    fn entry(name: &str, tags: Option<LoopTags>) -> LoopEntry {
        LoopEntry {
            path: PathBuf::from(name),
            name: name.into(),
            tags,
        }
    }

    #[test]
    fn a_file_shows_for_a_search_that_matches_its_name_or_its_tags() {
        let tags = tags("Bass", "Funk");
        assert!(entry_matches("Funky.caf", tags.as_ref(), "funk"));
        assert!(entry_matches("Funky.caf", tags.as_ref(), " BASS "));
        assert!(!entry_matches("Funky.caf", tags.as_ref(), "drums"));
        assert!(
            !entry_matches("Funky.caf", None, "bass"),
            "no tags, no match"
        );
        assert!(entry_matches("Funky.caf", None, ""));
    }

    #[test]
    fn the_instrument_and_genre_menus_narrow_the_list() {
        let mut v = LoopsPane {
            found: vec![
                entry("a.caf", tags("Bass", "Urban")),
                entry("b.caf", tags("Drums", "Urban")),
                entry("c.wav", None),
            ],
            ..LoopsPane::default()
        };
        let shown = |v: &LoopsPane| v.found.iter().filter(|e| v.shows(e)).count();
        assert_eq!(shown(&v), 3);
        assert_eq!(v.choices(|t| &t.category).len(), 2);
        assert_eq!(v.choices(|t| &t.genre).len(), 1);
        v.genre = "Urban".into();
        assert_eq!(shown(&v), 2);
        v.instrument = "Drums".into();
        assert_eq!(shown(&v), 1);
        assert_eq!(line(&tags("Bass", "").unwrap()), "G · Bass · 8 beats");
    }

    #[test]
    fn the_browser_lists_the_factory_loops_and_a_click_previews_one() {
        let dir = tempfile::tempdir().unwrap();
        crate::loops::write_factory_loops(dir.path()).unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Loops);
        s.browser.loops.dir = Some(dir.path().to_path_buf());
        let mut h = crate::ui_test::Harness::new(300.0, 600.0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while (s.browser.loops.found.len() < 6 || s.browser.loops.scan.is_some())
            && std::time::Instant::now() < deadline
        {
            h.frame(vec![], |ui| show(ui, &mut s));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(s.browser.loops.found.len(), 6);
        h.settle(|ui| show(ui, &mut s));
        let green = s
            .browser
            .loops
            .found
            .iter()
            .filter(|e| e.tags.as_ref().is_some_and(|t| t.midi));
        assert_eq!(green.count(), 4);
        // A click on the first row (under the header) previews it.
        let first = s.browser.loops.found[0].path.clone();
        for y in (100..300).step_by(8) {
            if s.browser.preview.is_on(&first) {
                break;
            }
            h.click(egui::pos2(100.0, y as f32), |ui| show(ui, &mut s));
        }
        assert!(s.browser.preview.is_on(&first));
    }
}
