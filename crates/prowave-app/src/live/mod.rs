//! Live Loops (Logic Pro equivalent): a grid of loops beside the tracks, a row for each track and
//! a column for each scene. A cell starts and stops on the musical grid, the performance can be
//! written to the Tracks area, and the Remix FX pads play with the mix. The loops themselves are
//! played by the engine's launcher (`prowave_engine::live`).
//!
//! View > Show Live Loops.
mod add;
pub(crate) mod cells;
pub(crate) mod clips;
pub(crate) mod control;
mod feed;
mod pads;
mod record;
pub(crate) mod window;

use crate::keys::{Key, Modifiers, Shortcut};
use crate::menu_features::{Feature, WindowId};
pub(crate) use prowave_document::live::*;

pub(crate) use feed::drive;

/// The texts the grid translates from its tables.
#[cfg(test)]
pub(crate) fn all_texts() -> impl Iterator<Item = &'static str> {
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

const LABELS: &[&str] = &["Show Live Loops"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.live.open,
    apply: |_, _, s| s.live.open = !s.live.open,
    // Logic's key command for showing Live Loops.
    shortcut: |_| Some(Shortcut::new(Modifiers::ALT, Key::L)),
    window: Some(WindowId::LiveLoops),
    ..Feature::NONE
};

#[cfg(test)]
mod tests;
