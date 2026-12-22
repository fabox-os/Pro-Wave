//! What an SFZ instrument becomes in the Sampler. Its regions are zones and its `<group>`s the
//! Sampler's groups. The Sampler has one filter, one set of envelopes and one set of LFOs for
//! the whole instrument: the filter (`cutoff`, `resonance`, `fil_type`) is switched on when
//! every region has one of the same type (a group whose cutoff differs gets an offset), and the
//! pitch and filter envelopes and the LFOs are used when every region says the same.

use std::path::{Path, PathBuf};

use prowave_engine::sampler::{
    EnvSettings, FilterMode, FilterSettings, LfoSettings, LfoShape, LoopMode, ModDest, ModSlot,
    ModSource, SamplerSettings,
};
use prowave_sfz::{FilterKind, Lfo, ModEnvelope, Region};

use super::mapping::{Group, Mapping, ZoneDef, MAX_GROUPS};

/// The regions that name a sample file (SFZ's built-in generators, `*sine`, name none).
fn sampled(regions: &[Region]) -> Vec<&Region> {
    regions
        .iter()
        .filter(|r| !r.sample.starts_with('*'))
        .collect()
}

/// The Sampler's zones and groups for the instrument file at `path`.
pub fn mapping(path: &Path) -> Result<Mapping, String> {
    let instrument = prowave_sfz::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let regions = sampled(&instrument.regions);
    let (groups, group_of) = groups(&regions);
    let zones = regions
        .iter()
        .zip(group_of)
        .map(|(r, group)| zone(r, group, &dir))
        .collect();
    Ok(Mapping { groups, zones })
}

/// One region as a zone of the instrument.
fn zone(r: &Region, group: usize, dir: &Path) -> ZoneDef {
    let mut z = ZoneDef::new(dir.join(&r.sample));
    z.group = group;
    z.key_low = r.key_low;
    z.key_high = r.key_high;
    z.vel_low = r.vel_low;
    z.vel_high = r.vel_high;
    z.root_key = r.root_key;
    z.tune_cents = f32::from(r.transpose) * 100.0 + r.tune_cents;
    z.volume_db = r.volume_db;
    z.pan = r.pan_percent / 100.0;
    z.loop_mode = match r.loop_mode {
        prowave_sfz::LoopMode::NoLoop => LoopMode::NoLoop,
        prowave_sfz::LoopMode::OneShot => LoopMode::OneShot,
        prowave_sfz::LoopMode::Continuous => LoopMode::Continuous,
        prowave_sfz::LoopMode::Sustain => LoopMode::Sustain,
    };
    z.loop_start = r.loop_start.unwrap_or(0);
    z.loop_end = r.loop_end.map_or(0, |v| v.saturating_add(1));
    z.attack = r.amp.attack;
    z.hold = r.amp.hold;
    z.decay = r.amp.decay;
    z.sustain = r.amp.sustain;
    z.release = r.amp.release;
    z.seq_length = r.seq_length;
    z.seq_position = r.seq_position;
    z.choke = r.group;
    z.off_by = r.off_by;
    z
}

/// The filter every region of the instrument shares (its type taken from the first).
fn shared(regions: &[&Region]) -> Option<prowave_sfz::Filter> {
    let first = regions.first()?.filter?;
    regions
        .iter()
        .all(|r| {
            r.filter
                .is_some_and(|f| (f.kind, f.poles) == (first.kind, first.poles))
        })
        .then_some(first)
}

/// The instrument's groups, and for each region the group it is in. Regions outside any
/// `<group>` share one; groups beyond the Sampler's limit fall into the first.
pub fn groups(regions: &[&Region]) -> (Vec<Group>, Vec<usize>) {
    let base = shared(regions).map(|f| f.cutoff_hz);
    let mut headers: Vec<u32> = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    let of = regions
        .iter()
        .map(|r| {
            if let Some(i) = headers.iter().position(|&h| h == r.header) {
                return i;
            }
            if headers.len() >= MAX_GROUPS {
                return 0;
            }
            let number = headers.len() + 1;
            headers.push(r.header);
            let mut group = Group::new(match &r.label {
                Some(label) if !label.is_empty() => label.clone(),
                _ => format!("Group {number}"),
            });
            if let (Some(base), Some(filter)) = (base, r.filter) {
                group.cutoff_oct = (filter.cutoff_hz / base).log2().clamp(-5.0, 5.0);
            }
            groups.push(group);
            number - 1
        })
        .collect();
    (groups, of)
}

/// The Sampler's filter for these regions, when they all have one.
fn filter(regions: &[&Region]) -> Option<FilterSettings> {
    let f = shared(regions)?;
    // The peak in dB as a Q, 0 dB being a flat (Butterworth) response; the engine's resonance
    // 0..1 is the damping `k = 1 / Q = 2 - 1.94 * resonance`.
    let q = std::f32::consts::FRAC_1_SQRT_2 * 10f32.powf(f.resonance_db / 20.0);
    Some(FilterSettings {
        on: true,
        mode: match f.kind {
            FilterKind::LowPass => FilterMode::LowPass,
            FilterKind::HighPass => FilterMode::HighPass,
            FilterKind::BandPass => FilterMode::BandPass,
        },
        four_pole: f.poles >= 4,
        cutoff_hz: f.cutoff_hz.clamp(20.0, 20_000.0),
        resonance: ((2.0 - 1.0 / q) / 1.94).clamp(0.0, 1.0),
        key_track: 0.0,
    })
}

/// What every region says with `of`, when they all say the same thing.
fn agreed<T: Copy + PartialEq>(regions: &[&Region], of: fn(&Region) -> Option<T>) -> Option<T> {
    let first = of(regions.first()?)?;
    let same = regions.iter().all(|r| of(r) == Some(first));
    if !same {
        tracing::info!("sfz: regions differ in their modulation; the instrument has one");
    }
    same.then_some(first)
}

fn envelope(e: ModEnvelope) -> EnvSettings {
    EnvSettings {
        attack: e.attack,
        hold: e.hold,
        decay: e.decay,
        sustain: e.sustain,
        release: e.release,
    }
}

fn lfo(l: Lfo) -> LfoSettings {
    LfoSettings {
        shape: LfoShape::Sine,
        rate_hz: l.freq_hz,
        delay: l.delay,
        fade: l.fade,
        key_sync: true,
    }
}

/// The Sampler's settings for an instrument's regions: the shared filter, the filter envelope
/// on Envelope 2, the pitch envelope on Envelope 3, and the pitch, level and cutoff LFOs on
/// LFO 1, 2 and 3, each wired to its target by a slot of the matrix.
fn settings_for(regions: &[&Region]) -> SamplerSettings {
    let mut s = SamplerSettings::default();
    if let Some(f) = filter(regions) {
        s.filter = f;
    }
    // The matrix's full ranges: 24 semitones of pitch, 6 octaves of cutoff, 24 dB of level.
    let pitch = |cents: f32| cents / 2400.0;
    let cutoff = |cents: f32| cents / 7200.0;
    let mut slots = Vec::new();
    let mut wire = |source, dest, amount: f32| {
        slots.push(ModSlot {
            source,
            via: ModSource::None,
            dest,
            amount: amount.clamp(-1.0, 1.0),
        });
    };
    if let Some(e) = agreed(regions, |r| r.filter_eg) {
        s.env2 = envelope(e);
        wire(ModSource::Env2, ModDest::Cutoff, cutoff(e.depth_cents));
    }
    if let Some(e) = agreed(regions, |r| r.pitch_eg) {
        s.env3 = envelope(e);
        wire(ModSource::Env3, ModDest::Pitch, pitch(e.depth_cents));
    }
    if let Some(l) = agreed(regions, |r| r.pitch_lfo) {
        s.lfos[0] = lfo(l);
        wire(ModSource::Lfo1, ModDest::Pitch, pitch(l.depth));
    }
    if let Some(l) = agreed(regions, |r| r.amp_lfo) {
        s.lfos[1] = lfo(l);
        wire(ModSource::Lfo2, ModDest::Volume, l.depth / 24.0);
    }
    if let Some(l) = agreed(regions, |r| r.filter_lfo) {
        s.lfos[2] = lfo(l);
        wire(ModSource::Lfo3, ModDest::Cutoff, cutoff(l.depth));
    }
    for (slot, m) in s.matrix.iter_mut().zip(slots) {
        *slot = m;
    }
    s.clamped()
}

/// The settings the instrument file at `path` names, when it can be read.
pub fn settings(path: &Path) -> Option<SamplerSettings> {
    let instrument = prowave_sfz::load(path).ok()?;
    Some(settings_for(&sampled(&instrument.regions)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regions(text: &str) -> Vec<Region> {
        prowave_sfz::parse(text).expect("sfz").regions
    }

    #[test]
    fn sfz_groups_and_filter_reach_the_sampler() {
        let r = regions(
            "<group> group_label=Soft cutoff=1000\n<region> sample=a.wav\n\
             <group> cutoff=2000\n<region> sample=b.wav\n<region> sample=c.wav",
        );
        let r: Vec<&Region> = r.iter().collect();
        let (groups, of) = groups(&r);
        assert_eq!(of, [0, 1, 1]);
        assert_eq!(groups[0].name, "Soft");
        assert_eq!(groups[1].name, "Group 2");
        assert_eq!(groups[0].cutoff_oct, 0.0);
        assert!((groups[1].cutoff_oct - 1.0).abs() < 1e-6, "an octave up");
        let f = filter(&r).expect("a filter");
        assert!(f.on && !f.four_pole);
        assert_eq!(f.mode, FilterMode::LowPass);
        assert_eq!(f.cutoff_hz, 1000.0);
        assert!((f.resonance - 0.302).abs() < 0.01, "{}", f.resonance);
    }

    #[test]
    fn a_region_without_a_filter_leaves_the_sampler_unfiltered() {
        let r = regions("<region> sample=a.wav cutoff=500\n<region> sample=b.wav");
        let r: Vec<&Region> = r.iter().collect();
        assert_eq!(filter(&r), None);
        let (groups, of) = groups(&r);
        assert_eq!((groups.len(), of), (1, vec![0, 0]));
        assert_eq!(groups[0].cutoff_oct, 0.0);
    }

    #[test]
    fn envelope_and_lfo_opcodes_are_wired_through_the_matrix() {
        let r = regions(
            "<global> cutoff=500 fileg_depth=2400 fileg_decay=0.4 fileg_sustain=25 \
             pitcheg_depth=-1200 pitcheg_attack=0.2 pitchlfo_freq=6 pitchlfo_depth=50 \
             pitchlfo_delay=0.5 amplfo_freq=2 amplfo_depth=6 fillfo_freq=3 fillfo_depth=1200\n\
             <region> sample=a.wav\n<region> sample=b.wav",
        );
        let s = settings_for(&r.iter().collect::<Vec<_>>());
        assert_eq!((s.env2.decay, s.env2.sustain), (0.4, 0.25));
        assert_eq!(s.env3.attack, 0.2);
        let wired: Vec<_> = s
            .matrix
            .iter()
            .filter(|m| m.dest != ModDest::None)
            .map(|m| (m.source, m.dest, m.amount))
            .collect();
        assert_eq!(
            wired,
            [
                (ModSource::Env2, ModDest::Cutoff, 2400.0 / 7200.0),
                (ModSource::Env3, ModDest::Pitch, -0.5),
                (ModSource::Lfo1, ModDest::Pitch, 50.0 / 2400.0),
                (ModSource::Lfo2, ModDest::Volume, 0.25),
                (ModSource::Lfo3, ModDest::Cutoff, 1200.0 / 7200.0),
            ]
        );
        assert_eq!((s.lfos[0].rate_hz, s.lfos[0].delay), (6.0, 0.5));
        assert_eq!((s.lfos[1].rate_hz, s.lfos[2].rate_hz), (2.0, 3.0));
        // Regions that differ leave the instrument without that modulation.
        let r = regions("<region> sample=a.wav pitcheg_depth=100\n<region> sample=b.wav");
        let s = settings_for(&r.iter().collect::<Vec<_>>());
        assert!(s.matrix.iter().all(|m| m.dest == ModDest::None));
    }

    #[test]
    fn loading_an_sfz_file_sets_the_filter() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("x.sfz");
        std::fs::write(&path, "<region> sample=a.wav cutoff=700 fil_type=hpf_4p").expect("write");
        let s = settings(&path).expect("settings");
        assert!(s.filter.on && s.filter.four_pole);
        assert_eq!(s.filter.mode, FilterMode::HighPass);
        assert_eq!(s.filter.cutoff_hz, 700.0);
    }
}
