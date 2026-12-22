//! What the newer features keep in the project, a track and a region, in one field of each so
//! that the model grows in this module only.
use super::{Region, ScoreSign, Screensets};
use std::path::PathBuf;

/// What the project keeps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectExtras {
    pub screensets: Screensets,
    /// One bit for each group whose tracks are hidden.
    pub hidden_groups: u32,
    /// Hide View: hidden tracks are left out of the Tracks area.
    pub hide_view: bool,
    /// The files added to Project Audio and how they are grouped.
    pub audio_pool: crate::project_audio::Pool,
    /// How the Score Editor lays the page out.
    pub score: crate::score::page::ScoreSettings,
    /// The Step Sequencer's default pattern template, for new Pattern regions.
    pub pattern_default: Option<crate::pattern::PatternParams>,
}

/// What a track keeps.
#[derive(Clone, Default)]
pub struct TrackExtra {
    /// Left out of the Tracks area while Hide View is on.
    pub hidden: bool,
    /// The other versions of the track's regions; the shown one is not among them.
    pub alternatives: Vec<TrackAlternative>,
    /// The name of the shown version ("" is the first).
    pub alternative_name: String,
    /// The inactive versions are listed under the track header.
    pub show_alternatives: bool,
}

/// An inactive version of a track: its name and regions.
#[derive(Clone)]
pub struct TrackAlternative {
    pub name: String,
    pub regions: Vec<Region>,
}

/// What a region keeps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionExtra {
    /// Score signs written over the region: slurs, hairpins, dynamics and text.
    pub signs: Vec<ScoreSign>,
    /// The bar the region was recorded at, for Move Region to Recorded Position.
    pub recorded_bar: Option<f32>,
    /// The file and part the region played before the Audio File Editor changed it.
    pub backup: Option<AudioBackup>,
    /// A frame of the file marked in the Audio File Editor.
    pub anchor: Option<u64>,
}

/// A part of a sound file, to come back to.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioBackup {
    pub path: PathBuf,
    pub start_frame: u64,
    pub len_frames: Option<u64>,
}

impl Region {
    /// A region with nothing in it yet, recorded at bar `bar`.
    pub(crate) fn recorded_at(bar: f32) -> Self {
        let mut region = Self::default();
        region.extra.recorded_bar = Some(bar);
        region
    }

    /// Puts a region just recorded at bar `bar`, which it remembers.
    pub(crate) fn place_recorded(&mut self, bar: f32) {
        self.start_bar = bar;
        self.extra.recorded_bar = Some(bar);
    }
}
