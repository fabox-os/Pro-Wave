//! The Dolby Atmos part of a project: the settings, and where each placed track is in the
//! room.

use super::PointDoc;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct AtmosDoc {
    pub on: bool,
    /// Monitoring folds down to stereo (else it is binaural, for headphones).
    pub stereo_monitor: bool,
    /// The tracks that are not left as they were.
    pub tracks: Vec<PlacementDoc>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PlacementDoc {
    /// The track's place in [`super::ProjectDoc::tracks`].
    pub track: usize,
    /// `"stereo"`, `"surround"` or `"object"`.
    pub role: String,
    /// Where it is: x (left to right), y (back to front), z (floor to ceiling).
    pub position: [f32; 3],
    pub size: f32,
    pub spread: f32,
    pub lfe: f32,
    /// An object keeps its two channels apart.
    pub stereo: bool,
    /// The automation of x, y and z.
    pub lanes: [Vec<PointDoc>; 3],
}

impl Default for PlacementDoc {
    fn default() -> Self {
        Self {
            track: 0,
            role: "stereo".into(),
            position: [0.0, 1.0, 0.0],
            size: 0.0,
            spread: 1.0,
            lfe: 0.0,
            stereo: true,
            lanes: Default::default(),
        }
    }
}
