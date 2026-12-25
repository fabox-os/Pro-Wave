//! The Deepwater window: the sub bass of a track (Inspector > Instrument > Deepwater). Which
//! dials it shows and how they read; both interfaces draw it.
use crate::model::DeepwaterUse;
use prowave_engine::deepwater::{
    DeepwaterParam, DEEPWATER_DECAY, DEEPWATER_GLIDE, DEEPWATER_HIGH_PASS, DEEPWATER_PARAMS,
    DEEPWATER_RELEASE, DEEPWATER_SUSTAIN,
};

/// The files a one-shot is read from.
pub const SAMPLE_TYPES: &[&str] = &["wav", "aif", "aiff", "flac", "mp3", "ogg"];

/// Parameters that read better on a logarithmic slider.
pub fn logarithmic(index: usize) -> bool {
    matches!(
        index,
        DEEPWATER_DECAY | DEEPWATER_RELEASE | DEEPWATER_HIGH_PASS
    )
}

/// Parameters that move by whole figures.
pub fn whole(index: usize) -> bool {
    index == DEEPWATER_GLIDE
}

/// The dials the window shows of `deep`. Sustain holds a one-shot's tail: there is nothing to
/// hold without one.
pub fn dials(deep: &DeepwaterUse) -> impl Iterator<Item = (usize, &'static DeepwaterParam)> {
    let synth = deep.sample.is_none();
    DEEPWATER_PARAMS
        .iter()
        .enumerate()
        .filter(move |(i, _)| !(*i == DEEPWATER_SUSTAIN && synth))
}

/// The name of the sound: the one-shot's file, or the synthesizer.
pub fn source_name(deep: &DeepwaterUse) -> String {
    deep.sample
        .as_deref()
        .and_then(|f| std::path::Path::new(f).file_name())
        .map_or_else(
            || crate::i18n::tr("Synthesizer").to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
}
