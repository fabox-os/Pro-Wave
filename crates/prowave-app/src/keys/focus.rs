//! Which editor the keyboard belongs to: its own key commands come before those of the same
//! key elsewhere, as with Logic's key focus.
use super::command::Scope;
use crate::editor_pane::Pane;
use crate::model::Project;
use crate::{Bottom, UiState};
use egui::Ui;

/// Gives `scope` the key focus when this frame's click lands in `ui`'s rectangle.
pub(crate) fn clicked(ui: &Ui, s: &mut UiState, scope: Scope) {
    if crate::key_focus::pressed_in(ui, ui.max_rect()) {
        s.key_commands.memory.focus = Some(scope);
        s.piano.key_focus = false;
    }
}

/// The scope of the editor that has the keyboard, besides the Tracks area and everywhere.
pub(crate) fn scope(p: &Project, s: &UiState) -> Option<Scope> {
    if s.key_commands.memory.step_input.open {
        return Some(Scope::StepInput);
    }
    if s.piano_focus {
        return match s.bottom {
            Bottom::Pane(Pane::Score) => Some(Scope::Score),
            Bottom::Pane(Pane::Steps) => Some(Scope::Steps),
            Bottom::PianoRoll => Some(piano_bottom(p, s)),
            _ => None,
        };
    }
    s.key_commands.memory.focus.filter(|&f| shown(f, s))
}

/// What the Piano Roll's panel holds: it shows the Score or the pattern editor for some regions.
fn piano_bottom(p: &Project, s: &UiState) -> Scope {
    let region = crate::piano_roll::target_region(p, s).map(|(t, r)| &p.tracks[t].regions[r]);
    match region {
        Some(r) if r.generated.is_some() => Scope::Steps,
        Some(r) if s.score_tab && r.folder.is_none() => Scope::Score,
        _ => Scope::PianoRoll,
    }
}

/// Whether the editor of `scope` is on screen.
fn shown(scope: Scope, s: &UiState) -> bool {
    let pane = |pane| crate::editor_pane::docked(s, pane);
    match scope {
        Scope::Mixer => s.mixer_window.open || (s.show_mixer && s.bottom == Bottom::Mixer),
        Scope::EventList => s.show_lists,
        Scope::Score => s.editors.score || pane(Pane::Score),
        Scope::Steps => s.editors.steps || pane(Pane::Steps),
        Scope::AudioEditor => s.editors.audio || pane(Pane::AudioEditor),
        _ => false,
    }
}
