//! The Quick Sampler window of a Drum Machine pad (Logic: each pad of Drum Machine Designer is a
//! Quick Sampler): the Quick Sampler window on the pad's own sampler, with the pad's Tune.
use super::quick_window::View;
use crate::drum_kit::{pad_sampler, DrumsUse};
pub use crate::model::Project;
use crate::model::SamplerUse;
use crate::ViewState;
use prowave_engine::drum_machine::{PadKind, PADS};
use std::path::{Path, PathBuf};

/// Opens the window of pad `pad` of the Drum Machine on track `ti`.
pub fn open(s: &mut ViewState, ti: usize, pad: usize) {
    s.instruments.pad_quick = Some((ti, pad.min(PADS - 1)));
    s.instruments.pad_quick_view = View::default();
    s.instruments.error = None;
}

/// The Quick Sampler the window of pad `pad` shows: the pad's, or an empty one.
pub fn sampler_of(kit: &DrumsUse, pad: usize) -> Box<SamplerUse> {
    kit.pads
        .get(pad)
        .filter(|shown| shown.settings.kind == PadKind::Sample)
        .and_then(|shown| shown.sampler.clone())
        .unwrap_or_else(|| Box::new(pad_sampler(pad, PathBuf::new())))
}

/// Puts what the window changed back on the pad: `kit` and `current` are the kit and sampler
/// it was shown with, `next` and `tune` what it left. A file loaded or recorded meanwhile, or
/// slices spread, have already changed the kit, which then stays.
pub fn keep(
    p: &mut Project,
    ti: usize,
    pad: usize,
    kit: &DrumsUse,
    current: &SamplerUse,
    next: &SamplerUse,
    tune: f32,
) {
    if p.tracks.get(ti).and_then(|t| t.drums.as_ref()) != Some(kit) {
        return;
    }
    let mut edited = kit.clone();
    let Some(target) = edited.pads.get_mut(pad) else {
        return;
    };
    target.settings.tune = tune;
    if next != current {
        target.sampler = Some(Box::new(next.clone()));
    }
    if edited != *kit {
        p.set_drums(ti, edited);
    }
}

/// Puts the sound at `path` on the pad, which becomes a sample pad: the trim, loop and slices
/// start again, the channel strip stays.
pub fn load(p: &mut Project, s: &mut ViewState, ti: usize, pad: usize, path: &Path) {
    let Some(mut kit) = p.tracks.get(ti).and_then(|t| t.drums.clone()) else {
        return;
    };
    let Some(target) = kit.pads.get_mut(pad) else {
        return;
    };
    match crate::drum_kit::check_sample(path) {
        Ok(()) => {
            target.set_sound(pad, path);
            p.set_drums(ti, kit);
            s.instruments.waves.forget(path);
            s.instruments.error = None;
        }
        Err(e) => s.instruments.error = Some(e),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
