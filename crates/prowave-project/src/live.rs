//! Live Loops as saved: the loops of each track's row and how the grid starts them.

use serde::{Deserialize, Serialize};

use crate::RegionDoc;

/// The loop in one cell of a track's row.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct LiveCellDoc {
    /// The column (scene), from 0.
    pub scene: u8,
    /// "startstop", "momentary", "oneshot" or "retrigger".
    pub mode: String,
    /// The length of the loop in beats.
    pub beats: f64,
    /// What it plays; its position in the song means nothing.
    pub region: RegionDoc,
}

/// The settings of the grid.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct LiveDoc {
    /// When a loop starts: "off", "1/16", "1/8", "1/4", "1/2", "1bar", "2bars" or "4bars".
    pub quantize: String,
    /// The number of scenes (columns).
    pub scenes: u8,
}
