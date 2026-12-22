//! Plug-in delay compensation (Logic: PDC, "All"): effects and instruments that look ahead come
//! out late, so the other strips wait for them and everything reaches the Stereo Out together.
//!
//! The strips that play their own sound (tracks, and their instruments) are lined up on the
//! latest of them at the fader. A bus fills when the latest strip playing into it has arrived:
//! a strip fed from a bus (Aux, or a track monitoring one) may feed another bus, which then
//! fills later. Every path into a bus or the Stereo Out waits for it: the output after the
//! fader, and each send and Drum Machine pad send on its own.

use crate::engine_sync::route_of;
use crate::model::{Insert, Project, Track, TrackKind};
use prowave_engine::{SendDelays, MAX_SENDS};
use std::collections::HashMap;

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

/// Where each sounding strip is: what it waits for and what it feeds. Buses count from 1.
struct Stage {
    latency: usize,
    /// The instrument's part of the latency: a Drum Machine's pads send from before the rest.
    instrument: usize,
    /// The bus the strip is fed from.
    input: Option<u16>,
    /// The bus it plays into instead of the Stereo Out.
    output: Option<u16>,
    /// The bus of each send slot (0 for none).
    sends: [u16; MAX_SENDS],
    /// The buses its pads send to.
    pads: Vec<u16>,
    /// Low Latency Mode: the strip is played as it comes, nobody waits for it and it waits
    /// for nobody.
    live: bool,
}

impl Stage {
    fn feeds(&self, bus: u16) -> bool {
        self.output == Some(bus) || self.sends.contains(&bus)
    }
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
                let input = route.bus_in.max(route.input_bus);
                // An Aux strip has no sends.
                let sends = match route.bus_in {
                    0 => route.sends.map(|s| s.bus),
                    _ => [0; MAX_SENDS],
                };
                let mut pads: Vec<u16> = t
                    .drums
                    .iter()
                    .flat_map(|d| d.pads.iter().flat_map(|pad| pad.settings.sends))
                    .map(|s| s.bus)
                    // A multi-output instrument's further pairs leave from it as pads do.
                    .chain(t.hosted_outputs.iter().copied())
                    .filter(|&bus| bus > 0)
                    .collect();
                pads.sort_unstable();
                pads.dedup();
                Stage {
                    latency: latency_of(t, sample_rate) - bypassed,
                    instrument: instrument_latency(t, sample_rate),
                    input: (input > 0).then_some(input),
                    output: (route.output > 0).then_some(route.output),
                    sends,
                    pads,
                    live: low.is_live(i),
                }
            })
        })
        .collect()
}

/// When the signals are where they go, in samples from the playhead.
struct Times<'a> {
    stages: &'a [Option<Stage>],
    /// The latest of the strips that play their own sound: where their faders are lined up.
    sources: usize,
    /// When each bus fills; `None` while it is being worked out.
    buses: HashMap<u16, Option<usize>>,
}

impl<'a> Times<'a> {
    fn new(stages: &'a [Option<Stage>]) -> Self {
        let sources = stages
            .iter()
            .flatten()
            .filter(|s| s.input.is_none() && !s.live)
            .map(|s| s.latency)
            .max()
            .unwrap_or(0);
        Self {
            stages,
            sources,
            buses: HashMap::new(),
        }
    }

    /// When the latest strip playing into `bus` is there. A loop of buses, which has no such
    /// time, is left uncompensated where it closes.
    fn bus(&mut self, bus: u16) -> usize {
        match self.buses.get(&bus) {
            Some(Some(at)) => return *at,
            Some(None) => return self.sources,
            None => {}
        }
        self.buses.insert(bus, None);
        let mut latest = self.sources;
        let stages = self.stages;
        for s in stages.iter().flatten().filter(|s| !s.live && s.feeds(bus)) {
            latest = latest.max(self.ready(s));
        }
        self.buses.insert(bus, Some(latest));
        latest
    }

    /// When the strip's own signal is through its effects and at the fader.
    fn ready(&mut self, s: &Stage) -> usize {
        match s.input {
            None => self.sources,
            Some(bus) => self.bus(bus) + s.latency,
        }
    }

    /// When everything is at the Stereo Out.
    fn total(&mut self) -> usize {
        let mut latest = self.sources;
        let stages = self.stages;
        for s in stages.iter().flatten() {
            if !s.live && s.output.is_none() {
                latest = latest.max(self.ready(s));
            }
        }
        latest
    }
}

/// The delay compensation of every track.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// (before the fader and sends, after them), in samples.
    pub strips: Vec<(usize, usize)>,
    /// What each send and pad send waits on top.
    pub sends: Vec<SendDelays>,
}

pub fn pdc_plan(p: &Project, sample_rate: f32) -> Plan {
    let stages = stages(p, sample_rate);
    let mut times = Times::new(&stages);
    let total = times.total();
    let mut plan = Plan::default();
    for stage in &stages {
        let Some(s) = stage.as_ref().filter(|s| !s.live) else {
            plan.strips.push((0, 0));
            plan.sends.push(SendDelays::default());
            continue;
        };
        let before = match s.input {
            None => times.sources - s.latency,
            Some(_) => 0,
        };
        let ready = times.ready(s);
        let mut wait = |bus: u16| times.bus(bus).saturating_sub(ready) as u32;
        let mut delays = SendDelays::default();
        for (slot, &bus) in s.sends.iter().enumerate() {
            if bus > 0 {
                delays.slots[slot] = wait(bus);
            }
        }
        // The pads leave as soon as the instrument has made them.
        for &bus in &s.pads {
            let wait = times.bus(bus).saturating_sub(s.instrument) as u32;
            if wait > 0 {
                delays.pads.push((bus, wait));
            }
        }
        let arrives = match s.output {
            Some(bus) => times.bus(bus),
            None => total,
        };
        plan.strips.push((before, arrives.saturating_sub(ready)));
        plan.sends.push(delays);
    }
    plan
}

/// Samples from a note's time on the timeline to the Stereo Out: what the sound card plays is
/// this late, so a recording is moved back by it too.
pub fn total_latency(p: &Project, sample_rate: f32) -> usize {
    let stages = stages(p, sample_rate);
    let total = Times::new(&stages).total();
    total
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
        let plan = pdc_plan(&p, SR).strips;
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
        let plan = pdc_plan(&p, SR).strips;
        assert_eq!(plan[drums].0, 0);
        assert_eq!(plan[0].0, look, "the other tracks wait for the drums");
    }

    #[test]
    fn a_pad_send_waits_for_what_the_drum_strip_waits_for() {
        let look = FxKind::Limiter.latency_samples(SR);
        let mut p = bare();
        let audio = p.add_track(TrackKind::Audio);
        let drums = p.add_track(TrackKind::Drummer);
        let mut kit = crate::drum_kit::DrumsUse::new();
        kit.pads[0].settings.sends[0] =
            prowave_engine::drum_machine::PadSend { bus: 1, level: 0.5 };
        p.tracks[drums].drums = Some(kit);
        // A limiter on the other track: the drum strip waits for it before its fader.
        p.tracks[audio].inserts = vec![limiter()];
        let plan = pdc_plan(&p, SR);
        assert_eq!(plan.strips[drums].0, look);
        assert_eq!(plan.sends[drums].pads, vec![(1, look as u32)]);
        // One on the drum strip itself is after the pads' send point too.
        p.tracks[audio].inserts.clear();
        p.tracks[drums].inserts = vec![limiter()];
        let plan = pdc_plan(&p, SR);
        assert_eq!(plan.strips[drums].0, 0);
        assert_eq!(plan.sends[drums].pads, vec![(1, look as u32)]);
    }

    #[test]
    fn a_monitored_bus_input_that_feeds_another_bus_is_lined_up() {
        let look = FxKind::Limiter.latency_samples(SR);
        let mut p = bare();
        // `source` plays into bus 1, which `monitor` hears through a limiter and passes on to
        // bus 2; `direct` plays into bus 2 with its output and `sender` with a send.
        let source = p.add_track(TrackKind::Audio);
        let monitor = p.add_track(TrackKind::Audio);
        let direct = p.add_track(TrackKind::Audio);
        let sender = p.add_track(TrackKind::Audio);
        let aux = p.add_track(TrackKind::Aux);
        p.tracks[source].output = 1;
        p.tracks[monitor].input = prowave_engine::InputSource::Bus(1);
        p.tracks[monitor].monitor = true;
        p.tracks[monitor].output = 2;
        p.tracks[monitor].inserts = vec![limiter()];
        p.tracks[direct].output = 2;
        p.tracks[sender].sends = vec![crate::model::SendSlot {
            bus: Some(2),
            level: 0.5,
            pre: false,
            tap: Default::default(),
        }];
        p.tracks[aux].aux_bus = 2;
        let plan = pdc_plan(&p, SR);
        assert_eq!(plan.strips[source], (0, 0));
        assert_eq!(plan.strips[monitor], (0, 0));
        assert_eq!(plan.strips[direct], (0, look));
        assert_eq!(plan.sends[sender].slots[0], look as u32);
        // Everything that goes straight out waits for the Aux strip.
        assert_eq!(plan.strips[sender], (0, look));
        assert_eq!(total_latency(&p, SR), look);
    }

    #[test]
    fn a_loop_of_buses_still_has_a_plan() {
        let mut p = bare();
        let a = p.add_track(TrackKind::Aux);
        let b = p.add_track(TrackKind::Aux);
        p.tracks[a].aux_bus = 1;
        p.tracks[a].output = 2;
        p.tracks[a].inserts = vec![limiter()];
        p.tracks[b].aux_bus = 2;
        p.tracks[b].output = 1;
        p.tracks[b].inserts = vec![limiter()];
        let look = FxKind::Limiter.latency_samples(SR);
        let plan = pdc_plan(&p, SR);
        assert!(plan
            .strips
            .iter()
            .all(|s| s.0 <= 4 * look && s.1 <= 4 * look));
    }
}
