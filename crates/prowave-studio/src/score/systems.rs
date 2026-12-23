//! How the score is cut into systems and pages, and the staves under the notes.

/// One line of music on screen: the beats `from..to` of the region on show.
#[derive(Clone, Copy)]
pub struct System {
    pub top: f32,
    pub from: f32,
    pub to: f32,
    /// Where beat `from` is, and the clefs' left edge.
    pub left: f32,
    pub x0: f32,
    pub scroll: bool,
}
