//! Drum Kit Designer: the synthesized acoustic kit seen from above. A press on a piece plays
//! and picks it; below are its model, level, pan, tuning and damping, and the levels of the
//! four microphones.
use prowave_engine::drumkit::Piece;

/// The size of the picture of the kit, in points.
pub const VIEW: (f32, f32) = (520.0, 250.0);

/// Where a piece stands in the picture, how large it is, and whether it is a cymbal.
pub fn place(piece: Piece) -> ((f32, f32), f32, bool) {
    match piece {
        Piece::Kick => ((262.0, 176.0), 58.0, false),
        Piece::Snare => ((168.0, 186.0), 34.0, false),
        Piece::HiHat => ((78.0, 160.0), 36.0, true),
        Piece::HighTom => ((212.0, 88.0), 32.0, false),
        Piece::MidTom => ((304.0, 88.0), 35.0, false),
        Piece::FloorTom => ((380.0, 184.0), 44.0, false),
        Piece::Crash => ((112.0, 56.0), 46.0, true),
        Piece::Ride => ((424.0, 78.0), 54.0, true),
    }
}

/// The pieces in the order they are drawn: the far ones first.
pub fn drawing_order() -> [Piece; prowave_engine::drumkit::PIECES] {
    let mut order = Piece::ALL;
    order.sort_by(|&a, &b| place(a).0 .1.total_cmp(&place(b).0 .1));
    order
}

/// The piece under a place of the picture; the smallest when they overlap.
pub fn piece_under((x, y): (f32, f32)) -> Option<Piece> {
    Piece::ALL
        .into_iter()
        .filter(|&piece| {
            let ((cx, cy), r, _) = place(piece);
            (cx - x).hypot(cy - y) <= r
        })
        .min_by(|&a, &b| place(a).1.total_cmp(&place(b).1))
}

/// The piece the window shows.
pub struct View {
    pub piece: Piece,
}

impl Default for View {
    fn default() -> Self {
        Self { piece: Piece::Kick }
    }
}
