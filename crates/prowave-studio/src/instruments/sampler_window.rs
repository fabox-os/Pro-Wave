//! The Sampler window (Logic: Sampler): the zone and group editor, the sound settings and the
//! modulation matrix, with the buttons that load instruments and keep patches.
use super::map_view;
use super::mapping::Mapping;
use super::{patch, set_sampler};
use crate::model::Project;
use crate::model::SamplerUse;
use crate::sampler_load::mapping_of;
use crate::sampler_load::SamplerSource;
use crate::ViewState;
use std::path::Path;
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

/// Loads an SFZ or EXS instrument on track `ti`.
pub fn load_instrument(p: &mut Project, s: &mut ViewState, ti: usize, path: &Path) {
    let exs = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exs"));
    let source = if exs {
        SamplerSource::Exs(path.to_path_buf())
    } else {
        SamplerSource::Sfz(path.to_path_buf())
    };
    set_sampler(p, ti, super::import::new_sampler(source));
    s.instruments.editor.zone = None;
    s.instruments.editor.group = 0;
    s.instruments.error = None;
}

/// Load Patch: the Sampler patch at `path` on track `ti`.
pub fn load_patch(p: &mut Project, s: &mut ViewState, ti: usize, path: &Path) {
    match patch::load(path) {
        Ok(loaded) => {
            set_sampler(p, ti, loaded);
            s.instruments.editor.zone = None;
            s.instruments.error = None;
        }
        Err(e) => s.instruments.error = Some(e),
    }
}

/// Whether Revert Zones applies: the zones of a file were edited.
pub fn can_revert(sampler: &SamplerUse) -> bool {
    let from_file = matches!(
        sampler.source,
        SamplerSource::Sfz(_) | SamplerSource::Exs(_) | SamplerSource::Audio { .. }
    );
    from_file && sampler.edit.is_some()
}

/// A file dropped while the window is open: an instrument replaces the Sampler's, a sound
/// becomes a zone.
pub fn drop_file(p: &mut Project, s: &mut ViewState, ti: usize, path: &Path, ext: &str) -> bool {
    if ext == "sfz" || ext == "exs" {
        load_instrument(p, s, ti, path);
        return true;
    }
    if !super::is_audio(path) {
        return false;
    }
    let Some(sampler) = p.tracks.get_mut(ti).and_then(|t| t.sampler.as_mut()) else {
        return false;
    };
    let Ok(zones) = s.instruments.editor.zones(sampler) else {
        return false;
    };
    let mut edited = (*zones).clone();
    let added = edited.add_files(&[path.to_path_buf()], s.instruments.editor.group);
    s.instruments.editor.zone = Some(added.start).filter(|z| *z < edited.zones.len());
    keep(sampler, edited);
    true
}
