//! What screensets, hidden and alternative tracks, Project Audio, the score and the Audio File
//! Editor keep in the project file. Every part is left out when it has nothing to say, so older
//! files read unchanged.
use crate::RegionDoc;
use serde::{Deserialize, Serialize};

/// Which windows and panes one screenset opens.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ScreensetDoc {
    pub number: u8,
    pub open: u32,
    pub bottom: u8,
    pub locked: bool,
    /// Recalled from or saved to: an unused number that is only locked has none.
    pub used: bool,
}

/// A file of Project Audio with a name or group of its own, or added without a region.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct PoolFileDoc {
    /// Path inside the archive (`media/…`).
    pub media: String,
    pub name: String,
    pub group: u16,
}

/// How the Score Editor lays the page out.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ScoreLayoutDoc {
    pub page_view: bool,
    pub hide_page_rulers: bool,
    pub hide_instrument_names: bool,
    pub explode_polyphony: bool,
    pub explode_folders: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ProjectExtrasDoc {
    pub screensets: Vec<ScreensetDoc>,
    /// The screenset on show.
    pub screenset: u8,
    pub hidden_groups: u32,
    pub hide_view: bool,
    pub pool: Vec<PoolFileDoc>,
    pub pool_groups: Vec<String>,
    pub score: ScoreLayoutDoc,
    /// The Step Sequencer's default pattern template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern_default: Option<crate::PatternDoc>,
}

/// An inactive version of a track.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct TrackAlternativeDoc {
    pub name: String,
    pub regions: Vec<RegionDoc>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct TrackExtraDoc {
    pub hidden: bool,
    pub alternatives: Vec<TrackAlternativeDoc>,
    pub alternative_name: String,
    pub show_alternatives: bool,
}

/// A sign written over a region: "slur", "crescendo", "decrescendo", "dynamic", "text",
/// "staccato", "accent", "tenuto", "marcato" or "fermata".
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ScoreSignDoc {
    pub kind: String,
    /// The dynamic mark (0 = ppp to 7 = fff).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamic: Option<u8>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    pub beat: f32,
    pub len: f32,
}

/// The sound a region played before the Audio File Editor changed it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct AudioBackupDoc {
    pub media: String,
    pub start_frame: u64,
    pub len_frames: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct RegionExtraDoc {
    pub signs: Vec<ScoreSignDoc>,
    pub recorded_bar: Option<f32>,
    pub backup: Option<AudioBackupDoc>,
    pub anchor: Option<u64>,
}

/// The Score Editor's choices for one note; 0 is automatic, 1 up or on, 2 down or off.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct NoteScoreDoc {
    pub stem: u8,
    pub tie: u8,
    pub beam: u8,
    pub spelling: u8,
    pub syncopation: u8,
    pub interpretation: u8,
    pub finger: u8,
    pub dx: i8,
    pub dy: i8,
    pub stem_len: i8,
}
