//! Plug-in delay compensation (Logic: PDC, "All"): effects and instruments that look ahead come
//! out late, so the other strips wait for them and everything reaches the Stereo Out together.
//!
//! The mix has two stages: the strips that feed the buses (tracks, and their instruments), and
//! the strips fed from a bus (Aux, and tracks monitoring one). The first stage is lined up on
//! its latest strip, so what arrives on a bus is in time; the second stage, and the direct
//! signal of the first, wait for the latest strip of the second.

use crate::engine_sync::route_of;
use crate::model::{Insert, Project, Track, TrackKind};

/// Samples of delay the instrument of `t` adds: its instrument plug-in's, or, for a Drum
/// Machine whose pads have look-ahead inserts, that of the pads, which are lined up.
pub fn instrument_latency(t: &Track, sample_rate: f32) -> usize {
    let hosted = match t.hosted_instrument {
        0 => 0,
        _ if t.kind == TrackKind::ExternalMidi => 0,
        plugin => crate::hosted_plugins::latency_samples(plugin),
    };
    let Some(drums) = &t.drums else {
        return hosted;
    };
    let pads = drums
        .pads
        .iter()
        .map(|pad| {
            pad.inserts
                .iter()
                .filter(|i| !i.bypass)
                .map(|i| i.kind.latency_samples(sample_rate))
                .sum::<usize>()
        })
        .max()
        .unwrap_or(0);
    hosted + pads
}

/// Samples of delay one effect adds, when it is not bypassed.
pub fn insert_latency(i: &Insert, sample_rate: f32) -> usize {
    if i.hosted != 0 {
        crate::hosted_plugins::latency_samples(i.hosted)
    } else {
        i.kind.latency_samples(sample_rate) + i.plugin.map_or(0, crate::plugins::reported_latency)
    }
}

/// Samples of delay track `t`'s instrument and effects add.
pub fn latency_of(t: &Track, sample_rate: f32) -> usize {
    let effects: usize = t
        .inserts
        .iter()
        .filter(|i| !i.bypass)
        .map(|i| insert_latency(i, sample_rate))
        .sum();
    effects + instrument_latency(t, sample_rate)
}

/// Whether the strip of track `i` is heard at all (VCA and folder tracks carry no sound).
fn sounds(t: &Track) -> bool {
    !matches!(t.kind, TrackKind::Vca | TrackKind::Folder)
}

/// Where each sounding strip is: whether it is fed from a bus, and whether it feeds one.
struct Stage {
    latency: usize,
    fed: bool,
    to_bus: bool,
    /// Low Latency Mode: the strip is played as it comes, nobody waits for it and it waits
    /// for nobody.
    live: bool,
}

fn stages(p: &Project, sample_rate: f32) -> Vec<Option<Stage>> {
    let low = crate::low_latency::plan(p, sample_rate);
    p.tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            sounds(t).then(|| {
                let route = route_of(p, i);
                let bypassed: usize = t
                    .inserts
                    .iter()
                    .enumerate()
                    .filter(|&(slot, x)| !x.bypass && low.bypasses(i, slot))
                    .map(|(_, x)| insert_latency(x, sample_rate))
                    .sum();
                Stage {
                    latency: latency_of(t, sample_rate) - bypassed,
                    live: low.is_live(i),
                    fed: route.bus_in > 0 || route.input_bus > 0,
                    to_bus: route.output > 0,
                }
            })
        })
        .collect()
}

/// The latest strip of each stage.
fn latest(stages: &[Option<Stage>]) -> (usize, usize) {
    let of = |fed: bool| {
        stages
            .iter()
            .flatten()
            .filter(|s| s.fed == fed && !s.live)
            .map(|s| s.latency)
            .max()
            .unwrap_or(0)
    };
    (of(false), of(true))
}

/// Delay compensation for every track: (before the fader and sends, after them), in samples.
pub fn pdc_plan(p: &Project, sample_rate: f32) -> Vec<(usize, usize)> {
    let stages = stages(p, sample_rate);
    let (first, second) = latest(&stages);
    stages
        .iter()
        .map(|stage| match stage {
            None => (0, 0),
            Some(s) if s.live => (0, 0),
            // The direct signal waits for the second stage; one that goes to a bus does not.
            Some(s) if !s.fed => (first - s.latency, if s.to_bus { 0 } else { second }),
            Some(s) => (
                0,
                if s.to_bus {
                    0
                } else {
                    second.saturating_sub(s.latency)
                },
            ),
        })
        .collect()
}

/// Samples from a note's time on the timeline to the Stereo Out: what the sound card plays is
/// this late, so a recording is moved back by it too.
pub fn total_latency(p: &Project, sample_rate: f32) -> usize {
    let (first, second) = latest(&stages(p, sample_rate));
    first + second
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Insert;
    use prowave_engine::FxKind;

    const SR: f32 = 48_000.0;

    /// A project with no tracks.
    fn bare() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p
    }

    fn limiter() -> Insert {
        Insert::new(FxKind::Limiter)
    }

    #[test]
    fn a_strip_that_plays_into_a_bus_does_not_wait_twice() {
        let look = FxKind::Limiter.latency_samples(SR);
        let mut p = bare();
        p.add_track(TrackKind::Audio);
        p.add_track(TrackKind::Audio);
        p.tracks[0].output = 1;
        let aux = p.add_track(TrackKind::Aux);
        p.tracks[aux].aux_bus = 1;
        p.tracks[aux].inserts = vec![limiter()];
        let plan = pdc_plan(&p, SR);
        // Track 0 goes to the bus at time 0: it is not delayed after the fader.
        assert_eq!(plan[0], (0, 0));
        // Track 1 goes straight out and waits for the Aux strip's look-ahead.
        assert_eq!(plan[1], (0, look));
        assert_eq!(plan[aux], (0, 0));
        assert_eq!(total_latency(&p, SR), look);
    }

    #[test]
    fn a_drum_machine_with_a_limiter_on_a_pad_is_an_instrument_that_is_late() {
        let look = FxKind::Limiter.latency_samples(SR);
        let mut p = bare();
        p.add_track(TrackKind::Audio);
        let drums = p.add_track(TrackKind::Drummer);
        let mut kit = crate::drum_kit::DrumsUse::new();
        kit.pads[3].inserts = vec![limiter()];
        p.tracks[drums].drums = Some(kit);
        assert_eq!(latency_of(&p.tracks[drums], SR), look);
        let plan = pdc_plan(&p, SR);
        assert_eq!(plan[drums].0, 0);
        assert_eq!(plan[0].0, look, "the other tracks wait for the drums");
    }
}
