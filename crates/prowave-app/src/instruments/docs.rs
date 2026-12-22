//! The sampled and drum instruments as a project file (and a Sampler patch) keeps them, and
//! back. What comes from a file is put into range; unknown names fall back to the defaults.

use std::path::PathBuf;
use std::sync::Arc;

use prowave_engine::drum_machine::{PadKind, PadSend, PadSettings, PAD_SENDS};
use prowave_engine::drumkit::{KitSettings, PieceSettings};
use prowave_engine::sampler::{
    CcRange, EnvSettings, FilterMode, LfoShape, LoopMode, ModDest, ModSlot, ModSource,
    SamplerSettings,
};
use prowave_project::{
    DrumsDoc, KitDoc, LfoDoc, MappingDoc, ModSlotDoc, PadDoc, PadSendDoc, PieceDoc, QuickDoc,
    SamplerDoc, SamplerSettingsDoc, ZoneDoc, ZoneGroupDoc,
};

use super::mapping::{Group, Mapping, ZoneDef, MAX_GROUPS};
use super::quick::{QuickDef, QuickMode, MAX_SLICES};
use crate::drum_kit::{DrumsUse, MAX_PAD_INSERTS};
use crate::model::SamplerUse;
use crate::sampler_load::SamplerSource;

fn path_string(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

/// An envelope as the file lists it: attack, decay, sustain and release.
fn stages(e: &EnvSettings) -> [f32; 4] {
    [e.attack, e.decay, e.sustain, e.release]
}

fn set_stages(e: &mut EnvSettings, stages: [f32; 4], hold: f32) {
    [e.attack, e.decay, e.sustain, e.release] = stages;
    e.hold = hold;
}

fn settings_doc(s: &SamplerSettings) -> SamplerSettingsDoc {
    SamplerSettingsDoc {
        filter_on: s.filter.on,
        filter_mode: s.filter.mode.name().into(),
        four_pole: s.filter.four_pole,
        cutoff_hz: s.filter.cutoff_hz,
        resonance: s.filter.resonance,
        key_track: s.filter.key_track,
        env2: stages(&s.env2),
        env3: Some(stages(&s.env3)),
        holds: [s.env2.hold, s.env3.hold],
        lfos: s
            .lfos
            .iter()
            .map(|l| LfoDoc {
                shape: l.shape.name().into(),
                rate_hz: l.rate_hz,
                delay: l.delay,
                fade: l.fade,
                key_sync: l.key_sync,
            })
            .collect(),
        matrix: s
            .matrix
            .iter()
            .map(|m| ModSlotDoc {
                source: m.source.name().into(),
                via: m.via.name().into(),
                dest: m.dest.name().into(),
                amount: m.amount,
            })
            .collect(),
        voices: s.voices,
        bend_range: s.bend_range,
    }
}

fn settings_of(d: &SamplerSettingsDoc) -> SamplerSettings {
    let mut s = SamplerSettings::default();
    s.filter.on = d.filter_on;
    s.filter.mode = FilterMode::from_name(&d.filter_mode).unwrap_or_default();
    s.filter.four_pole = d.four_pole;
    s.filter.cutoff_hz = d.cutoff_hz;
    s.filter.resonance = d.resonance;
    s.filter.key_track = d.key_track;
    set_stages(&mut s.env2, d.env2, d.holds[0]);
    if let Some(env3) = d.env3 {
        set_stages(&mut s.env3, env3, d.holds[1]);
    }
    for (lfo, l) in s.lfos.iter_mut().zip(&d.lfos) {
        lfo.shape = LfoShape::from_name(&l.shape).unwrap_or_default();
        lfo.rate_hz = l.rate_hz;
        lfo.delay = l.delay;
        lfo.fade = l.fade;
        lfo.key_sync = l.key_sync;
    }
    for (slot, m) in s.matrix.iter_mut().zip(&d.matrix) {
        *slot = ModSlot {
            source: ModSource::from_name(&m.source).unwrap_or_default(),
            via: ModSource::from_name(&m.via).unwrap_or_default(),
            dest: ModDest::from_name(&m.dest).unwrap_or_default(),
            amount: m.amount,
        };
    }
    s.voices = d.voices;
    s.bend_range = d.bend_range;
    s.clamped()
}

const LOOP_NAMES: [(LoopMode, &str); 4] = [
    (LoopMode::NoLoop, "none"),
    (LoopMode::OneShot, "one_shot"),
    (LoopMode::Continuous, "continuous"),
    (LoopMode::Sustain, "sustain"),
];

pub fn mapping_doc(m: &Mapping) -> MappingDoc {
    MappingDoc {
        groups: m
            .groups
            .iter()
            .map(|g| ZoneGroupDoc {
                name: g.name.clone(),
                volume_db: g.volume_db,
                pan: g.pan,
                tune_cents: g.tune_cents,
                cutoff_oct: g.cutoff_oct,
                mute: g.mute,
            })
            .collect(),
        zones: m
            .zones
            .iter()
            .map(|z| ZoneDoc {
                path: path_string(&z.path),
                group: z.group as u32,
                key_low: z.key_low,
                key_high: z.key_high,
                vel_low: z.vel_low,
                vel_high: z.vel_high,
                root_key: z.root_key,
                tune_cents: z.tune_cents,
                pitch_track: z.pitch_track,
                volume_db: z.volume_db,
                pan: z.pan,
                loop_mode: LOOP_NAMES
                    .iter()
                    .find(|(m, _)| *m == z.loop_mode)
                    .map_or("none", |(_, n)| n)
                    .into(),
                loop_start: z.loop_start,
                loop_end: z.loop_end,
                start: z.start,
                end: z.end,
                reverse: z.reverse,
                attack: z.attack,
                hold: z.hold,
                decay: z.decay,
                sustain: z.sustain,
                release: z.release,
                seq_length: z.seq_length,
                seq_position: z.seq_position,
                choke: z.choke,
                off_by: z.off_by,
                cc: z.cc.map(|c| [c.number, c.low, c.high]),
            })
            .collect(),
    }
}

pub fn mapping_of(d: &MappingDoc) -> Mapping {
    let mut m = Mapping {
        groups: d
            .groups
            .iter()
            .take(MAX_GROUPS)
            .map(|g| Group {
                name: g.name.chars().take(80).collect(),
                volume_db: g.volume_db,
                pan: g.pan,
                tune_cents: g.tune_cents,
                cutoff_oct: g.cutoff_oct,
                mute: g.mute,
            })
            .collect(),
        zones: d
            .zones
            .iter()
            .take(prowave_engine::sampler::MAX_ZONES)
            .map(|z| ZoneDef {
                path: PathBuf::from(&z.path),
                group: z.group as usize,
                key_low: z.key_low,
                key_high: z.key_high,
                vel_low: z.vel_low,
                vel_high: z.vel_high,
                root_key: z.root_key,
                tune_cents: z.tune_cents,
                pitch_track: z.pitch_track,
                volume_db: z.volume_db,
                pan: z.pan,
                loop_mode: LOOP_NAMES
                    .iter()
                    .find(|(_, n)| *n == z.loop_mode)
                    .map_or(LoopMode::NoLoop, |(m, _)| *m),
                loop_start: z.loop_start,
                loop_end: z.loop_end,
                start: z.start,
                end: z.end,
                reverse: z.reverse,
                attack: z.attack,
                hold: z.hold,
                decay: z.decay,
                sustain: z.sustain,
                release: z.release,
                seq_length: z.seq_length,
                seq_position: z.seq_position,
                choke: z.choke,
                off_by: z.off_by,
                cc: z
                    .cc
                    .map(|[number, low, high]| CcRange { number, low, high }),
            })
            .collect(),
    };
    m.sanitize();
    m
}

fn quick_doc(q: &QuickDef) -> QuickDoc {
    QuickDoc {
        mode: q.mode.name().into(),
        start: q.start,
        end: q.end,
        loop_start: q.loop_start,
        loop_end: q.loop_end,
        reverse: q.reverse,
        slices: q.slices.clone(),
        slice_key: q.slice_key,
    }
}

/// A track's Sampler as the file keeps it.
pub fn sampler_doc(s: &SamplerUse) -> SamplerDoc {
    let (root_key, looped) = match &s.source {
        SamplerSource::Audio { root, looped, .. } => (*root, *looped),
        SamplerSource::Quick(q) => (q.root, q.looped),
        _ => (60, false),
    };
    SamplerDoc {
        kind: s.source.kind().to_string(),
        path: path_string(s.source.path()),
        root_key,
        looped,
        params: s.params.to_vec(),
        name: match &s.source {
            SamplerSource::Custom(name) => name.clone(),
            _ => String::new(),
        },
        settings: (s.settings != SamplerSettings::default()).then(|| settings_doc(&s.settings)),
        mapping: s.edit.as_deref().map(mapping_doc),
        quick: match &s.source {
            SamplerSource::Quick(q) => Some(quick_doc(q)),
            _ => None,
        },
    }
}

/// The Sampler a file describes: nothing for an unknown kind, or a kind that needs a file
/// without one. The dials are put into range (missing ones start at their defaults).
pub fn sampler_of(d: &SamplerDoc) -> Option<SamplerUse> {
    let path = PathBuf::from(d.path.trim());
    let source = match d.kind.as_str() {
        "custom" => {
            let name: String = d.name.chars().take(80).collect();
            SamplerSource::Custom(name)
        }
        // A Quick Sampler may still be waiting for its sound.
        _ if d.path.trim().is_empty() && d.kind != "quick" => return None,
        "sfz" => SamplerSource::Sfz(path),
        "exs" => SamplerSource::Exs(path),
        "audio" => SamplerSource::Audio {
            path,
            root: d.root_key.min(127),
            looped: d.looped,
        },
        "quick" => {
            let q = d.quick.clone().unwrap_or_default();
            let mut slices = q.slices;
            slices.truncate(MAX_SLICES);
            SamplerSource::Quick(Box::new(QuickDef {
                path,
                mode: QuickMode::from_name(&q.mode).unwrap_or_default(),
                start: q.start,
                end: q.end,
                root: d.root_key.min(127),
                looped: d.looped,
                loop_start: q.loop_start,
                loop_end: q.loop_end,
                reverse: q.reverse,
                slices,
                slice_key: q.slice_key.min(127),
            }))
        }
        _ => return None,
    };
    let mut params = prowave_engine::sampler::defaults();
    for (slot, v) in params.iter_mut().zip(&d.params) {
        *slot = *v;
    }
    Some(SamplerUse {
        source,
        params: prowave_engine::sampler::clamp(params),
        settings: d.settings.as_ref().map(settings_of).unwrap_or_default(),
        edit: d.mapping.as_ref().map(|m| Arc::new(mapping_of(m))),
    })
}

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
                    level_db: s.level_db,
                    pan: s.pan,
                    choke: s.choke,
                    sample: p.sample.as_deref().map(path_string),
                    start: s.start,
                    end: s.end,
                    reverse: s.reverse,
                    gate: s.gate,
                    looped: s.looped,
                    loop_start: s.loop_start,
                    loop_end: s.loop_end,
                    attack_ms: s.attack_ms,
                    release_ms: s.release_ms,
                    filter: s.filter.map_or_else(String::new, |f| f.name().into()),
                    cutoff_hz: s.cutoff_hz,
                    resonance: s.resonance,
                    mute: s.mute,
                    solo: s.solo,
                    sends: s
                        .sends
                        .iter()
                        .map(|x| PadSendDoc {
                            bus: x.bus,
                            level: x.level,
                        })
                        .collect(),
                    inserts: p
                        .inserts
                        .iter()
                        .map(crate::project_io::insert_doc)
                        .collect(),
                }
            })
            .collect(),
    }
}

/// The Drum Machine a file describes: pads that are missing from the file start as the starting
/// kit's, an unknown drum is the starting kit's pad too, and every setting is put into range.
pub fn drums_of(d: &DrumsDoc) -> DrumsUse {
    let mut kit = DrumsUse::new();
    for (pad, saved) in kit.pads.iter_mut().zip(&d.pads) {
        let Some(kind) = PadKind::from_name(&saved.kind) else {
            continue;
        };
        let mut sends = [PadSend::OFF; PAD_SENDS];
        for (slot, s) in sends.iter_mut().zip(&saved.sends) {
            *slot = PadSend {
                bus: s.bus,
                level: s.level,
            };
        }
        pad.settings = PadSettings {
            kind,
            tune: saved.tune,
            decay: saved.decay,
            tone: saved.tone,
            level_db: saved.level_db,
            pan: saved.pan,
            choke: saved.choke,
            start: saved.start,
            end: saved.end,
            reverse: saved.reverse,
            gate: saved.gate,
            looped: saved.looped,
            loop_start: saved.loop_start,
            loop_end: saved.loop_end,
            attack_ms: saved.attack_ms,
            release_ms: saved.release_ms,
            filter: FilterMode::from_name(&saved.filter),
            cutoff_hz: saved.cutoff_hz,
            resonance: saved.resonance,
            mute: saved.mute,
            solo: saved.solo,
            sends,
        }
        .clamped();
        pad.sample = saved
            .sample
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && kind == PadKind::Sample)
            .map(PathBuf::from);
        pad.inserts = crate::project_io::inserts_from_fx_docs(&saved.inserts)
            .into_iter()
            .take(MAX_PAD_INSERTS)
            .collect();
    }
    kit
}

pub fn kit_doc(k: &KitSettings) -> KitDoc {
    KitDoc {
        pieces: k
            .pieces
            .iter()
            .map(|p| PieceDoc {
                model: p.model,
                level_db: p.level_db,
                pan: p.pan,
                tune: p.tune,
                damping: p.damping,
                mute: p.mute,
            })
            .collect(),
        close_db: k.mics.close_db,
        overhead_db: k.mics.overhead_db,
        room_db: k.mics.room_db,
        bleed_db: k.mics.bleed_db,
        room_size: k.mics.room_size,
        overhead_height: k.mics.overhead_height,
    }
}

pub fn kit_of(d: &KitDoc) -> KitSettings {
    let mut k = KitSettings::default();
    for (piece, p) in k.pieces.iter_mut().zip(&d.pieces) {
        *piece = PieceSettings {
            model: p.model,
            level_db: p.level_db,
            pan: p.pan,
            tune: p.tune,
            damping: p.damping,
            mute: p.mute,
        };
    }
    k.mics.close_db = d.close_db;
    k.mics.overhead_db = d.overhead_db;
    k.mics.room_db = d.room_db;
    k.mics.bleed_db = d.bleed_db;
    k.mics.room_size = d.room_size;
    k.mics.overhead_height = d.overhead_height;
    k.clamped()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Insert;
    use prowave_engine::drum_machine::PadKind;
    use prowave_engine::drumkit::KitPreset;
    use prowave_engine::sampler::{ModDest, ModSlot, ModSource};

    #[test]
    fn a_sampler_with_settings_zones_and_quick_sampler_comes_back() {
        let mut settings = SamplerSettings::default();
        settings.filter.on = true;
        settings.filter.mode = FilterMode::BandPass;
        settings.filter.cutoff_hz = 1_234.0;
        settings.lfos[1].shape = LfoShape::Square;
        settings.matrix[9] = ModSlot {
            source: ModSource::Lfo2,
            via: ModSource::ModWheel,
            dest: ModDest::Pitch,
            amount: -0.25,
        };
        settings.voices = 8;
        let mut mapping = Mapping::default();
        mapping.add_files(&["/a/Piano_C3.wav".into(), "/a/hit.wav".into()], 0);
        mapping.groups[0].cutoff_oct = 1.5;
        mapping.zones[0].reverse = true;
        mapping.zones[1].loop_mode = LoopMode::Sustain;
        let edited = SamplerUse {
            settings,
            edit: Some(Arc::new(mapping)),
            ..SamplerUse::new(SamplerSource::Custom("My Keys".into()))
        };
        let back = sampler_of(&sampler_doc(&edited)).expect("read");
        assert_eq!(back, edited);
        let mut q = QuickDef::new("/a/loop.wav");
        (q.mode, q.looped, q.root, q.slice_key) = (QuickMode::Slice, true, 50, 40);
        q.slices = vec![10, 20, 30];
        let quick = SamplerUse::new(SamplerSource::Quick(Box::new(q)));
        assert_eq!(sampler_of(&sampler_doc(&quick)), Some(quick));
        // Odd files: nothing without a path, hostile numbers clamped.
        assert!(sampler_of(&SamplerDoc {
            kind: "sfz".into(),
            ..Default::default()
        })
        .is_none());
        let empty = SamplerUse::new(SamplerSource::Quick(Box::new(QuickDef::new(""))));
        assert_eq!(sampler_of(&sampler_doc(&empty)), Some(empty));
        let mut doc = sampler_doc(&edited);
        if let Some(s) = doc.settings.as_mut() {
            s.cutoff_hz = f32::INFINITY;
            s.voices = 255;
            s.matrix[0].source = "nonsense".into();
        }
        let odd = sampler_of(&doc).expect("read");
        assert_eq!(odd.settings.filter.cutoff_hz, 20_000.0);
        assert_eq!(odd.settings.voices, 32);
    }

    #[test]
    fn forty_eight_pads_with_their_strips_and_an_acoustic_kit_come_back() {
        let mut kit = DrumsUse::new();
        let p = &mut kit.pads[40];
        p.settings = PadKind::Sample.settings();
        p.sample = Some("/k/x.wav".into());
        (p.settings.start, p.settings.end, p.settings.reverse) = (0.25, 0.75, true);
        (p.settings.gate, p.settings.solo) = (true, true);
        p.settings.filter = Some(FilterMode::HighPass);
        p.settings.sends[1] = PadSend { bus: 3, level: 0.4 };
        p.inserts = vec![Insert::new(prowave_engine::FxKind::Compressor)];
        let doc = drums_doc(&kit);
        assert_eq!(doc.pads.len(), 48);
        assert_eq!(drums_of(&doc), kit);
        // An old project's sixteen pads load into the first bank.
        let mut old = doc.clone();
        old.pads.truncate(16);
        assert_eq!(drums_of(&old).pads[40], DrumsUse::new().pads[40]);
        let acoustic = KitPreset::Jazz.settings();
        assert_eq!(kit_of(&kit_doc(&acoustic)), acoustic);
        assert_eq!(kit_of(&KitDoc::default()).pieces[0].model, 0);
    }
}
