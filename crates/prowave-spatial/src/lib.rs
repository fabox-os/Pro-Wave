//! Pro Wave's spatial audio (Logic Pro: Spatial Audio with Dolby Atmos): a 7.1.2 bed, 3D
//! objects and what the headphones or two speakers play of them.
//!
//! A position is in the room coordinates of the Dolby Atmos ADM profile: `x` from -1 (left
//! wall) to 1 (right wall), `y` from -1 (back) to 1 (front), `z` from 0 (ear height) to 1
//! (ceiling).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

mod binaural;
mod panner;
mod scene;

pub use binaural::Binaural;
pub use panner::{gains, stereo_gains};
pub use scene::{Scene, Setup, StripSetup};

/// Channels of the 7.1.2 bed.
pub const BED_CHANNELS: usize = 10;
/// Objects beside the bed: the 128 channels of an Atmos master less the bed's ten.
pub const MAX_OBJECTS: usize = 128 - BED_CHANNELS;

/// The index of the LFE in the bed.
pub const LFE: usize = 3;

/// One loudspeaker of the bed, in the order of the Dolby Atmos 7.1.2 bed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speaker {
    /// Its short name (`L`, `Lss`, `Lts`...).
    pub label: &'static str,
    /// Its place in room coordinates.
    pub position: [f32; 3],
}

const fn speaker(label: &'static str, x: f32, y: f32, z: f32) -> Speaker {
    Speaker {
        label,
        position: [x, y, z],
    }
}

/// The 7.1.2 bed: L R C LFE Lss Rss Lrs Rrs Lts Rts, at the positions the Dolby Atmos ADM
/// profile gives its `RoomCentric` speakers.
pub const SPEAKERS: [Speaker; BED_CHANNELS] = [
    speaker("L", -1.0, 1.0, 0.0),
    speaker("R", 1.0, 1.0, 0.0),
    speaker("C", 0.0, 1.0, 0.0),
    speaker("LFE", -1.0, 1.0, -1.0),
    speaker("Lss", -1.0, 0.0, 0.0),
    speaker("Rss", 1.0, 0.0, 0.0),
    speaker("Lrs", -1.0, -1.0, 0.0),
    speaker("Rrs", 1.0, -1.0, 0.0),
    speaker("Lts", -1.0, 0.0, 1.0),
    speaker("Rts", 1.0, 0.0, 1.0),
];

/// How a strip goes into the Atmos mix (Logic: its pan knob, the Surround Panner or the 3D
/// Object Panner).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    /// The strip's left and right, with its pan knob, into L and R of the bed.
    #[default]
    Stereo,
    /// Placed in the bed by the surround panner.
    Surround,
    /// A 3D object of its own (two for a stereo object).
    Object,
}

/// Where a strip plays in the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub role: Role,
    /// The middle of the strip's image: `[x, y, z]`.
    pub position: [f32; 3],
    /// How large the sound is, 0 (a point) to 1 (all the room).
    pub size: f32,
    /// How far each side sits from the middle along `x`, 0 to 1; only two channel strips.
    pub spread: f32,
    /// What a surround strip sends to the LFE, 0 to 1.
    pub lfe: f32,
    /// An object keeps its left and right as two objects (else they are summed into one).
    pub stereo: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            role: Role::Stereo,
            position: [0.0, 1.0, 0.0],
            size: 0.0,
            spread: 1.0,
            lfe: 0.0,
            stereo: true,
        }
    }
}

/// The range of position axis `axis` (0: x, 1: y, 2: z).
pub fn axis_range(axis: usize) -> (f32, f32) {
    if axis == 2 {
        (0.0, 1.0)
    } else {
        (-1.0, 1.0)
    }
}

fn within(v: f32, (lo, hi): (f32, f32), otherwise: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        otherwise
    }
}

impl Placement {
    /// The placement with every value in range (a file or a caller may not be).
    pub fn sanitized(mut self) -> Self {
        let own = Self::default();
        for (axis, v) in self.position.iter_mut().enumerate() {
            *v = within(*v, axis_range(axis), own.position[axis]);
        }
        self.size = within(self.size, (0.0, 1.0), own.size);
        self.spread = within(self.spread, (0.0, 1.0), own.spread);
        self.lfe = within(self.lfe, (0.0, 1.0), own.lfe);
        self
    }

    /// Objects the strip takes: none unless it is an object.
    pub fn objects(&self) -> usize {
        match (self.role, self.stereo) {
            (Role::Object, true) => 2,
            (Role::Object, false) => 1,
            _ => 0,
        }
    }

    /// The position of the left (`side` 0) and right (`side` 1) channel around `position`.
    pub fn side(&self, position: [f32; 3], side: usize) -> [f32; 3] {
        let off = if side == 0 { -self.spread } else { self.spread };
        [
            (position[0] + off).clamp(-1.0, 1.0),
            position[1],
            position[2],
        ]
    }
}

/// What the monitoring plays of the Atmos mix.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Monitor {
    /// For headphones: the bed's speakers and the objects heard around the head.
    #[default]
    Binaural,
    /// For two speakers: the usual fold-down of 7.1.2 to stereo.
    Stereo,
}
