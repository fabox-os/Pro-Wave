//! Automation (Logic: the Automation menu of the channel strip and the automation lanes).
//!
//! The fader, the pan knob and every parameter of the effects of a strip can be written while
//! the project plays (Touch, Latch, Write) and are played back by the engine (Read). This
//! module records them ([`tick`] and the helpers the Mixer and the effect windows call when a
//! control is moved) and has the Automation editor window, where the points of a lane are
//! added, moved and removed and the stretches between them are bent.
pub use prowave_document::automation::*;

/// What is being dragged in the editor.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drag {
    /// A point.
    Point(usize),
    /// The handle in the middle of the stretch that starts at a point (it bends it).
    Curve(usize),
    /// A Bezier handle of the stretch that starts at a point: 0 by it, 1 by the next.
    Bezier(usize, u8),
}

/// The editor window's state.
#[derive(Default)]
pub struct AutoEditor {
    /// The track whose lanes are shown, when the window is open.
    pub track: Option<usize>,
    /// The first beat shown and how many beats are shown (0: not set yet).
    pub from: f64,
    pub span: f64,
    pub drag: Option<Drag>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
