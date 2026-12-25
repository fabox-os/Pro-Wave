//! Tracks area (Logic Pro: main window "Tracks" area): everything it does, for the interfaces to
//! draw: the view state and selection, the Snap grid, the rows, the gestures and tools on regions
//! and the right-click menus.
pub use crate::model::Project;

use crate::i18n::tr;

mod actions;
mod context;
mod drag;
mod look;
mod normalize;
mod reshape;
mod rows;
mod time;
mod tool;
pub mod tools;
mod view;
pub use actions::*;
pub use context::*;
pub use drag::*;
pub use look::*;
pub use normalize::*;
pub use reshape::*;
pub use rows::*;
pub use time::*;
pub use tool::TrackTool;
pub use view::{fit_toolbar, ToolbarFit, TracksView};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Snap {
    Smart,
    Bar,
    Beat,
    Division,
    Ticks,
}

impl Snap {
    pub const ALL: [Snap; 5] = [
        Snap::Smart,
        Snap::Bar,
        Snap::Beat,
        Snap::Division,
        Snap::Ticks,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Snap::Smart => tr("Smart"),
            Snap::Bar => tr("Bar"),
            Snap::Beat => tr("Beat"),
            Snap::Division => tr("Division"),
            Snap::Ticks => tr("Ticks"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DragMode {
    Overlap,
    NoOverlap,
    XFade,
    ShuffleR,
    ShuffleL,
}

impl DragMode {
    pub const ALL: [DragMode; 5] = [
        DragMode::Overlap,
        DragMode::NoOverlap,
        DragMode::XFade,
        DragMode::ShuffleR,
        DragMode::ShuffleL,
    ];
    pub fn label(self) -> &'static str {
        match self {
            DragMode::Overlap => tr("Overlap"),
            DragMode::NoOverlap => tr("No Overlap"),
            DragMode::XFade => tr("X-Fade"),
            DragMode::ShuffleR => tr("Shuffle R"),
            DragMode::ShuffleL => tr("Shuffle L"),
        }
    }
}

/// The lowest and tallest a track row can be zoomed to, in points.
pub const MIN_ROW_H: f32 = 36.0;
pub const MAX_ROW_H: f32 = 140.0;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
