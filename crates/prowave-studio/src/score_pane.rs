//! View > Show Score Editor (docked) and Window > Score Editor (its own window): the notation
//! of the selected MIDI region, drawn by [`crate::score`].
use crate::editor_pane;
use crate::editor_pane::Pane;
use crate::i18n::tr;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::model::{Project, TrackKind};
use crate::ViewState;

/// The MIDI region the docked pane and the window show, or why there is none, in the current
/// language.
pub fn region(p: &Project, s: &ViewState) -> Result<(usize, usize), &'static str> {
    let found = editor_pane::region_for(p, s, |r| r.audio.is_none() && r.folder.is_none())
        .filter(|&(t, _)| p.tracks[t].kind != TrackKind::Audio);
    let Some((t, r)) = found else {
        return Err(tr("Select a MIDI region to see its score."));
    };
    if p.tracks[t].regions[r].generated.is_some() {
        return Err(tr("This region is made by the Step Sequencer or a Session Player: convert it to a MIDI region to see its score."));
    }
    Ok((t, r))
}

const LABELS: &[&str] = &["Show Score Editor", "Score Editor"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &["Show Score Editor"],
    checked: |_, _, s| editor_pane::docked(s, Pane::Score),
    apply: |label, _, s| {
        if label == "Score Editor" {
            editor_pane::open_window(s, Pane::Score);
        } else {
            editor_pane::toggle(s, Pane::Score);
        }
    },
    // Logic's key command for the Score Editor.
    shortcut: |label| {
        (label == "Show Score Editor").then_some(Shortcut::new(Modifiers::NONE, Key::N))
    },
    window: Some(WindowId::Score),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
