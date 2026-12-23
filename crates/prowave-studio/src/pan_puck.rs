//! The pan control of a stereo channel strip (Logic: right-click the Pan knob for Balance or
//! Stereo Pan). In Stereo Pan the knob moves the middle of the stereo image and the ring round
//! it sets how wide the image is; a width below zero swaps left and right. Binaural Pan is not
//! offered.
use crate::i18n::tr;
use crate::native_popup::Item;

/// How a stereo strip's pan knob places it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Balance,
    Stereo,
}

/// The right-click menu of a pan knob: what a width of `width` (`None`: Balance) is.
pub fn mode_items(width: Option<f32>) -> Vec<Item<Mode>> {
    vec![
        Item::checked(tr("Balance"), width.is_none(), Mode::Balance),
        Item::checked(tr("Stereo Pan"), width.is_some(), Mode::Stereo),
    ]
}

/// The new width when picking `mode` changes it from `width`: `None` inside is Balance.
pub fn pick_mode(mode: Mode, width: Option<f32>) -> Option<Option<f32>> {
    match (mode, width) {
        (Mode::Balance, Some(_)) => Some(None),
        (Mode::Stereo, None) => Some(Some(1.0)),
        _ => None,
    }
}

/// The width as Logic counts it: -64..63 style numbers are for the position; the width reads
/// as a percentage.
pub fn width_text(width: f32) -> String {
    format!("{:.0} %", width * 100.0)
}
