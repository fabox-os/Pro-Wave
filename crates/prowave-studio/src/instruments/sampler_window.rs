//! The Sampler window (Logic: Sampler): the zone and group editor, the sound settings and the
//! modulation matrix, with the buttons that load instruments and keep patches.
use super::map_view;
use super::mapping::Mapping;
use crate::model::SamplerUse;
use crate::sampler_load::mapping_of;
use crate::sampler_load::SamplerSource;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Mapping,
    Sound,
    Modulation,
}

/// What the window remembers that is not part of the instrument.
#[derive(Default)]
pub struct Editor {
    pub tab: Tab,
    pub group: usize,
    pub zone: Option<usize>,
    pub drag: Option<map_view::Drag>,
    /// The zones of the instrument as its file describes them, while it has not been edited.
    base: Option<(SamplerSource, Result<Arc<Mapping>, String>)>,
}

impl Editor {
    /// The zones shown for `sampler`: the edited ones, else the file's (read once).
    pub fn zones(&mut self, sampler: &SamplerUse) -> Result<Arc<Mapping>, String> {
        if let Some(edit) = &sampler.edit {
            return Ok(edit.clone());
        }
        match &self.base {
            Some((source, zones)) if *source == sampler.source => zones.clone(),
            _ => {
                let zones = mapping_of(&sampler.source).map(Arc::new);
                self.base = Some((sampler.source.clone(), zones.clone()));
                zones
            }
        }
    }
}

/// Keeps `mapping` as the edited zones of `sampler`. An edited Quick Sampler becomes an
/// ordinary Sampler: its modes no longer describe it.
pub fn keep(sampler: &mut SamplerUse, mapping: Mapping) {
    if matches!(sampler.source, SamplerSource::Quick(_)) {
        sampler.source = SamplerSource::Custom(sampler.source.name());
    }
    sampler.edit = Some(Arc::new(mapping));
}
