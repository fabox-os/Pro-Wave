//! The menus of the menu bar and their entries.
use super::*;

pub const FILE: &[&str] = &[
    "New…",
    "New from Template…",
    "Open…",
    "Open Recent",
    "-",
    "Close",
    "Close Project",
    "Save",
    "Save As…",
    "Save A Copy As…",
    "Save as Template…",
    "Project Signature…",
    "Revert to",
    "-",
    "Alternatives",
    "Project Management",
    "Project Settings",
    "-",
    "Page Setup…",
    "Print",
    "-",
    "Movie",
    "-",
    "Import",
    "Export",
    "Bounce",
    "Share",
    "-",
    "Show in File Manager",
    "Open in Sound Library Manager",
    "-",
    "Project Alternatives…",
];

/// Mix > Create Automation and View > Create Track Automation open the same entries.
pub(super) const BORDER_POINTS: &[&str] = &[
    "Create 1 Automation Point at Region Borders",
    "Create 2 Automation Points at Region Borders",
];

/// Entries that open a submenu (▸), as in Logic, and what is in each. "Open Recent" is filled
/// with the remembered projects instead.
pub const SUBMENUS: &[(&str, &[&str])] = &[
    ("Create Automation", BORDER_POINTS),
    ("Create Track Automation", BORDER_POINTS),
    (
        "Convert Automation",
        &[
            "Convert Visible Track Automation to Region Automation",
            "Convert Visible Region Automation to Track Automation",
            "Convert All Track Automation to Region Automation",
            "Convert All Region Automation to Track Automation",
        ],
    ),
    ("Revert to", &["Revert to Saved"]),
    (
        "Alternatives",
        &[
            "New Alternative…",
            "Rename Alternative…",
            "Delete Alternative",
        ],
    ),
    (
        "Project Management",
        &["Clean Up…", "Consolidate…", "Rename Project…"],
    ),
    (
        "Project Settings",
        &[
            "General…",
            "Synchronization…",
            "Metronome…",
            "Recording…",
            "Tuning…",
            "Audio…",
            "MIDI…",
        ],
    ),
    (
        "Movie",
        &[
            "Open Movie…",
            "Remove Movie",
            "Import Audio from Movie",
            "Export Audio to Movie…",
            "Detect Cuts",
        ],
    ),
    (
        "Import",
        &[
            "Audio File…",
            "Paint Image to Audio…",
            "MIDI File…",
            "MusicXML Score…",
            "Guitar Pro…",
            "Hydrogen Song…",
            "REX Loop…",
            "LogicX Project (Preview)…",
            "Other Projects…",
        ],
    ),
    (
        "Export",
        &[
            "Selection as MIDI File…",
            "Track as Audio File…",
            "All Tracks as Audio Files…",
            "Score as MusicXML…",
            "Project as ADM BWF…",
            "Project as AAF File…",
        ],
    ),
    (
        "Bounce",
        &[
            "Project or Section…",
            "Regions in Place…",
            "Tracks in Place…",
        ],
    ),
    ("Share", &["Song to File…", "Song to Mobile Device…"]),
    ("Language", LANGUAGE),
    (
        "Space Designer",
        &[
            "Show",
            "Mastering Glue - Small Room",
            "Mastering Plate - Vocal Sheen",
            "Mastering Wide Hall",
        ],
    ),
];

/// What is in the submenu opened by `label`, if it opens one.
pub fn submenu(label: &str) -> Option<&'static [&'static str]> {
    SUBMENUS
        .iter()
        .find(|(title, _)| *title == label)
        .map(|(_, items)| *items)
}

pub(super) const EDIT: &[&str] = &[
    "Undo",
    "Redo",
    "Undo History…",
    "Delete Undo History",
    "-",
    "Cut",
    "Copy",
    "Paste",
    "Paste Replace",
    "Delete",
    "-",
    "Select All",
    "Deselect All",
    "Select Similar Regions",
    "Select Equal Regions",
    "Select Same Colored Regions",
    "-",
    "Split at Playhead",
    "Join",
    "Bounce and Join",
    "-",
    "Shuffle Left within Selection",
    "Shuffle Right within Selection",
];

pub const TRACK: &[&str] = &[
    "New",
    "New Aux Track",
    "New VCA Track",
    "New External MIDI Track",
    "New Pattern Region",
    "New Drummer Region",
    "MIDI FX…",
    "Rename Track",
    "Delete Track",
    "-",
    "Create Track Stack…",
    "Release Track Stack",
    "Show Master Track",
    "Show Tempo Track",
    "Show Chord Track",
    "Show Marker Track",
    "Show Signature Track",
    "Show Arrangement Track",
    "Show Movie Track",
    "-",
    "Assign Track Color…",
    "Assign Track Icon…",
    "Configure Track Header…",
];

pub(super) const NAVIGATE: &[&str] = &[
    "Go to Beginning",
    "Go to End",
    "Go to Position…",
    "-",
    "Go to Left Locator",
    "Go to Right Locator",
    "Move Locators Forward by Cycle Length",
    "Move Locators Backward by Cycle Length",
    "-",
    "Go to Next Marker",
    "Go to Previous Marker",
    "Create Marker",
    "Delete Marker",
    "-",
    "Go to Next Region",
    "Go to Previous Region",
    "-",
    "Zoom to Fit",
    "Zoom In",
    "Zoom Out",
];

pub(super) const RECORD: &[&str] = &[
    "Record",
    "Record / Record Repeat",
    "Record Toggle",
    "Record Enable",
    "-",
    "Capture Recording",
    "MPE Input",
    "Autopunch",
    "-",
    "New Take",
    "Delete Take",
    "Bounce In Place",
    "-",
    "Record Project Settings",
    "Project Settings",
];

/// Logic Pro 11's View menu.
pub(super) const VIEW: &[&str] = &[
    "Hide All Automation",
    "Show Automation",
    "Create Track Automation",
    "Convert Automation",
    "-",
    "Show Region Automation",
    "Show Track Automation",
    "-",
    "Show Advanced Tools",
    "Show Smart Controls",
    "-",
    "Show Piano Roll",
    "Show Audio Editor",
    "Show Score Editor",
    "Show Step Sequencer",
    "Show Session Player",
    "Show Flex Editor",
    "-",
    "Show Mixer",
    "Show Library",
    "Show List Editors",
    "Show Quick Help",
    "Show Inspector",
    "Show Performers",
    "Show Project Notes",
    "Show Movie",
    "Show Media Browser",
    "Show Live Loops",
    "-",
    "Color Regions by Track Color",
    "Show Toolbar",
    "Customize Toolbar…",
    "-",
    "Show Track Header",
    "Show Ruler",
    "Show Global Tracks",
    "Show Colors",
    "Show Markers",
    "Show Grid",
    "Show Smart Tempo",
    "-",
    "Bigger Interface",
    "Smaller Interface",
    "Actual Interface Size",
    "-",
    "Enter Full Screen",
];

pub(super) const WINDOW: &[&str] = &[
    "Minimize",
    "Zoom",
    "-",
    "Score Editor",
    "Step Sequencer",
    "Step Editor",
    "Smart Tempo",
    "Piano Roll",
    "Audio Editor",
    "Mixer",
    "Show Musical Typing",
    "Plugin Manager",
    "Lantern",
    "Tidegauge",
    "Chartroom",
    "Skimmer",
    "Aria",
    "Onyx Drum Vault",
    "Ripplegrid",
    "Video",
    "Project Audio",
    "-",
    "Bring All to Front",
];

pub const HELP: &[&str] = &[
    "Quick Help",
    "Logic-style Key Commands…",
    "Allow Control by Other Programs",
    "Web Remote…",
    "-",
    "Language",
    "-",
    "Check for Updates…",
    "Check for Updates Automatically",
    "-",
    "About Pro Wave",
];

/// The menus in bar order, used by the in-window bar and the macOS menu bar.
pub const MENUS: [(&str, &[&str]); 9] = [
    ("File", FILE),
    ("Edit", EDIT),
    ("Track", TRACK),
    ("Navigate", NAVIGATE),
    ("Record", RECORD),
    ("Mix", MIX),
    ("View", VIEW),
    ("Window", WINDOW),
    ("Help", HELP),
];

/// Entries that can show a check mark (see [`checked`]).
pub const CHECKABLE: &[&str] = &[
    "Show Tempo Track",
    "Show Marker Track",
    "Show Signature Track",
    "Show Master Track",
    "Show Piano Roll",
    "Show Mixer",
    "Show Library",
    "Show Inspector",
    "Show List Editors",
    "Show Quick Help",
    "Show Project Notes",
    "Show Media Browser",
    "Check for Updates Automatically",
    "Allow Control by Other Programs",
    "Show Toolbar",
    "Show Colors",
];

/// Whether `label` shows a check mark when it is on: [`CHECKABLE`] and the Language entries.
pub fn is_checkable(label: &str) -> bool {
    CHECKABLE.contains(&label)
        || menu_features::is_checkable(label)
        || Lang::from_native_name(label).is_some()
}
