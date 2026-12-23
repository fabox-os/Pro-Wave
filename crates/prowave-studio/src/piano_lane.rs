//! The lane under the Piano Roll's notes: note velocities, or one controller drawn over the
//! region (Logic Pro: MIDI Draw).

/// What the lane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LaneParam {
    #[default]
    Velocity,
    /// Events of this `Control::num`.
    Control(u8),
}

#[derive(Default)]
pub struct LaneState {
    pub param: LaneParam,
    /// Note whose velocity stem is being dragged.
    pub vel_drag: Option<usize>,
    /// The last point of a MIDI Draw stroke.
    pub drawing: Option<(f32, u16)>,
}
