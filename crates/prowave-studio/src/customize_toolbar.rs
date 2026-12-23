//! View > Customize Toolbar…: which entries the Toolbar under the control bar offers. The
//! choice is kept in `toolbar.txt` with the other preferences, one entry per line.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;

/// Everything the Toolbar can offer, in the groups it shows them in. They are menu entries, so
/// each runs and is greyed out as in its menu.
pub const CHOICES: &[&[&str]] = &[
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
pub const DEFAULT: &[&str] = &[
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
    pub items: Vec<&'static str>,
    /// The Customize Toolbar window is open.
    pub customizing: bool,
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
    pub fn groups(&self) -> impl Iterator<Item = Vec<&'static str>> + '_ {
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

    pub fn has(&self, label: &str) -> bool {
        self.items.contains(&label)
    }

    pub fn set(&mut self, label: &'static str, on: bool) {
        self.items.retain(|l| *l != label);
        if on {
            self.items.push(label);
        }
    }

    pub fn to_text(&self) -> String {
        self.items.iter().map(|l| format!("{l}\n")).collect()
    }

    /// The Toolbar written in `text`; lines naming nothing it can offer are left out.
    pub fn from_text(text: &str) -> Self {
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

/// The entries run here.
const LABELS: &[&str] = &["Customize Toolbar…"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| {
        s.toolbar.customizing = true;
        // Changes are seen as they are made.
        s.show_toolbar = true;
    },
    window: Some(WindowId::CustomizeToolbar),
    ..Feature::NONE
};
