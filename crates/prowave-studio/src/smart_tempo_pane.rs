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

/// What the docked editor shows.
#[derive(Debug, PartialEq, Eq)]
pub enum Shown {
    /// No audio region is selected.
    Nothing,
    /// The analysis reads the whole recording, which a piece of a split does not play.
    Part,
    Region(usize, usize),
}

/// What the docked editor shows, reading the beats of a region it has not read yet.
pub fn follow(p: &Project, s: &mut ViewState) -> Shown {
    let Some((t, r)) = target(p, s) else {
        return Shown::Nothing;
    };
    let Some(audio) = p.tracks[t].regions[r].audio.as_ref() else {
        return Shown::Nothing;
    };
    if audio.plays_part() {
        return Shown::Part;
    }
    if !s.tracks.tempo_editor.shows(t, r, &audio.file.path) {
        crate::smart_tempo::load(p, s, t, r);
    }
    Shown::Region(t, r)
}
