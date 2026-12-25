//! Live Loops (Logic Pro equivalent): a grid of loops beside the tracks, a row for each track and
//! a column for each scene. A cell starts and stops on the musical grid, the performance can be
//! written to the Tracks area, and the Remix FX pads play with the mix. The loops themselves are
//! played by the engine's launcher (`prowave_engine::live`).
//!
//! View > Show Live Loops.

pub mod add;

pub mod cells;

pub mod clips;

pub mod control;

pub mod feed;

pub mod look;

pub mod record;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use prowave_document::live::*;

const LABELS: &[&str] = &["Show Live Loops"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.live.open,
    apply: |_, _, s| s.live.open = !s.live.open,
    // Logic's key command for showing Live Loops.
    shortcut: |_| Some(Shortcut::new(Modifiers::ALT, Key::L)),
    window: Some(WindowId::LiveLoops),
    ..Feature::NONE
};

/// The texts the grid translates from its tables.
#[cfg(any(test, feature = "test-support"))]
pub fn all_texts() -> impl Iterator<Item = &'static str> {
    let words = [
        Quantize::Off,
        Quantize::Bar,
        Quantize::TwoBars,
        Quantize::FourBars,
    ];
    Mode::ALL
        .into_iter()
        .map(Mode::label)
        .chain(words.into_iter().map(Quantize::label))
        .chain(pads::NAMES)
}

pub mod pads;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
