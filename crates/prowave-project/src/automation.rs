//! The automation lanes of a track that are not its fader's or pan's.

use super::PointDoc;
use serde::{Deserialize, Serialize};

/// The automation lane of one effect parameter.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct AutoFxDoc {
    pub slot: u8,
    pub param: u8,
    pub points: Vec<PointDoc>,
}

/// The automation lane of one parameter of a hosted instrument.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct AutoInstrumentDoc {
    pub param: u8,
    pub points: Vec<PointDoc>,
}

/// The automation lane of one send level.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct AutoSendDoc {
    /// The send slot, 0 to `MAX_SENDS - 1`.
    pub slot: u8,
    pub points: Vec<PointDoc>,
}
