//! View > Show Quick Help: how to do the main things, as both interfaces show it.

use crate::i18n::tr;

/// The lines of the window, translated.
pub fn lines() -> [&'static str; 6] {
    [
        tr("Space plays and stops. Drag a file onto the window to add it."),
        tr("To record audio, pick the input in the track's Input slot, press R, then Record and Play."),
        tr("To record MIDI, press R on an instrument track, then Record and Play."),
        tr("The I button lets you hear an audio track's input. Use headphones to avoid feedback."),
        tr("With Count-in on, recording starts after one bar of clicks."),
        tr("Capture Recording turns what you just played on a MIDI keyboard into a region."),
    ]
}
