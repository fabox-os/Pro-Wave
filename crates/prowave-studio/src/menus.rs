//! Top menu bar with the same menus and entries as Logic Pro. Each entry is drawn like a macOS
//! menu item: check-mark column, title, key command on the right; entries that do not apply
//! now, or are not implemented yet, are greyed out (see [`enabled`]). Option-clicking the Smart
//! Controls button in the control bar switches the bar and its menus between the dark look and the light (white) macOS look (`ViewState::light_menus`).
use crate::file_commands::FileCmd;
use crate::i18n;
use crate::i18n::Lang;
use crate::menu_features;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::project_settings::SettingsTab;
use crate::track_dialogs;
use crate::undo::UndoCmd;
pub use crate::Bottom;

use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use language::LANGUAGE;

mod apply;
pub use apply::apply;

mod tables;
pub use tables::{is_checkable, submenu, CHECKABLE, FILE, HELP, MENUS, SUBMENUS, TRACK};

pub mod language;

pub mod mix;
use mix::MIX;

/// Whether track `t` has a Space Designer or has room for one.
fn space_designer_room(t: &crate::model::Track) -> bool {
    t.kind != TrackKind::Vca
        && (t.inserts.len() < prowave_engine::MAX_INSERTS
            || t.inserts
                .iter()
                .any(|i| i.kind == prowave_engine::FxKind::Reverb))
}

/// Whether the master bus has a Space Designer or room for one.
fn master_has_room(p: &Project) -> bool {
    p.master_inserts.len() < prowave_engine::MAX_INSERTS
        || p.master_inserts
            .iter()
            .any(|i| i.kind == prowave_engine::FxKind::Reverb)
}

/// Opens the Space Designer in `inserts` (adding one when there is none) as the effect window of
/// strip `strip`, set to mastering preset `preset` if given.
fn show_space_designer(
    inserts: &mut Vec<crate::model::Insert>,
    s: &mut crate::ViewState,
    strip: usize,
    preset: Option<usize>,
) {
    use prowave_engine::FxKind;
    let slot = inserts
        .iter()
        .position(|i| i.kind == FxKind::Reverb)
        .or_else(|| {
            (inserts.len() < prowave_engine::MAX_INSERTS).then(|| {
                inserts.push(crate::model::Insert::new(FxKind::Reverb));
                inserts.len() - 1
            })
        });
    if let Some(slot) = slot {
        if let Some(i) = preset {
            inserts[slot].params = crate::space_designer_ui::mastering_preset(i);
        }
        s.mixer.fx_window = Some((strip, slot));
    }
}

/// Whether `label` can be chosen now. Entries that are not implemented yet are greyed out,
/// so a click never silently does nothing; others are greyed while there is nothing to act on.
pub fn enabled(label: &str, p: &Project, s: &crate::ViewState) -> bool {
    if let Some(f) = menu_features::of(label) {
        return (f.enabled)(label, p, s);
    }
    if FileCmd::from_menu(label).is_some() || is_checkable(label) && !CHECKABLE.contains(&label) {
        return true;
    }
    if SettingsTab::from_menu(label).is_some() {
        return true;
    }
    if let Some(on) = crate::note_select::menu_enabled(label, s) {
        return on;
    }
    match label {
        "Undo" => s.can_undo,
        "Redo" => s.can_redo,
        "Delete Undo History" => s.can_undo || s.can_redo,
        "Delete" | "Copy" | "Cut" => {
            s.tracks.selected.is_some() || crate::waterline::has_material(p, &s.tracks)
        }
        "Deselect All" => s.tracks.selected.is_some(),
        "Rename Track" | "Assign Track Color…" | "Assign Track Icon…" => {
            p.tracks.get(p.selected_track).is_some()
        }
        "Configure Track Header…" | "Show Master Track" => true,
        // Mix > Edit Groups…: with no group yet it still opens, to make the first one.
        "Edit Groups…" => true,
        "Show Musical Typing" => true,
        "Plugin Manager" | "Lantern" | "Onyx Drum Vault" | "Ripplegrid" | "Capstone…"
        | "Tidegauge" | "Chartroom" | "Skimmer" => true,
        // Space Designer on the selected track; mastering presets on Stereo Out (the master bus).
        "Show" => p
            .tracks
            .get(p.selected_track)
            .is_some_and(space_designer_room),
        "Mastering Glue - Small Room" | "Mastering Plate - Vocal Sheen" | "Mastering Wide Hall" => {
            master_has_room(p)
        }
        "Paste" => crate::region_edit::can_paste(p, &s.region_clip),
        "Paste Replace" => crate::region_edit::can_paste(p, &s.region_clip),
        "Select All" => p.tracks.iter().any(|t| !t.regions.is_empty()),
        "Color Regions by Track Color" => crate::tinge::can_reset(p, s),
        "Show Colors" => true,
        "Move Locators Forward by Cycle Length" => p.cycle_end > p.cycle_start,
        "Move Locators Backward by Cycle Length" => crate::whirlpool::can_move_back(p),
        "Show Flex Editor" => crate::crest::can_open(p, s),
        "Join" => crate::region_edit::can_join(p, &s.tracks),
        "Split at Playhead" => {
            crate::region_edit::can_split(p, &s.tracks) || crate::waterline::can_split(p, &s.tracks)
        }
        "Shuffle Left within Selection" | "Shuffle Right within Selection" => {
            crate::undertow::can_shuffle(p, &s.tracks)
        }
        // Mix > Show Automation: the Automation editor on the selected track.
        "Show Automation" => p.tracks.get(p.selected_track).is_some(),
        // Mix > Delete Automation: the lane the editor shows must have points.
        "Delete Automation" => p
            .tracks
            .get(p.selected_track)
            .is_some_and(|t| t.auto.has_lane()),
        // Record > Record / Record Repeat.
        "Record / Record Repeat" => true,
        // File > Export > Score as MusicXML…: something must have notes.
        "Score as MusicXML…" => p
            .tracks
            .iter()
            .any(|t| t.regions.iter().any(|r| !r.notes.is_empty())),
        // Edit > Undo History…: the history window (empty until the first edit).
        "Undo History…" => true,
        // File > Import > Audio File…: any audio file the engine can read.
        "Audio File…" | "Paint Image to Audio…" => true,
        // File > Import > Other Projects…: imports a GarageBand bundle's audio.
        "Other Projects…" => true,
        // File > Import > MusicXML / Guitar Pro / Hydrogen Song: any file the readers accept.
        "MusicXML Score…"
        | "Guitar Pro…"
        | "Hydrogen Song…"
        | "REX Loop…"
        | "LogicX Project (Preview)…" => true,
        // Record menu: the same controls as the control bar's record button and a header's R
        // button, plus Project Settings > Recording.
        "Record Toggle" => true,
        "Record Enable" => p.tracks.get(p.selected_track).is_some(),
        "Record Project Settings" => true,
        // File > Show in File Manager: a project that has been saved is on disk.
        "Show in File Manager" => s.has_path,
        "Delete Track" => p.tracks.len() > 1,
        // A stack needs two or more selected tracks to put into it.
        "Create Track Stack…" => s.tracks.selected_tracks(p).len() >= 2,
        "Release Track Stack" => p
            .tracks
            .get(p.selected_track)
            .is_some_and(|t| t.kind == TrackKind::Folder),
        "Go to Next Marker" => p.next_marker(p.position_beats).is_some(),
        "Go to Previous Marker" => p.previous_marker(p.position_beats).is_some(),
        "Delete Marker" => p.marker_at(p.position_beats).is_some(),
        // Pattern and Drummer regions go on a track that plays MIDI.
        "New Pattern Region" | "New Drummer Region" => p
            .tracks
            .get(p.selected_track)
            .is_some_and(|t| t.kind.has_regions() && t.kind != TrackKind::Audio),
        "Go to Next Region" | "Go to Previous Region" => {
            p.tracks.iter().any(|t| !t.regions.is_empty())
        }
        "New from Template…"
        | "New"
        | "New Aux Track"
        | "New VCA Track"
        | "New External MIDI Track"
        | "Go to Beginning"
        | "Go to End"
        | "Go to Left Locator"
        | "Go to Right Locator"
        | "Zoom to Fit"
        | "Zoom In"
        | "Zoom Out"
        | "Record"
        | "Capture Recording"
        | "Quick Help"
        | "Logic-style Key Commands…"
        | "Show Quick Help"
        | "Show Toolbar"
        | "Show Project Notes"
        | "Show Media Browser"
        | "Show Piano Roll"
        | "Show Mixer"
        | "Show Library"
        | "Show Inspector"
        | "Show List Editors"
        | "Check for Updates…"
        | "Check for Updates Automatically"
        | "Allow Control by Other Programs"
        | "Show Tempo Track"
        | "Show Marker Track"
        | "Show Signature Track"
        | "MIDI File…"
        | "MIDI FX…"
        | "Selection as MIDI File…"
        | "Create Marker"
        | "Piano Roll"
        | "Bigger Interface"
        | "Smaller Interface"
        | "Actual Interface Size" => true,
        _ => false,
    }
}

/// Start of every region, in beats, sorted (for Go to Next / Previous Region).
fn region_starts(p: &Project) -> Vec<f64> {
    let mut starts: Vec<f64> = p
        .tracks
        .iter()
        .flat_map(|t| t.regions.iter())
        .map(|r| p.region_start_beats(r))
        .collect();
    starts.sort_by(f64::total_cmp);
    starts
}

/// Whether `label` shows a check mark (what it shows is visible).
pub fn checked(label: &str, p: &Project, s: &crate::ViewState) -> bool {
    if let Some(f) = menu_features::of(label) {
        return (f.checked)(label, p, s);
    }
    match label {
        "Show Piano Roll" => s.bottom == Bottom::PianoRoll,
        "Show Mixer" => s.show_mixer && s.bottom == Bottom::Mixer,
        "Show Library" => s.show_library,
        "Show Inspector" => s.show_inspector,
        "Show List Editors" => s.show_lists,
        "Show Quick Help" => s.show_quick_help,
        "Show Toolbar" => s.show_toolbar,
        "Show Project Notes" => s.show_notes,
        "Show Media Browser" => s.browser.open == Some(crate::file_browser::Tab::Files),
        "Check for Updates Automatically" => s.update_auto,
        "Allow Control by Other Programs" => s.control_on,
        "Show Tempo Track" => s.tracks.show_tempo,
        "Show Marker Track" => s.tracks.show_markers,
        "Show Signature Track" => s.tracks.show_signatures,
        "Show Master Track" => p.show_master_track,
        _ if Lang::from_native_name(label).is_some() => {
            Lang::from_native_name(label) == Some(i18n::current())
        }
        "Show Colors" => s.show_colors,
        _ => false,
    }
}

/// Logic's default key commands for some entries; `keys/defaults.rs` has the others.
pub fn shortcut(label: &str) -> Option<Shortcut> {
    if let Some(cmd) = FileCmd::from_menu(label) {
        return cmd.shortcut();
    }
    match label {
        "Undo" => return Some(Shortcut::new(Modifiers::COMMAND, Key::Z)),
        "Redo" => return Some(Shortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)),
        "Delete" => return Some(Shortcut::new(Modifiers::NONE, Key::Delete)),
        _ => {}
    }
    let interface_key = match label {
        "Bigger Interface" => Some(Key::Equals),
        "Smaller Interface" => Some(Key::Minus),
        "Actual Interface Size" => Some(Key::Num0),
        _ => None,
    };
    if let Some(key) = interface_key {
        return Some(Shortcut::new(Modifiers::COMMAND, key));
    }
    let key = match label {
        "Show Library" => Key::Y,
        "Show Inspector" => Key::I,
        "Show List Editors" => Key::D,
        "Show Mixer" => Key::X,
        // Logic's key command for Musical Typing.
        "Show Musical Typing" => {
            return Some(Shortcut::new(Modifiers::COMMAND, Key::K));
        }
        "Chartroom" => return Some(Shortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::P)),
        _ => return None,
    };
    Some(Shortcut::new(Modifiers::NONE, key))
}

/// How a remembered project is listed: "Night Drive  (Music)", so equal names in different
/// folders can be told apart.
pub fn recent_label(path: &std::path::Path) -> String {
    let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("?");
    match path.parent().and_then(|d| d.file_name()?.to_str()) {
        Some(folder) => format!("{name}  ({folder})"),
        None => name.to_string(),
    }
}

/// Every entry that runs something, submenus included (not separators or submenu titles).
pub fn all_entries() -> Vec<&'static str> {
    let mut out = Vec::new();
    for (_, items) in MENUS {
        for &it in items {
            match submenu(it) {
                Some(children) => out.extend_from_slice(children),
                None => out.push(it),
            }
        }
    }
    out.retain(|it| *it != "-" && *it != "Open Recent");
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
