//! View > Customize Toolbar…: which entries the Toolbar under the control bar offers. The
//! choice is kept in `toolbar.txt` with the other preferences, one entry per line.
use crate::i18n::tr;
use crate::menu_features::Feature;
use crate::UiState;

/// Everything the Toolbar can offer, in the groups it shows them in. They are menu entries, so
/// each runs and is greyed out as in its menu.
const CHOICES: &[&[&str]] = &[
    &["Undo", "Redo", "Undo History…"],
    &[
        "New",
        "Rename Track",
        "Delete Track",
        "Create Marker",
        "Capture Recording",
    ],
    &[
        "Cut",
        "Copy",
        "Paste",
        "Split at Playhead",
        "Join",
        "Delete",
    ],
    &["Go to Beginning", "Go to Position…", "Save", "Audio File…"],
    &[
        "Zoom In",
        "Zoom Out",
        "Zoom to Fit",
        "Show Global Tracks",
        "Show Colors",
    ],
];

/// What it offers until it is customized.
const DEFAULT: &[&str] = &[
    "Undo",
    "Redo",
    "New",
    "Create Marker",
    "Capture Recording",
    "Zoom In",
    "Zoom Out",
    "Zoom to Fit",
];

#[derive(Debug)]
pub struct Toolbar {
    items: Vec<&'static str>,
    /// The Customize Toolbar window is open.
    pub(crate) customizing: bool,
}

impl Default for Toolbar {
    fn default() -> Self {
        Self {
            items: DEFAULT.to_vec(),
            customizing: false,
        }
    }
}

impl Toolbar {
    /// The chosen entries, group by group.
    pub(crate) fn groups(&self) -> impl Iterator<Item = Vec<&'static str>> + '_ {
        CHOICES
            .iter()
            .map(|group| {
                group
                    .iter()
                    .copied()
                    .filter(|label| self.has(label))
                    .collect::<Vec<_>>()
            })
            .filter(|group| !group.is_empty())
    }

    fn has(&self, label: &str) -> bool {
        self.items.contains(&label)
    }

    fn set(&mut self, label: &'static str, on: bool) {
        self.items.retain(|l| *l != label);
        if on {
            self.items.push(label);
        }
    }

    fn to_text(&self) -> String {
        self.items.iter().map(|l| format!("{l}\n")).collect()
    }

    /// The Toolbar written in `text`; lines naming nothing it can offer are left out.
    fn from_text(text: &str) -> Self {
        let mut bar = Self {
            items: Vec::new(),
            customizing: false,
        };
        for line in text.lines() {
            if let Some(label) = CHOICES.iter().copied().flatten().find(|l| **l == line) {
                bar.set(label, true);
            }
        }
        bar
    }
}

fn file() -> Option<std::path::PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("toolbar.txt"))
}

/// The Toolbar as it was left.
pub(crate) fn load() -> Toolbar {
    file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map_or_else(Toolbar::default, |t| Toolbar::from_text(&t))
}

fn save(bar: &Toolbar) {
    // Tests run menu entries; they must not change the user's settings.
    if cfg!(test) {
        return;
    }
    let Some(f) = file() else { return };
    let written = f
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&f, bar.to_text()));
    if let Err(e) = written {
        tracing::warn!("cannot save the toolbar to {}: {e}", f.display());
    }
}

/// The entries run here.
const LABELS: &[&str] = &["Customize Toolbar…"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| {
        s.toolbar.customizing = true;
        // Changes are seen as they are made.
        s.show_toolbar = true;
    },
    show: |ctx, _, s| window(ctx, s),
    ..Feature::NONE
};

fn window(ctx: &egui::Context, s: &mut UiState) {
    let bar = &mut s.toolbar;
    if !bar.customizing {
        return;
    }
    let mut open = true;
    let mut done = false;
    let mut changed = false;
    egui::Window::new(tr("Customize Toolbar"))
        .id(egui::Id::unique("customize_toolbar"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    for (i, group) in CHOICES.iter().enumerate() {
                        if i > 0 {
                            ui.separator();
                        }
                        for &label in *group {
                            let mut on = bar.has(label);
                            if ui.checkbox(&mut on, tr(label)).changed() {
                                bar.set(label, on);
                                changed = true;
                            }
                        }
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(tr("Restore Defaults")).clicked() {
                    bar.items = DEFAULT.to_vec();
                    changed = true;
                }
                if ui.button(tr("Done")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    done = true;
                }
            });
        });
    if changed {
        save(bar);
    }
    if done || !open {
        bar.customizing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_is_a_menu_entry_and_the_defaults_are_choices() {
        let entries = crate::menus::all_entries();
        let choices: Vec<&str> = CHOICES.iter().copied().flatten().copied().collect();
        for label in &choices {
            assert!(entries.contains(label), "{label} is not a menu entry");
        }
        assert!(DEFAULT.iter().all(|l| choices.contains(l)));
    }

    #[test]
    fn the_choice_is_read_back_in_the_order_of_the_groups() {
        let mut bar = Toolbar::default();
        bar.set("Undo", false);
        bar.set("Save", true);
        let back = Toolbar::from_text(&bar.to_text());
        let got: Vec<Vec<&str>> = back.groups().collect();
        assert_eq!(got[0], vec!["Redo"]);
        assert_eq!(got[2], vec!["Save"]);
        assert_eq!(
            Toolbar::from_text("Nonsense\nUndo\nUndo\n").items,
            vec!["Undo"]
        );
        assert_eq!(Toolbar::from_text("").groups().count(), 0);
    }
}
