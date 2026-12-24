//! The settings of a region's Flex mode (Logic: the Flex parameters of the Track inspector),
//! as figures and switches with their ranges.
use crate::i18n::tr;
pub use crate::model::Project;
use prowave_engine::{FlexMode, FlexParams};

/// One setting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Setting {
    FillGaps,
    Decay,
    SliceLength,
    LoopLength,
    LoopOffset,
    Percussive,
    GrainSize,
    Crossfade,
}

/// The settings of `mode`.
pub fn of(mode: FlexMode) -> &'static [Setting] {
    use Setting::*;
    match mode {
        FlexMode::Slicing => &[FillGaps, Decay, SliceLength],
        FlexMode::Rhythmic => &[LoopLength, LoopOffset, Decay],
        FlexMode::Monophonic => &[Percussive],
        FlexMode::Tempophone => &[GrainSize, Crossfade],
        FlexMode::Polyphonic | FlexMode::Speed => &[],
    }
}

impl Setting {
    pub fn label(self) -> &'static str {
        match self {
            Self::FillGaps => tr("Fill Gaps"),
            Self::Decay => tr("Decay"),
            Self::SliceLength => tr("Slice Length"),
            Self::LoopLength => tr("Loop Length"),
            Self::LoopOffset => tr("Loop Offset"),
            Self::Percussive => tr("Percussive"),
            Self::GrainSize => tr("Grain Size"),
            Self::Crossfade => tr("Crossfade"),
        }
    }

    /// Whether it is on or off, not a figure.
    pub fn switch(self) -> bool {
        matches!(self, Self::FillGaps | Self::Percussive)
    }

    /// The least and greatest figure shown.
    pub fn range(self) -> (f32, f32) {
        match self {
            Self::Decay | Self::Crossfade => (0.0, 100.0),
            Self::SliceLength => (10.0, 100.0),
            Self::LoopLength => (10.0, 500.0),
            Self::LoopOffset => (0.0, 200.0),
            Self::GrainSize => (5.0, 250.0),
            Self::FillGaps | Self::Percussive => (0.0, 1.0),
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Decay | Self::SliceLength | Self::Crossfade => " %",
            Self::LoopLength | Self::LoopOffset | Self::GrainSize => " ms",
            Self::FillGaps | Self::Percussive => "",
        }
    }

    /// The figure shown: a percentage or milliseconds (1 for a switch that is on).
    pub fn get(self, p: &FlexParams) -> f32 {
        match self {
            Self::FillGaps => f32::from(u8::from(p.fill_gaps)),
            Self::Decay => p.decay * 100.0,
            Self::SliceLength => p.slice_length * 100.0,
            Self::LoopLength => p.loop_length * 1000.0,
            Self::LoopOffset => p.loop_offset * 1000.0,
            Self::Percussive => f32::from(u8::from(p.percussive)),
            Self::GrainSize => p.grain * 1000.0,
            Self::Crossfade => p.grain_crossfade * 100.0,
        }
    }

    pub fn put(self, p: &mut FlexParams, shown: f32) {
        match self {
            Self::FillGaps => p.fill_gaps = shown > 0.5,
            Self::Decay => p.decay = shown / 100.0,
            Self::SliceLength => p.slice_length = shown / 100.0,
            Self::LoopLength => p.loop_length = shown / 1000.0,
            Self::LoopOffset => p.loop_offset = shown / 1000.0,
            Self::Percussive => p.percussive = shown > 0.5,
            Self::GrainSize => p.grain = shown / 1000.0,
            Self::Crossfade => p.grain_crossfade = shown / 100.0,
        }
    }
}

/// The region's Flex mode and settings.
pub fn params(p: &Project, (t, r): (usize, usize)) -> Option<(FlexMode, FlexParams)> {
    let f = crate::flex_edit::audio_of(p, t, r)?.flex.as_ref()?;
    Some((f.mode, f.params))
}

/// Gives the region's Flex edit the settings, kept in range.
pub fn set(p: &mut Project, (t, r): (usize, usize), params: FlexParams) {
    let region = &mut p.tracks[t].regions[r];
    let Some(f) = region.audio.as_mut().and_then(|a| a.flex.as_mut()) else {
        return;
    };
    if params.clamped() != f.params {
        f.params = params.clamped();
        p.song_rev += 1;
    }
}
