//! The Step Sequencer's Pattern Browser: built-in patterns, and the patterns and templates
//! saved to the user's library file.
use crate::i18n::tr;
use crate::pattern::{drums, PatternParams, PatternRow};
use crate::project_io::generated::{pattern_from_doc, pattern_to_doc};
use crate::widgets::{TEXT, TEXT_DIM};
use egui::{Rect, Ui, UiBuilder};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The most patterns the library keeps, and the largest file read.
const MAX_ENTRIES: usize = 200;
const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub name: String,
    pub pattern: PatternParams,
}

impl Entry {
    /// A template has rows and settings, but no steps.
    pub fn is_template(&self) -> bool {
        self.pattern
            .rows
            .iter()
            .all(|r| r.steps.iter().all(|&v| v == 0))
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    name: String,
    pattern: prowave_project::PatternDoc,
}

/// The saved patterns, read from the user's config folder the first time they are needed.
#[derive(Default)]
pub(crate) struct Library {
    entries: Option<Vec<Entry>>,
    /// `None`: kept in memory only (tests, or no home folder).
    file: Option<PathBuf>,
}

fn default_file() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(crate::recent_files::config_dir()?.join("pattern-library.json"))
}

fn read(file: &std::path::Path) -> Vec<Entry> {
    let small = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES);
    let Some(text) = small.then(|| std::fs::read_to_string(file).ok()).flatten() else {
        return Vec::new();
    };
    let saved: Vec<Saved> = serde_json::from_str(&text).unwrap_or_default();
    saved
        .into_iter()
        .take(MAX_ENTRIES)
        .map(|s| Entry {
            name: s.name.chars().take(100).collect(),
            pattern: pattern_from_doc(&s.pattern),
        })
        .collect()
}

impl Library {
    #[cfg(test)]
    pub(crate) fn at(file: PathBuf) -> Self {
        Self {
            entries: None,
            file: Some(file),
        }
    }

    pub fn entries(&mut self) -> &[Entry] {
        self.load()
    }

    fn load(&mut self) -> &mut Vec<Entry> {
        let file = &mut self.file;
        self.entries.get_or_insert_with(|| {
            if file.is_none() {
                *file = default_file();
            }
            file.as_deref().map(read).unwrap_or_default()
        })
    }

    /// Saves `pattern` as `name`, in place of one of that name.
    pub fn add(&mut self, name: &str, pattern: PatternParams) -> std::io::Result<()> {
        let entries = self.load();
        entries.retain(|e| e.name != name);
        if entries.len() >= MAX_ENTRIES {
            entries.remove(0);
        }
        entries.push(Entry {
            name: name.into(),
            pattern,
        });
        self.write()
    }

    pub fn remove(&mut self, name: &str) -> std::io::Result<()> {
        self.load().retain(|e| e.name != name);
        self.write()
    }

    /// A name no entry has, from `stem` and a number.
    pub fn free_name(&mut self, stem: &str) -> String {
        let entries = self.load();
        (1..)
            .map(|n| format!("{stem} {n}"))
            .find(|name| entries.iter().all(|e| e.name != *name))
            .unwrap_or_else(|| stem.into())
    }

    fn write(&mut self) -> std::io::Result<()> {
        let (Some(file), Some(entries)) = (&self.file, &self.entries) else {
            return Ok(());
        };
        let saved: Vec<Saved> = entries
            .iter()
            .map(|e| Saved {
                name: e.name.clone(),
                pattern: pattern_to_doc(&e.pattern),
            })
            .collect();
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(file, serde_json::to_string(&saved)?)
    }
}

/// A row of `pitch` with the steps `on`, at the velocity `vel`.
fn row(pitch: u8, on: &[usize], vel: u8) -> PatternRow {
    let mut r = PatternRow::new(pitch);
    for &k in on {
        r.steps[k] = vel;
    }
    r
}

/// The patterns that come with Pro Wave, one bar of sixteenths each.
pub(crate) fn factory() -> Vec<Entry> {
    let drum = |name: &str, rows: Vec<PatternRow>| Entry {
        name: name.into(),
        pattern: PatternParams {
            rows,
            ..PatternParams::drums()
        },
    };
    let line = |name: &str, rows: Vec<PatternRow>| Entry {
        name: name.into(),
        pattern: PatternParams {
            rows,
            ..PatternParams::melodic()
        },
    };
    let eighths = [0, 2, 4, 6, 8, 10, 12, 14];
    vec![
        drum(
            tr("Four on the Floor"),
            vec![
                row(drums::KICK, &[0, 4, 8, 12], 110),
                row(drums::CLAP, &[4, 12], 100),
                row(drums::CLOSED_HAT, &eighths, 70),
                row(drums::OPEN_HAT, &[2, 6, 10, 14], 80),
            ],
        ),
        drum(
            tr("Backbeat"),
            vec![
                row(drums::KICK, &[0, 8, 10], 108),
                row(drums::SNARE, &[4, 12], 104),
                row(drums::CLOSED_HAT, &eighths, 76),
            ],
        ),
        drum(
            tr("Half-Time"),
            vec![
                row(drums::KICK, &[0, 7, 10], 112),
                row(drums::SNARE, &[8], 110),
                row(drums::CLOSED_HAT, &eighths, 68),
                row(drums::RIDE, &[0, 4, 8, 12], 60),
            ],
        ),
        line(
            tr("Rising Arpeggio"),
            vec![
                row(72, &[3, 7, 11, 15], 90),
                row(67, &[2, 6, 10, 14], 80),
                row(64, &[1, 5, 9, 13], 80),
                row(60, &[0, 4, 8, 12], 100),
            ],
        ),
        line(
            tr("Octave Pulse"),
            vec![
                row(48, &[2, 6, 10, 14], 84),
                row(36, &eighths.map(|k| k / 4 * 4), 104),
            ],
        ),
    ]
}

/// The browser's list in `area`; returns the pattern clicked.
pub(crate) fn show(ui: &mut Ui, library: &mut Library, area: Rect) -> Option<PatternParams> {
    let mut chosen = None;
    let mut delete = None;
    let factory = factory();
    let saved = library.entries().to_vec();
    ui.painter_at(area)
        .rect_filled(area, 0.0, egui::Color32::from_gray(0x30));
    ui.scope_builder(UiBuilder::new().max_rect(area.shrink(6.0)), |ui| {
        ui.set_clip_rect(area);
        egui::ScrollArea::vertical()
            .id_salt("pattern_browser")
            .show(ui, |ui| {
                ui.colored_label(TEXT, tr("Factory Patterns"));
                for e in &factory {
                    if ui.selectable_label(false, &e.name).clicked() {
                        chosen = Some(e.pattern.clone());
                    }
                }
                for (title, templates) in [(tr("My Patterns"), false), (tr("My Templates"), true)] {
                    ui.add_space(6.0);
                    ui.colored_label(TEXT, title);
                    for e in saved.iter().filter(|e| e.is_template() == templates) {
                        let resp = ui.selectable_label(false, &e.name);
                        if resp.clicked() {
                            chosen = Some(e.pattern.clone());
                        }
                        crate::widgets::context_menu(&resp, |ui| {
                            if ui.button(tr("Delete")).clicked() {
                                delete = Some(e.name.clone());
                                ui.close();
                            }
                        });
                    }
                }
                if saved.is_empty() {
                    ui.colored_label(TEXT_DIM, tr("Nothing saved yet"));
                }
            });
    });
    if let Some(name) = delete {
        // The list is kept; a file that cannot be written keeps the entry next time.
        let _ = library.remove(&name);
    }
    chosen
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn saved_patterns_come_back_from_the_library_file() {
        let dir = std::env::temp_dir().join(format!("prowave-patterns-{}", std::process::id()));
        let file = dir.join("library.json");
        let mut library = Library::at(file.clone());
        assert!(library.entries().is_empty());
        let mut pattern = PatternParams::drums();
        pattern.rows[0].opts.name = "Boom".into();
        pattern.rows[0].opts.set_gate(0, 40);
        pattern.tidy();
        library.add("One", pattern.clone()).unwrap();
        library.add("Two", pattern.template()).unwrap();
        assert_eq!(library.free_name("One"), "One 1");

        let mut again = Library::at(file.clone());
        let entries = again.entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].pattern, pattern);
        assert!(!entries[0].is_template());
        assert!(entries[1].is_template());
        assert_eq!(entries[1].pattern.rows[0].opts.name, "Boom");
        again.remove("One").unwrap();
        assert_eq!(Library::at(file.clone()).entries().len(), 1);

        std::fs::write(&file, "not json").unwrap();
        assert!(Library::at(file).entries().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn factory_patterns_play() {
        for e in factory() {
            assert!(!e.pattern.notes(4.0).is_empty(), "{}", e.name);
            assert!(!e.is_template(), "{}", e.name);
        }
    }
}
