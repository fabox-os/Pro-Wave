//! The interface of [`prowave_studio::global_tracks`].
pub(crate) use prowave_studio::global_tracks::*;

use crate::model::{Project, SigOwned};
use crate::UiState;
use egui::{pos2, Rect, Ui};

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
            1 => crate::marker_track::show(
                ui,
                p,
                &mut s.tracks.global,
                header,
                lane,
                x_of,
                beat_of,
                snap,
            ),
            2 => crate::movie_track::show(ui, p, s, header, lane, x_of, beat_of),
            3 => crate::chord_track::show(ui, p, s, header, lane, x_of, beat_of, snap),
            4 => crate::signature_track::show(
                ui,
                p,
                &mut s.tracks.global,
                header,
                lane,
                x_of,
                beat_of,
            ),
            _ => crate::tempo_track::show(
                ui,
                p,
                &mut s.tracks.global,
                header,
                lane,
                x_of,
                beat_of,
                snap,
            ),
        }
    }
}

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
