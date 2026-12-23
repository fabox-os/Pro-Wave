//! The Quick Sampler window of a Drum Machine pad (Logic: each pad of Drum Machine Designer is a
//! Quick Sampler): the Quick Sampler window on the pad's own sampler, with the pad's Tune.
pub use crate::model::Project;
use crate::ViewState;
use std::path::Path;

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
