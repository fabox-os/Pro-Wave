//! View > Show Smart Controls (B): eight knobs over the selected track's instrument, effects
//! and channel strip, or the Stereo Out's, docked where the Piano Roll is. What each knob moves
//! is in [`crate::smart_targets`]; the mapping view is [`crate::smart_mapping`].
use crate::editor_pane;
use crate::editor_pane::Pane;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::model::Project;
use crate::smart_layout::{self, Knob, KNOBS};
use crate::smart_targets::{self as targets, Scope};
use crate::{i18n::trf, ViewState};

const LABELS: &[&str] = &["Show Smart Controls"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| editor_pane::docked(s, Pane::SmartControls),
    apply: |_, _, s| editor_pane::toggle(s, Pane::SmartControls),
    // Logic's key command for Smart Controls.
    shortcut: |_| Some(Shortcut::new(Modifiers::NONE, Key::B)),
    // Learn also listens while the plug-in windows are used and the pane is hidden.
    window: Some(WindowId::SmartControls),
    ..Feature::NONE
};

#[derive(Default)]
pub struct SmartState {
    /// The Stereo Out's controls are shown instead of the selected track's.
    pub master: bool,
    /// The mapping view is open under the knobs.
    pub mapping: bool,
    /// The knob the mapping view edits.
    pub knob: usize,
    pub learn: Option<crate::smart_mapping::Learn>,
    /// The knob being turned and where it stands.
    pub drag: Option<(usize, f32)>,
}

/// Points of drag that turn a knob from end to end.
pub const KNOB_TRAVEL: f32 = 150.0;

/// Whose knobs the pane shows: the selected track's, or the Stereo Out's.
pub fn scope(p: &Project, s: &ViewState) -> Scope {
    if s.smart.master || p.tracks.is_empty() {
        Scope::Master
    } else {
        Scope::Track(p.selected_track.min(p.tracks.len() - 1))
    }
}

/// The eight knobs of `scope`.
pub fn knobs(p: &Project, scope: Scope) -> [Knob; KNOBS] {
    smart_layout::layout(p, scope).knobs
}

/// Where the knob stands: from the first thing it moves that is still there.
pub fn knob_value(p: &Project, scope: Scope, knob: &Knob) -> Option<f32> {
    knob.maps
        .iter()
        .find_map(|m| targets::read(p, scope, m.target).map(|n| m.knob(n)))
}

/// Turns the knob to `k` (0..=1).
pub fn turn(p: &mut Project, scope: Scope, knob: &Knob, k: f32) {
    for m in &knob.maps {
        targets::write(p, scope, m.target, m.scaled(k));
    }
}

/// A double click: everything the knob moves goes back to its default.
pub fn reset(p: &mut Project, scope: Scope, knob: &Knob) {
    for m in &knob.maps {
        let n = targets::default_norm(p, scope, m.target);
        targets::write(p, scope, m.target, n);
        targets::release(p, scope, m.target);
    }
}

/// The knob was let go: automation stops writing.
pub fn release(p: &mut Project, scope: Scope, knob: &Knob) {
    for m in &knob.maps {
        targets::release(p, scope, m.target);
    }
}

/// The name under the knob: the user's, else that of what it moves.
pub fn knob_name(p: &Project, scope: Scope, knob: &Knob) -> String {
    if !knob.name.is_empty() {
        return knob.name.clone();
    }
    knob.maps
        .first()
        .map_or_else(String::new, |m| targets::label(p, scope, m.target).1)
}

/// The value under the name, with how many more things the knob moves.
pub fn knob_text(p: &Project, scope: Scope, knob: &Knob) -> Option<String> {
    let m = knob.maps.first()?;
    let text = targets::value_text(p, scope, m.target);
    Some(match knob.maps.len() {
        1 => text,
        n => format!("{text}  +{}", n - 1),
    })
}

/// The hover text of knob `i`: what it moves.
pub fn tooltip(p: &Project, scope: Scope, i: usize, knob: &Knob) -> String {
    let mut text = trf("Knob {}", &[&(i + 1)]);
    for m in &knob.maps {
        let (from, name) = targets::label(p, scope, m.target);
        text.push_str(&format!("\n{from} · {name}"));
    }
    text
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
