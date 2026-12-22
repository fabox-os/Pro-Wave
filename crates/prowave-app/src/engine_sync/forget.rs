//! One instrument plays a track at a time. What the engine was sent for the others is forgotten,
//! so an instrument chosen again is sent again.

use super::EngineSync;

/// The kind of instrument that was just sent to a track.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Playing {
    Synth,
    Kit,
    Drums,
    Deepwater,
    Sampler,
    Hosted,
}

impl EngineSync {
    /// Drops what is remembered of every instrument of track `i` but `keep`.
    pub(super) fn forget_others(&mut self, i: usize, keep: Playing) {
        if keep != Playing::Synth {
            self.synths.forget(i);
        }
        if keep != Playing::Kit {
            self.kits.forget(i);
        }
        if keep != Playing::Hosted {
            self.hosted.forget(i);
        }
        if keep != Playing::Drums {
            if let Some(slot) = self.drum_kits.get_mut(i) {
                *slot = None;
            }
            self.drum_jobs.remove(&i);
        }
        if keep != Playing::Deepwater {
            self.forget_deepwater(i);
        }
        if keep != Playing::Sampler {
            if let Some(slot) = self.samplers.get_mut(i) {
                *slot = None;
            }
            self.sampler_jobs.remove(&i);
        }
        if let Some(slot) = self.soundfonts.get_mut(i) {
            *slot = None;
        }
        if let Some(slot) = self.pianos.get_mut(i) {
            *slot = None;
        }
    }
}
