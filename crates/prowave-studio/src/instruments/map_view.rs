//! The zone map (Logic: the Zone view of Sampler): keys across, velocities up. A zone is
//! picked with a press; dragging its middle moves it, dragging an edge changes that limit.
//! Below it is a keyboard that plays the instrument.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Middle,
    LowKey,
    HighKey,
    HighVelocity,
    LowVelocity,
}

/// A zone being dragged.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    pub zone: usize,
    pub part: Part,
    pub from: (i32, i32),
    /// The zone's low and high key, low and high velocity and root key when the drag began.
    pub was: [u8; 5],
}
