//! What an SFZ instrument says beyond its zones: its `<group>`s become the Sampler's groups, and
//! its `cutoff`/`resonance`/`fil_type` set the Sampler's filter. The Sampler has one filter for
//! the instrument, so the filter is only switched on when every region has one of the same
//! type; a group whose cutoff differs gets an offset.

use prowave_engine::sampler::{FilterMode, FilterSettings};
use prowave_sfz::{FilterKind, Region};

use super::mapping::{Group, MAX_GROUPS};
use crate::model::SamplerUse;
use crate::sampler_load::SamplerSource;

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

/// A new Sampler playing `source`, with the settings its file names.
pub fn new_sampler(source: SamplerSource) -> SamplerUse {
    let settings = match &source {
        SamplerSource::Sfz(path) => prowave_sfz::load(path).ok().and_then(|i| {
            let regions: Vec<_> = i
                .regions
                .iter()
                .filter(|r| !r.sample.starts_with('*'))
                .collect();
            filter(&regions)
        }),
        _ => None,
    };
    let mut sampler = SamplerUse::new(source);
    if let Some(filter) = settings {
        sampler.settings.filter = filter;
    }
    sampler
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
    fn loading_an_sfz_file_sets_the_filter() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("x.sfz");
        std::fs::write(&path, "<region> sample=a.wav cutoff=700 fil_type=hpf_4p").expect("write");
        let s = new_sampler(SamplerSource::Sfz(path));
        assert!(s.settings.filter.on && s.settings.filter.four_pole);
        assert_eq!(s.settings.filter.mode, FilterMode::HighPass);
        assert_eq!(s.settings.filter.cutoff_hz, 700.0);
    }
}
