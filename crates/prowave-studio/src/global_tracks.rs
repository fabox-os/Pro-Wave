//! The global tracks between the ruler and the tracks, in Logic's order: Arrangement, Marker,
//! Movie, Chord, Signature, Tempo. View > Show Global Tracks (key command G, and the button in the
//! corner above the track headers) hides the ones that are shown, and brings them back.
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use crate::menu_features::Feature;
use crate::model::Project;
use crate::ViewState;

/// Which global tracks are shown: Arrangement, Marker, Movie, Chord, Signature, Tempo.
pub type Shown = [bool; 6];

/// What the first "Show Global Tracks" shows: all but the Movie track, which only a project
/// with a movie has a use for.
pub const FIRST: Shown = [true, true, false, true, true, true];

pub fn shown(s: &ViewState) -> Shown {
    [
        s.arrangement.shown,
        s.tracks.show_markers,
        s.movie.track_shown,
        s.chords.shown,
        s.tracks.show_signatures,
        s.tracks.show_tempo,
    ]
}

pub fn set_shown(s: &mut ViewState, [arrangement, marker, movie, chord, signature, tempo]: Shown) {
    s.arrangement.shown = arrangement;
    s.tracks.show_markers = marker;
    s.movie.track_shown = movie;
    s.chords.shown = chord;
    s.tracks.show_signatures = signature;
    s.tracks.show_tempo = tempo;
}

/// Show Single Global Track: only the first shown one stays, or the others come back.
pub fn toggle_single(s: &mut ViewState) {
    if let Some(all) = s.view.single_global.take() {
        set_shown(s, all);
        return;
    }
    let now = shown(s);
    let all = if now.contains(&true) { now } else { FIRST };
    let first = all.iter().position(|&on| on).unwrap_or(0);
    s.view.single_global = Some(all);
    set_shown(s, std::array::from_fn(|i| i == first));
}

/// Whether any global track is shown.
pub fn any(s: &ViewState) -> bool {
    shown(s).contains(&true)
}

/// Hides the global tracks, or shows the ones hidden last (all of them the first time).
pub fn toggle(s: &mut ViewState) {
    if any(s) {
        s.view.hidden_globals = Some(shown(s));
        set_shown(s, [false; 6]);
    } else {
        let back = s.view.hidden_globals.take().unwrap_or(FIRST);
        set_shown(s, back);
    }
}

/// What the global tracks keep between frames besides their own modules' state.
#[derive(Default)]
pub struct GlobalView {
    /// The marker being renamed and what is typed.
    pub marker_rename: Option<(usize, String)>,
    /// Where in the dragged marker it was grabbed, in quarter notes.
    pub marker_grab: f64,
    /// The bar of the signature change whose editor is open.
    pub signature_edit: Option<u32>,
    /// Where in the dragged signature block it was grabbed, in quarter notes.
    pub signature_grab: f64,
    /// The tempo point being dragged.
    pub tempo_drag: Option<usize>,
    /// The tempo lane's range at the last frame, which a drag keeps still.
    pub tempo_range: Option<(f32, f32)>,
}

impl GlobalView {
    /// The range the Tempo track shows: it stays as it was while a point is `dragged`, so
    /// that the point stays under the pointer.
    pub fn tempo_range(&mut self, p: &Project, dragged: bool) -> (f32, f32) {
        let range = match self.tempo_range {
            Some(kept) if dragged => kept,
            _ => crate::tempo_track::range(p),
        };
        self.tempo_range = Some(range);
        range
    }
}

/// The Delete key on the selected section or chord of a shown global track. Returns whether
/// there was one, so that nothing else is deleted.
pub fn delete_selected(p: &mut Project, s: &mut ViewState) -> bool {
    if s.arrangement.shown {
        s.arrangement.prune(p);
        if s.arrangement.delete_key(p, &mut s.tracks) {
            return true;
        }
    }
    if s.chords.shown {
        s.chords.prune(p);
        if let Some(i) = s.chords.selected {
            s.chords.delete(p, i);
            return true;
        }
    }
    false
}

/// The entries run here.
const LABELS: &[&str] = &["Show Global Tracks"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| any(s),
    apply: |_, _, s| toggle(s),
    shortcut: |_| Some(Shortcut::new(Modifiers::NONE, Key::G)),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
