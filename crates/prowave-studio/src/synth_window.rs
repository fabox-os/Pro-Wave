//! The windows of the software instruments and the Electric Piano, one for each track (Logic
//! opens a plug-in window from the instrument slot). Which are open is view state
//! (`instruments::State::windows`), so that the mixer and the Inspector can open one.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use hosted::close_editor;

pub const FEATURE: Feature = Feature {
    window: Some(WindowId::Synth),
    ..Feature::NONE
};

pub mod dials;
pub mod hosted;
use crate::instrument_slot::{self, Instrument};
use crate::model::{Project, Track};
use crate::ViewState;

/// Opens the window of the instrument of track `ti`.
pub fn open(s: &mut ViewState, ti: usize) {
    if !s.instruments.windows.contains(&ti) {
        s.instruments.windows.push(ti);
    }
}

/// Closes the window of track `ti`, and the plug-in's own window with it.
pub fn close(p: &Project, s: &mut ViewState, ti: usize) {
    s.instruments.windows.retain(|t| *t != ti);
    if let Some(t) = p.tracks.get(ti) {
        close_editor(t.hosted_instrument);
    }
}

/// Keeps the open windows to the tracks that still have one to show. A Quick Sampler's and a
/// drum pad's windows are their own: those are opened in their place.
pub fn follow(p: &mut Project, s: &mut ViewState) {
    for ti in s.instruments.windows.clone() {
        let now = p.tracks.get(ti).map(instrument_slot::current);
        let keep = match now {
            Some(Instrument::Pad) => {
                // A pad's instrument window is its drum's, in the Drum Machine above.
                crate::drum_kit::window::open_pad(p, s, ti);
                false
            }
            Some(Instrument::QuickSampler) => {
                crate::instruments::open_quick(p, s, ti);
                false
            }
            Some(now) => instrument_slot::has_window(now),
            None => false,
        };
        if !keep {
            s.instruments.windows.retain(|t| *t != ti);
        }
    }
}

/// The title of the window of `t`: the instrument's name and the track's.
pub fn title(t: &Track) -> String {
    let name = instrument_slot::label(t).unwrap_or_default();
    format!("{name} · {}", t.name)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
