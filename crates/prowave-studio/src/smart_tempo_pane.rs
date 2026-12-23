//! View > Show Smart Tempo (the Smart Tempo Editor docked, following the selected audio region)
//! and Window > Smart Tempo (the same editor in its window). The editor is
//! [`crate::smart_tempo`]'s.
use crate::editor_pane;
use crate::editor_pane::Pane;
use crate::menu_features::Feature;
pub use crate::model::Project;
use crate::model::Region;
use crate::ViewState;

const LABELS: &[&str] = &["Show Smart Tempo", "Smart Tempo"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &["Show Smart Tempo"],
    enabled: |label, p, s| label != "Smart Tempo" || target(p, s).is_some(),
    checked: |_, _, s| editor_pane::docked(s, Pane::SmartTempo),
    apply: |label, p, s| {
        if label == "Smart Tempo" {
            if let Some((t, r)) = target(p, s) {
                crate::smart_tempo::open_editor(p, s, t, r);
            }
        } else {
            editor_pane::toggle(s, Pane::SmartTempo);
        }
    },
    ..Feature::NONE
};

fn is_audio(r: &Region) -> bool {
    r.audio.is_some()
}

/// The audio region the editor is opened on.
pub fn target(p: &Project, s: &ViewState) -> Option<(usize, usize)> {
    editor_pane::region_for(p, s, is_audio)
}
