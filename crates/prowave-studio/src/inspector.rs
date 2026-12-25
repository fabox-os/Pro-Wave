//! Inspector (Logic Pro: the "i" panel): Region Inspector, Track Inspector and the two
//! channel strips (selected track and its output).
//!
//! Works today: Region Mute, Quantize, Transpose, Velocity, and for audio regions Gain, Fade
//! In / Out, Curve and Reverse; Track Transpose, Velocity,
//! Key Limit and Vel Limit (all applied non-destructively when the engine song is built);
//! both channel strips (fader, pan, M/S, meters). Fields Logic has that are not implemented
//! yet are shown dimmed and do nothing.

pub struct InspectorView {
    pub region_open: bool,
    pub track_open: bool,
    pub more_open: bool,
    pub scroll_y: f32,
    /// Edits waiting for the mouse to be released before the engine song is rebuilt.
    pub pending_song_change: bool,
}

impl Default for InspectorView {
    fn default() -> Self {
        Self {
            region_open: true,
            track_open: false,
            more_open: false,
            scroll_y: 0.0,
            pending_song_change: false,
        }
    }
}

pub mod choices;
pub mod instrument;
pub mod number;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
