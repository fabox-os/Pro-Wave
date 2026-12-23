//! Drum Kit Designer: the synthesized acoustic kit seen from above. A press on a piece plays
//! and picks it; below are its model, level, pan, tuning and damping, and the levels of the
//! four microphones.
use prowave_engine::drumkit::Piece;

/// The piece the window shows.
pub struct View {
    pub piece: Piece,
}

impl Default for View {
    fn default() -> Self {
        Self { piece: Piece::Kick }
    }
}
