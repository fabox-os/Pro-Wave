//! Files dropped on the program while an instrument window is open go into that instrument.
use super::{open_sampler, patch, sampler_window, set_sampler};
use crate::inspector::instrument::AUDIO_TYPES;
use crate::model::{Project, TrackKind};
use crate::ViewState;
use std::path::Path;

/// Whether `path` names a file the samplers can decode, by its extension.
pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_TYPES.iter().any(|a| a.eq_ignore_ascii_case(e)))
}

/// Puts a dropped file into the open instrument window's instrument. Returns whether it was
/// taken (otherwise it is imported as usual).
pub fn drop_file(p: &mut Project, s: &mut ViewState, path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext == patch::EXTENSION {
        let ti = s.instruments.sampler.unwrap_or(p.selected_track);
        let midi = p
            .tracks
            .get(ti)
            .is_some_and(|t| t.kind == TrackKind::Instrument);
        if midi {
            match patch::load(path) {
                Ok(sampler) => {
                    set_sampler(p, ti, sampler);
                    open_sampler(p, s, ti);
                }
                Err(e) => s.status = Some(e),
            }
        }
        return midi;
    }
    if let Some((ti, pad)) = s.instruments.pad_quick.filter(|_| is_audio(path)) {
        super::pad_quick::load(p, s, ti, pad, path);
        return true;
    }
    if let Some(ti) = s.instruments.quick.filter(|_| is_audio(path)) {
        super::quick_window::load(p, s, ti, path);
        return true;
    }
    if let Some(ti) = s.instruments.sampler {
        return sampler_window::drop_file(p, s, ti, path, &ext);
    }
    if let Some(ti) = s.show_drum_machine.filter(|_| is_audio(path)) {
        return crate::drum_kit::window::drop_sample(p, s, ti, path);
    }
    false
}
