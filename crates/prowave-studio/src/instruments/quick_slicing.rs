//! The Quick Sampler's Slice mode: cutting the sound at transients or beats, playing the slices
//! and spreading them over Drum Machine pads.
use super::quick::QuickMode;
use super::quick_window::Host;
use crate::drum_kit::DrumsUse;
use crate::i18n::tr;
pub use crate::model::Project;
use crate::model::SamplerUse;
pub use crate::model::TrackKind;
use crate::sampler_load::SamplerSource;
use crate::ViewState;
use prowave_engine::drum_machine::key_of;
use prowave_engine::drum_machine::PadKind;
use prowave_engine::drum_machine::PADS;

/// Puts the slices of `sampler`, whose file has `len` frames, on drum pads: from a pad's window
/// onto that pad and the ones after it, else onto the first pads of a new Drum Machine track.
pub fn to_pads(p: &mut Project, s: &mut ViewState, host: Host, sampler: &SamplerUse, len: u32) {
    match host {
        Host::Pad { track, pad } => {
            let Some(mut kit) = p.tracks.get(track).and_then(|t| t.drums.clone()) else {
                return;
            };
            spread(&mut kit, pad, sampler, len);
            p.set_drums(track, kit);
        }
        Host::Track(ti) => {
            let mut kit = DrumsUse::new();
            for pad in &mut kit.pads {
                pad.settings = PadKind::Empty.settings();
            }
            spread(&mut kit, 0, sampler, len);
            let name = p
                .tracks
                .get(ti)
                .map_or_else(String::new, |t| t.name.clone());
            let new = p.add_track(TrackKind::Instrument);
            if let Some(t) = p.tracks.get_mut(new) {
                t.name = format!("{name} {}", tr("Slices"));
                t.drums = Some(kit);
            }
            s.show_drum_machine = Some(new);
        }
    }
}

/// Gives pad `first` and the ones after it a One Shot of one slice of `sampler` each, with the
/// sampler's dials, filter and modulation. What does not fit on the pads is left.
pub fn spread(kit: &mut DrumsUse, first: usize, sampler: &SamplerUse, len: u32) {
    let SamplerSource::Quick(q) = &sampler.source else {
        return;
    };
    let end = if q.end == 0 { len } else { q.end.min(len) };
    let points = q.slice_points();
    for (i, (pad, &from)) in kit.pads.iter_mut().skip(first).zip(&points).enumerate() {
        let to = points.get(i + 1).copied().unwrap_or(end);
        let index = (first + i).min(PADS - 1);
        let mut slice = (**q).clone();
        slice.mode = QuickMode::OneShot;
        (slice.start, slice.end) = (from, if to >= len { 0 } else { to });
        (slice.looped, slice.loop_start, slice.loop_end) = (false, 0, 0);
        slice.slices.clear();
        (slice.root, slice.slice_key) = (key_of(index), key_of(index));
        if pad.settings.kind != PadKind::Sample {
            pad.settings = PadKind::Sample.settings();
        }
        let mut own = sampler.clone();
        own.source = SamplerSource::Quick(Box::new(slice));
        own.edit = None;
        pad.sampler = Some(Box::new(own));
    }
}
