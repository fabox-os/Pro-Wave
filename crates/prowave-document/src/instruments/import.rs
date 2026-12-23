//! Loading an instrument file into a new Sampler, with the settings the file names (Logic:
//! choosing an instrument in the Sampler).

use super::{exs_settings, sfz};
use crate::model::SamplerUse;
use crate::sampler_load::SamplerSource;

/// A new Sampler playing `source`, with the filter, envelopes, LFOs and modulation its file
/// names.
pub fn new_sampler(source: SamplerSource) -> SamplerUse {
    let settings = match &source {
        SamplerSource::Sfz(path) => sfz::settings(path),
        SamplerSource::Exs(path) => prowave_exs::load(path)
            .ok()
            .and_then(|i| exs_settings::settings(&i)),
        _ => None,
    };
    let mut sampler = SamplerUse::new(source);
    if let Some(settings) = settings {
        sampler.settings = settings;
    }
    sampler
}
