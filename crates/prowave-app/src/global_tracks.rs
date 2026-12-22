//! The global tracks between the ruler and the tracks, in Logic's order: Arrangement, Marker,
//! Movie, Chord, Signature, Tempo. View > Show Global Tracks (key command G, and the button in the
//! corner above the track headers) hides the ones that are shown, and brings them back.
use crate::menu_features::Feature;
use crate::model::{Project, SigOwned};
use crate::UiState;
use egui::{pos2, Rect, Ui};

/// Which global tracks are shown: Arrangement, Marker, Movie, Chord, Signature, Tempo.
pub(crate) type Shown = [bool; 6];

/// What the first "Show Global Tracks" shows: all but the Movie track, which only a project
/// with a movie has a use for.
const FIRST: Shown = [true, true, false, true, true, true];

pub(crate) fn shown(s: &UiState) -> Shown {
    [
        s.arrangement.shown,
        s.tracks.show_markers,
        s.movie.track_shown,
        s.chords.shown,
        s.tracks.show_signatures,
        s.tracks.show_tempo,
    ]
}

pub(crate) fn set_shown(
    s: &mut UiState,
    [arrangement, marker, movie, chord, signature, tempo]: Shown,
) {
    s.arrangement.shown = arrangement;
    s.tracks.show_markers = marker;
    s.movie.track_shown = movie;
    s.chords.shown = chord;
    s.tracks.show_signatures = signature;
    s.tracks.show_tempo = tempo;
}

/// Show Single Global Track: only the first shown one stays, or the others come back.
pub(crate) fn toggle_single(s: &mut UiState) {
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
pub(crate) fn any(s: &UiState) -> bool {
    shown(s).contains(&true)
}

/// Hides the global tracks, or shows the ones hidden last (all of them the first time).
pub(crate) fn toggle(s: &mut UiState) {
    if any(s) {
        s.view.hidden_globals = Some(shown(s));
        set_shown(s, [false; 6]);
    } else {
        let back = s.view.hidden_globals.take().unwrap_or(FIRST);
        set_shown(s, back);
    }
}

fn heights(s: &UiState) -> [f32; 6] {
    let full = [
        crate::arrangement_track::HEIGHT,
        crate::marker_track::HEIGHT,
        crate::movie_track::HEIGHT,
        crate::chord_track::HEIGHT,
        crate::signature_track::HEIGHT,
        crate::tempo_track::HEIGHT,
    ];
    let on = shown(s);
    std::array::from_fn(|i| if on[i] { full[i] } else { 0.0 })
}

/// The room the shown global tracks take.
pub(crate) fn height(s: &UiState) -> f32 {
    heights(s).iter().sum()
}

/// Draws the shown global tracks from `top` down. `header` and `lane` give their left and
/// right edges (the top and bottom are each track's own).
#[allow(clippy::too_many_arguments)]
pub(crate) fn show(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    header: Rect,
    lane: Rect,
    top: f32,
    x_of: impl Fn(f64) -> f32 + Copy,
    beat_of: impl Fn(f32) -> f64 + Copy,
    snap: &dyn Fn(f64) -> f64,
) {
    let mut y = top;
    for (i, h) in heights(s).into_iter().enumerate() {
        if h <= 0.0 {
            continue;
        }
        let part = |r: Rect| Rect::from_min_max(pos2(r.left(), y), pos2(r.right(), y + h));
        let (header, lane) = (part(header), part(lane));
        y += h;
        match i {
            0 => {
                // Sections are counted in bars, so their positions go through the signatures.
                let sigs: SigOwned = p.sigs().to_owned();
                crate::arrangement_track::show(
                    ui,
                    p,
                    s,
                    header,
                    lane,
                    |bar| x_of(sigs.as_ref().bar_to_beats(bar)),
                    |x| sigs.as_ref().beats_to_bar(beat_of(x)),
                );
            }
            1 => crate::marker_track::show(ui, p, header, lane, x_of, beat_of, snap),
            2 => crate::movie_track::show(ui, p, s, header, lane, x_of, beat_of),
            3 => crate::chord_track::show(ui, p, s, header, lane, x_of, beat_of, snap),
            4 => crate::signature_track::show(ui, p, header, lane, x_of, beat_of),
            _ => crate::tempo_track::show(ui, p, header, lane, x_of, beat_of, snap),
        }
    }
}

/// The entries run here.
const LABELS: &[&str] = &["Show Global Tracks"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| any(s),
    apply: |_, _, s| toggle(s),
    shortcut: |_| {
        Some(egui::KeyboardShortcut::new(
            egui::Modifiers::NONE,
            egui::Key::G,
        ))
    },
    ..Feature::NONE
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_the_global_tracks_remembers_which_were_shown() {
        let mut s = UiState::new();
        assert!(!any(&s));
        toggle(&mut s);
        assert_eq!(shown(&s), FIRST);
        s.tracks.show_tempo = false;
        toggle(&mut s);
        assert!(!any(&s) && height(&s) == 0.0);
        toggle(&mut s);
        assert_eq!(shown(&s), [true, true, false, true, true, false]);
        assert!(height(&s) > 0.0);
    }
}
