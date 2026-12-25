//! Which instrument each factory patch loads, and how it is set up. A patch whose name says
//! "B3", "Clav", "E-Piano", "Studio Strings", "Sampler" and so on loads that instrument; the
//! rest keep the track's built-in synth voice (`patches.rs`).
//!
//! Settings are named by the instrument's own `(section, name)` pairs, so a test can check that
//! every one of them exists and is in range.
use crate::instruments::mapping::Mapping;
use crate::instruments::mapping::ZoneDef;
use crate::instruments::quick::QuickDef;
use crate::instruments::quick::QuickMode;
use crate::library::presets::clav;
use crate::library::presets::horns;
use crate::library::presets::organ;
use crate::library::presets::piano;
use crate::library::presets::strings;
use crate::library::presets::synth;
use crate::library::samples;
use crate::library::samples::Sound;
use crate::library::samples::Tape;
use crate::model::EPianoUse;
use crate::model::SamplerUse;
use crate::model::Track;
use crate::sampler_load::SamplerSource;
use crate::synth_use::SynthUse;
use prowave_engine::drumkit::KitPreset;
use prowave_engine::epiano::dial;
use prowave_instruments::Kind;
use std::path::Path;

/// `(section, name, value)` of one setting of an instrument.
type Set = (&'static str, &'static str, f32);

/// What a factory patch puts in the instrument slot.
#[derive(Clone, Debug, PartialEq)]
pub enum Voice {
    /// The built-in synth voice of the track.
    Synth,
    /// An instrument of `prowave-instruments`: its settings, and for the B3 the nine drawbars.
    Plugin(Kind, &'static [Set], Option<[u8; 9]>),
    /// The Electric Piano: tremolo depth, tremolo Hz, bark, tone, decay.
    Piano([f32; 5]),
    /// Drum Kit Designer with a kit and a room size.
    Kit(KitPreset, f32),
    /// The Drum Machine: tune, decay and tone moved by these amounts on every pad.
    Machine(f32, f32, f32),
    /// The Quick Sampler playing a sound made by Pro Wave.
    Quick(Sound, QuickMode),
    /// The Sampler playing the tapes of the tape-replay keyboard.
    Tapes(Tape),
}

/// What patch `name` of Library category `category` puts in the instrument slot.
pub fn voice(category: &str, name: &str) -> Voice {
    match category {
        "Vintage B3 Organ" => organ(name),
        "Vintage Clav" => clav(name),
        "Vintage Electric Piano" | "Keyboards" => piano(name),
        "Synthesizer" | "Arpeggiator" | "Cinematic" | "Legacy" => synth(name),
        "Bass" if name == "Sub Synth Bass" => synth(name),
        "Studio Strings" | "Orchestral" => strings(name),
        "Studio Horns" => horns(name),
        "Drum Kit" => match name {
            "Brushed Jazz Kit" => Voice::Kit(KitPreset::Jazz, 0.35),
            "Dry Studio Kit" => Voice::Kit(KitPreset::Dry, 0.1),
            "Garage Room Kit" => Voice::Kit(KitPreset::Rock, 0.55),
            "Live Arena Kit" => Voice::Kit(KitPreset::Rock, 0.95),
            "Tight Funk Kit" => Voice::Kit(KitPreset::Dry, 0.3),
            _ => Voice::Kit(KitPreset::Studio, 0.4),
        },
        "Electronic Drum Kit" => match name {
            "Boom Bap Machine" => Voice::Machine(-3.0, 1.0, -0.2),
            "Classic 808 Kit" => Voice::Machine(-2.0, 1.8, 0.0),
            "Classic 909 Kit" => Voice::Machine(1.0, 1.0, 0.2),
            "Electro Pulse Kit" => Voice::Machine(3.0, 0.7, 0.3),
            "Lo-Fi Beat Box" => Voice::Machine(-1.0, 0.8, -0.4),
            _ => Voice::Machine(-5.0, 2.5, 0.1),
        },
        "Quick Sampler" => match name {
            "Chopped Vocal" => Voice::Quick(Sound::Vocal, QuickMode::Slice),
            "Sliced Breakbeat" => Voice::Quick(Sound::Break, QuickMode::Slice),
            _ => Voice::Quick(Sound::Hit, QuickMode::OneShot),
        },
        "Vintage Mellotron" => match name {
            "Tape Choir" => Voice::Tapes(Tape::Choir),
            "Tape Flutes" => Voice::Tapes(Tape::Flutes),
            _ => Voice::Tapes(Tape::Strings),
        },
        _ => Voice::Synth,
    }
}

/// The settings of an instrument of `prowave-instruments` for a patch.
pub fn settings(kind: Kind, sets: &[Set], bars: Option<[u8; 9]>) -> SynthUse {
    let mut synth = SynthUse::new(kind);
    let specs = prowave_instruments::params(kind);
    for &(section, name, value) in sets {
        if let Some(i) = specs
            .iter()
            .position(|p| p.section == section && p.name == name)
        {
            synth.set(i, value);
        }
    }
    if let Some(bars) = bars {
        for (i, level) in bars.iter().enumerate() {
            synth.set(i, f32::from(*level));
        }
    }
    synth
}

/// The keyboard zones of the tapes, a fifth of an octave apart.
fn tape_mapping(dir: &Path, tape: Tape) -> std::io::Result<Mapping> {
    let mut mapping = Mapping::default();
    let keys = samples::TAPE_KEYS;
    for (i, &key) in keys.iter().enumerate() {
        let mut zone = ZoneDef::new(samples::file(dir, Sound::Tape(tape, key))?);
        zone.root_key = key;
        zone.key_low = if i == 0 { 0 } else { key - 2 };
        zone.key_high = if i + 1 == keys.len() { 127 } else { key + 3 };
        zone.release = 0.25;
        mapping.zones.push(zone);
    }
    mapping.sanitize();
    Ok(mapping)
}

/// Puts `voice` in the instrument slot of `track`, which holds none. Sounds Pro Wave has to make
/// go in `dir`.
pub fn install(track: &mut Track, voice: &Voice, dir: &Path) -> std::io::Result<()> {
    match voice {
        Voice::Synth => {}
        Voice::Plugin(kind, sets, bars) => track.synth = Some(settings(*kind, sets, *bars)),
        Voice::Piano(values) => {
            let mut params = prowave_engine::epiano::defaults();
            let [depth, rate, bark, tone, decay] = *values;
            params[dial::TREMOLO_DEPTH] = depth;
            params[dial::TREMOLO_RATE] = rate;
            params[dial::BARK] = bark;
            params[dial::TONE] = tone;
            params[dial::DECAY] = decay;
            track.epiano = Some(EPianoUse {
                params: prowave_engine::epiano::clamp(params),
            });
        }
        Voice::Kit(preset, room) => {
            let mut kit = preset.settings();
            kit.mics.room_size = *room;
            track.acoustic = Some(kit);
        }
        Voice::Machine(tune, decay, tone) => {
            let mut drums = crate::drum_kit::DrumsUse::new();
            for pad in &mut drums.pads {
                let mut s = pad.settings;
                s.tune += tune;
                s.decay *= decay;
                s.tone += tone;
                pad.settings = s.clamped();
            }
            track.drums = Some(drums);
        }
        Voice::Quick(sound, mode) => {
            let mut quick = QuickDef::new(samples::file(dir, *sound)?);
            quick.mode = *mode;
            if *mode == QuickMode::Slice {
                quick.slices = samples::slices(samples::phrase_frames(*sound));
            }
            track.sampler = Some(SamplerUse::new(SamplerSource::Quick(Box::new(quick))));
        }
        Voice::Tapes(tape) => {
            let mapping = tape_mapping(dir, *tape)?;
            let mut sampler = SamplerUse::new(SamplerSource::Custom("Tape Keyboard".into()));
            sampler.edit = Some(std::sync::Arc::new(mapping));
            track.sampler = Some(sampler);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::catalog::CATEGORIES;
    use crate::model::TrackKind;

    #[test]
    fn every_setting_a_patch_names_exists_and_is_in_range() {
        for cat in CATEGORIES {
            for name in cat.patches {
                let Voice::Plugin(kind, sets, bars) = voice(cat.name, name) else {
                    continue;
                };
                let specs = prowave_instruments::params(kind);
                for &(section, setting, value) in sets {
                    let spec = specs
                        .iter()
                        .find(|p| p.section == section && p.name == setting);
                    let spec = spec.unwrap_or_else(|| panic!("{name}: {section}/{setting}"));
                    assert!(
                        (spec.min..=spec.max).contains(&value),
                        "{name}: {setting} = {value}"
                    );
                }
                assert!(bars.is_none_or(|b| b.iter().all(|&v| v <= 8)), "{name}");
            }
        }
    }

    #[test]
    fn the_patches_that_name_an_instrument_load_it() {
        let kind = |c, n| match voice(c, n) {
            Voice::Plugin(k, ..) => Some(k),
            _ => None,
        };
        for c in CATEGORIES {
            for n in c.patches {
                let v = voice(c.name, n);
                let ok = match c.name {
                    "Vintage B3 Organ" => kind(c.name, n) == Some(Kind::Organ),
                    "Vintage Clav" => kind(c.name, n) == Some(Kind::Clav),
                    "Vintage Electric Piano" | "Keyboards" => matches!(v, Voice::Piano(_)),
                    "Studio Strings" => kind(c.name, n) == Some(Kind::Strings),
                    "Studio Horns" => kind(c.name, n) == Some(Kind::Horns),
                    "Quick Sampler" => matches!(v, Voice::Quick(..)),
                    "Vintage Mellotron" => matches!(v, Voice::Tapes(_)),
                    "Drum Kit" => matches!(v, Voice::Kit(..)),
                    "Electronic Drum Kit" => matches!(v, Voice::Machine(..)),
                    "Synthesizer" | "Arpeggiator" | "Cinematic" | "Legacy" => {
                        matches!(v, Voice::Plugin(..))
                    }
                    _ => true,
                };
                assert!(ok, "{} / {n}: {v:?}", c.name);
            }
        }
        for k in [Kind::Es2, Kind::Alchemy, Kind::RetroSynth] {
            assert!(
                CATEGORIES
                    .iter()
                    .any(|c| c.patches.iter().any(|n| kind(c.name, n) == Some(k))),
                "{k:?}"
            );
        }
    }

    #[test]
    fn installed_sounds_are_on_the_track() {
        let dir = tempfile::tempdir().expect("dir");
        let mut t = Track::new("x", TrackKind::Instrument);
        install(
            &mut t,
            &voice("Vintage B3 Organ", "Gospel Drawbars"),
            dir.path(),
        )
        .expect("b3");
        let synth = t.synth.take().expect("organ");
        assert_eq!((synth.kind, synth.get(8)), (Kind::Organ, 8.0));
        install(
            &mut t,
            &voice("Vintage Mellotron", "Tape Flutes"),
            dir.path(),
        )
        .expect("tapes");
        let sampler = t.sampler.take().expect("sampler");
        let zones = &sampler.edit.expect("zones").zones;
        assert_eq!(zones.len(), samples::TAPE_KEYS.len());
        assert!(zones.iter().all(|z| z.path.is_file()));
        install(
            &mut t,
            &voice("Quick Sampler", "Sliced Breakbeat"),
            dir.path(),
        )
        .expect("quick");
        let SamplerSource::Quick(q) = t.sampler.take().expect("quick").source else {
            panic!("not a Quick Sampler");
        };
        assert_eq!(q.slices.len(), 8);
        assert_eq!(q.slice_points().len(), 8);
    }
}
