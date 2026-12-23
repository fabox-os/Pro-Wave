//! The picture of the Smart Tempo Editor: the waveform with the beats over it, edited with the
//! pointer, and the tempo curve under it.

/// Where the picture is scrolled and what is selected in it.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct CanvasView {
    /// The time at the left edge, in seconds into the file.
    pub left: f64,
    /// How many seconds the picture showed when it was last drawn.
    pub visible: f64,
    /// The stretch the selection commands chose.
    pub selection: Option<(f64, f64)>,
    /// The beat being dragged.
    pub drag: Option<usize>,
}
