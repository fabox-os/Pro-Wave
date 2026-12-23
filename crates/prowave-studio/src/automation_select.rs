//! Logic Pro's Automation Select and Automation Curve tools on the lanes over the tracks: the
//! first selects the points in a stretch of time, to move or delete them together; the second
//! bends the stretch between two points by dragging it.
use crate::model::AutoPoint;

/// The tool the lanes are edited with.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum LaneTool {
    /// Add, move and remove single points.
    #[default]
    Pointer,
    Select,
    Curve,
}

/// Which lane: a track's, or one of its regions'.
pub type LaneId = (usize, Option<usize>);

#[derive(Default)]
pub struct State {
    /// The lane and the beats of it (from, to) that are selected.
    pub range: Option<(LaneId, f64, f64)>,
    pub drag: Option<(LaneId, Drag)>,
}

pub enum Drag {
    /// Bending the stretch that starts at this point.
    Bend(usize),
    /// Sweeping out a selection from this beat.
    Sweep(f64),
    /// Moving the selected points: where the pointer started, and the points and range then.
    Move {
        from: (f64, f32),
        was: Vec<AutoPoint>,
        range: (f64, f64),
    },
}

impl State {
    /// Selects the beats `from..=to` of `lane`, or nothing.
    pub fn set_range(&mut self, range: Option<(LaneId, f64, f64)>) {
        self.range = range;
    }

    pub fn range(&self) -> Option<(LaneId, f64, f64)> {
        self.range
    }
}
