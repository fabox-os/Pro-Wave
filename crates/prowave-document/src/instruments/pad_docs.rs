//! A track's Drum Machine in a project file: the 48 pads and their Quick Samplers, and what
//! carries the pads' channel strips where the file holds no track for them (a library patch, or
//! a project from before pads had tracks of their own).

use prowave_engine::drum_machine::{key_of, PadKind, PadSettings, PADS};
use prowave_engine::sampler::{dial, FilterMode};
use prowave_project::{DrumsDoc, PadDoc, PadSendDoc, ProjectDoc};

use super::docs::{sampler_doc, sampler_of};
use super::quick::{QuickDef, QuickMode};
use crate::drum_kit::{pad_sampler, DrumsUse};
use crate::model::{Project, SamplerUse, SendSlot};
use crate::sampler_load::SamplerSource;

/// The sends a pad's strip had in a file.
const PAD_SENDS: usize = 2;

/// A track's Drum Machine as the file keeps it.
pub fn drums_doc(d: &DrumsUse) -> DrumsDoc {
    DrumsDoc {
        pads: d
            .pads
            .iter()
            .map(|p| {
                let s = &p.settings;
                PadDoc {
                    kind: s.kind.name().to_string(),
                    tune: s.tune,
                    decay: s.decay,
                    tone: s.tone,
                    choke: s.choke,
                    attack_ms: s.attack_ms,
                    filter: s.filter.map_or_else(String::new, |f| f.name().into()),
                    cutoff_hz: s.cutoff_hz,
                    resonance: s.resonance,
                    sample: p.sample().map(|s| s.to_string_lossy().into_owned()),
                    sampler: p.sampler.as_deref().map(|s| Box::new(sampler_doc(s))),
                    ..PadDoc::default()
                }
            })
            .collect(),
    }
}

/// The Drum Machine a file describes: pads that are missing from the file start as the starting
/// kit's, an unknown drum is the starting kit's pad too, and every setting is put into range.
pub fn drums_of(d: &DrumsDoc) -> DrumsUse {
    let mut kit = DrumsUse::new();
    for (i, (pad, saved)) in kit.pads.iter_mut().zip(&d.pads).enumerate() {
        let Some(kind) = PadKind::from_name(&saved.kind) else {
            continue;
        };
        pad.settings = PadSettings {
            kind,
            tune: saved.tune,
            decay: saved.decay,
            tone: saved.tone,
            attack_ms: saved.attack_ms,
            choke: saved.choke,
            filter: FilterMode::from_name(&saved.filter),
            cutoff_hz: saved.cutoff_hz,
            resonance: saved.resonance,
        }
        .clamped();
        if kind == PadKind::Sample {
            pad.sampler = saved
                .sampler
                .as_deref()
                .and_then(sampler_of)
                .filter(|s| matches!(s.source, SamplerSource::Quick(_)))
                .or_else(|| older_sampler(i, saved))
                .map(Box::new);
        }
    }
    kit
}

/// The Quick Sampler for a sample pad of a file from before pads had one: the same part of the
/// sound, played the same way, with its envelope and filter. The trim was kept in fractions of
/// the sound, so the file is read for its length; a sound that cannot be read keeps the whole.
fn older_sampler(pad: usize, saved: &PadDoc) -> Option<SamplerUse> {
    let path = saved
        .sample
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let mut used = pad_sampler(pad, path.into());
    let frames = crate::sampler_load::load_sample(std::path::Path::new(path), false)
        .map_or(0, |s| u32::try_from(s.frames.len()).unwrap_or(u32::MAX));
    let part = |v: f32, or: f32| f64::from(if v.is_finite() { v.clamp(0.0, 1.0) } else { or });
    let (start, mut end) = (part(saved.start, 0.0), part(saved.end, 1.0));
    if end <= start {
        end = 1.0;
    }
    // A Length below 1 played only that much of the part.
    if saved.decay.is_finite() && saved.decay < 1.0 {
        end = start + (end - start) * f64::from(saved.decay.max(0.2));
    }
    let frame = |f: f64| (f * f64::from(frames)).round() as u32;
    let to = |f: f64| if f >= 1.0 { 0 } else { frame(f) };
    if let SamplerSource::Quick(q) = &mut used.source {
        **q = QuickDef {
            mode: if saved.gate {
                QuickMode::Classic
            } else {
                QuickMode::OneShot
            },
            start: frame(start),
            end: to(end),
            looped: saved.gate && saved.looped,
            loop_start: frame(part(saved.loop_start, 0.0)),
            loop_end: to(part(saved.loop_end, 1.0)),
            reverse: saved.reverse,
            ..(**q).clone()
        };
        debug_assert_eq!(q.root, key_of(pad));
    }
    used.params[dial::ATTACK] = saved.attack_ms;
    used.params[dial::RELEASE] = saved.release_ms;
    used.params = prowave_engine::sampler::clamp(used.params);
    let filter = &mut used.settings.filter;
    if let Some(mode) = FilterMode::from_name(&saved.filter) {
        (filter.on, filter.mode) = (true, mode);
        filter.cutoff_hz = saved.cutoff_hz.clamp(20.0, 20_000.0);
        filter.resonance = saved.resonance.clamp(0.0, 1.0);
    } else if saved.tone < 0.999 {
        // A sample's Tone was a low-pass.
        (filter.on, filter.mode) = (true, FilterMode::LowPass);
        filter.cutoff_hz = 200.0 * 100f32.powf(saved.tone.clamp(0.0, 1.0));
    }
    Some(used)
}

/// The pads' strips of the Drum Machine on track `parent`, if it is one.
pub fn strips_of(p: &Project, parent: usize) -> Option<DrumsDoc> {
    let mut doc = drums_doc(p.tracks.get(parent)?.drums.as_ref()?);
    strips_into(p, parent, &mut doc);
    Some(doc)
}

/// Writes the strips of the pads' tracks of the Drum Machine on track `parent` into `doc`, for a
/// file that holds only that one track.
pub fn strips_into(p: &Project, parent: usize, doc: &mut DrumsDoc) {
    for (track, pad) in p.pad_tracks(parent) {
        let (Some(t), Some(saved)) = (p.tracks.get(track), doc.pads.get_mut(pad)) else {
            continue;
        };
        saved.level_db = t.volume_db;
        saved.pan = t.pan;
        saved.mute = t.mute;
        saved.solo = t.solo;
        saved.sends = t
            .sends
            .iter()
            .filter_map(|s| {
                s.bus.map(|bus| PadSendDoc {
                    bus,
                    level: s.level,
                })
            })
            .take(PAD_SENDS)
            .collect();
        saved.inserts = t
            .inserts
            .iter()
            .map(crate::project_io::insert_doc)
            .collect();
    }
}

/// Gives the pads' tracks of the Drum Machine on track `parent` the strips `doc` holds. A bus a
/// pad sends to gets an Aux strip to play it when it has none.
pub fn strips_from(p: &mut Project, parent: usize, doc: &DrumsDoc) {
    let tracks: Vec<(usize, usize)> = p.pad_tracks(parent).collect();
    let mut buses = Vec::new();
    for (track, pad) in tracks {
        let (Some(t), Some(saved)) = (p.tracks.get_mut(track), doc.pads.get(pad)) else {
            continue;
        };
        let finite = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
        t.volume_db = finite(saved.level_db, -96.0, 6.0);
        t.pan = finite(saved.pan, -1.0, 1.0);
        (t.mute, t.solo) = (saved.mute, saved.solo);
        t.inserts = crate::project_io::inserts_from_fx_docs(&saved.inserts)
            .into_iter()
            .take(prowave_engine::MAX_INSERTS)
            .collect();
        t.sends = saved
            .sends
            .iter()
            .take(PAD_SENDS)
            .filter(|s| (1..=prowave_engine::MAX_BUSES as u16).contains(&s.bus))
            .map(|s| SendSlot {
                bus: Some(s.bus),
                level: finite(s.level, 0.0, 1.0),
                pre: false,
                tap: Default::default(),
            })
            .collect();
        buses.extend(t.sends.iter().filter_map(|s| s.bus));
    }
    for bus in buses {
        p.add_aux_for_bus(bus);
    }
}

/// Puts the nesting of a loaded project right and gives its Drum Machines their pads' tracks.
/// A file from before pads had tracks kept the pads' strips with the kit: the tracks made for
/// them take those.
pub fn build_tracks(p: &mut Project, doc: &ProjectDoc) {
    // A hand-edited file cannot nest tracks deeper than the folders above them allow.
    p.normalize_nesting();
    for t in &mut p.tracks {
        t.pad = t.pad.filter(|&pad| usize::from(pad) < PADS);
    }
    // A track of the file is still at its place: nothing has been added yet.
    let without: Vec<usize> = (0..p.tracks.len())
        .filter(|&i| {
            p.tracks[i].drums.is_some() && p.tracks.get(i + 1).is_none_or(|t| t.pad.is_none())
        })
        .collect();
    p.make_drum_stacks();
    // Each stack has a bus of its own, which finds it again after tracks were added.
    let older: Vec<(u16, &DrumsDoc)> = without
        .into_iter()
        .filter_map(|i| {
            let kit = doc.tracks.get(i)?.drums.as_ref()?;
            Some((p.tracks[i].aux_bus, kit))
        })
        .collect();
    p.sync_pad_tracks();
    for (bus, kit) in older {
        let stack = p
            .tracks
            .iter()
            .position(|t| crate::drum_tracks::is_drum_stack(t) && t.aux_bus == bus);
        if let Some(stack) = stack {
            strips_from(p, stack, kit);
        }
    }
}

#[cfg(test)]
mod tests;
