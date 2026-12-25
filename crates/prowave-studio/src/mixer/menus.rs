//! The Automation slot's menu, the missing plug-in's note and the pads' triangle: what else a
//! channel strip of either interface asks of the studio.
use super::MixerView;
use crate::i18n::tr;
use crate::model::{AutoMode, Project, Track};
use crate::native_popup::Item;

/// A line of a strip's Automation menu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AutoPick {
    Mode(AutoMode),
    Trim,
    Show,
}

/// The Automation slot's menu: the modes, Trim and Show Automation.
pub fn automation_items(t: &Track) -> Vec<Item<AutoPick>> {
    let (mode, trim) = (t.auto.mode, t.auto.trim);
    let mut items: Vec<Item<AutoPick>> = AutoMode::ALL
        .into_iter()
        .map(|m| Item::checked(tr(m.label()), m == mode, AutoPick::Mode(m)))
        .collect();
    items.push(Item::Separator);
    items.push(Item::checked(tr("Trim"), trim, AutoPick::Trim));
    items.push(Item::action(tr("Show Automation"), AutoPick::Show));
    items
}

/// Carries out a choice of the Automation menu of track `i`.
pub fn apply_automation(p: &mut Project, v: &mut MixerView, i: usize, pick: AutoPick) {
    let beat = p.position_beats;
    let Some(t) = p.tracks.get_mut(i) else {
        return;
    };
    match pick {
        AutoPick::Mode(mode) => crate::automation::set_mode(t, mode, beat),
        AutoPick::Trim => t.auto.trim = !t.auto.trim,
        AutoPick::Show => v.auto_editor.track = Some(i),
    }
}

/// What the hover text of a slot whose plug-in is not installed says: that, and what the
/// project knows of the plug-in (its manufacturer and format).
pub fn missing_note(plugin: u32) -> String {
    let mut note = tr("Plug-in not found").to_string();
    if let Some(info) = crate::hosted_plugins::info(plugin) {
        let known: Vec<&str> = [info.vendor.as_str(), info.format.name()]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect();
        note.push('\n');
        note.push_str(&known.join(" \u{b7} "));
    }
    note
}

/// Whether the triangle of a Drum Machine's stack is on the strip of track `t`, and whether
/// its pads show.
pub fn pad_triangle(p: &Project, t: usize) -> Option<bool> {
    let track = p.tracks.get(t)?;
    prowave_document::drum_tracks::is_drum_stack(track).then_some(!track.folded)
}

/// The triangle was clicked: the pads' strips show or hide.
pub fn toggle_pads(p: &mut Project, t: usize) {
    if let Some(shown) = pad_triangle(p, t) {
        p.tracks[t].folded = shown;
    }
}
