//! Where the mix's signals are in time: the strips' effects (and instruments) look ahead, so
//! what reaches a fader or the Stereo Out is behind the playhead. Plug-in delay compensation
//! (the app's `Command::SetPdc`) lines the strips up; the metronome and the automation have to
//! wait as long.

use super::{EngineCore, MAX_TRACKS};
use crate::routing::MAX_BUSES;

/// The delays of the mix, in samples, measured from the strips' effects and compensation.
pub(super) struct Latency {
    /// From the playhead to each strip's fader and sends (only filled for the strips that run
    /// on their own; the others have no delay).
    pub(super) fader: Vec<u32>,
    /// From the playhead to each strip's input: 0, or when the bus it reads fills.
    pub(super) input: Vec<u32>,
    /// When the signals that feed each bus arrive there.
    bus: Vec<u32>,
    /// From the playhead to the Stereo Out: what the metronome waits.
    pub(super) total: u32,
}

impl Latency {
    pub(super) fn new() -> Self {
        Self {
            fader: vec![0; MAX_TRACKS],
            input: vec![0; MAX_TRACKS],
            bus: vec![0; MAX_BUSES],
            total: 0,
        }
    }
}

impl EngineCore {
    /// Measures the delays. Allocation free; made once a block, so a plug-in that changes its
    /// latency is followed.
    pub(super) fn measure_latency(&mut self) {
        // The strip's instrument and its effects.
        let chain = |c: &EngineCore, t: usize| {
            let instrument = c.sf[t].as_ref().map_or(0, |p| p.latency_samples());
            (instrument
                + c.chains[t]
                    .as_ref()
                    .map_or(0, |chain| chain.latency_samples())) as u32
        };
        let pdc = |c: &EngineCore, t: usize| {
            c.pdc[t].as_ref().map_or((0, 0), |p| {
                let (before, after) = p.lengths();
                (before as u32, after as u32)
            })
        };
        let mut total = 0u32;
        self.latency.bus.fill(0);
        for k in 0..self.complex.len() {
            let t = self.complex[k] as usize;
            let (before, after) = pdc(self, t);
            let fader = chain(self, t).saturating_add(before);
            self.latency.input[t] = 0;
            self.latency.fader[t] = fader;
            self.fill_buses(t, fader, after);
            if self.routes[t].output == 0 {
                total = total.max(fader.saturating_add(after));
            }
        }
        // A plain strip can still have an instrument that is late.
        for k in 0..self.sf_tracks.len() {
            let t = self.sf_tracks[k] as usize;
            self.fill_buses_from_pads(t);
            if self.strip_kind[t] == 0 {
                let fader = chain(self, t);
                self.latency.input[t] = 0;
                self.latency.fader[t] = fader;
                total = total.max(fader);
            }
        }
        let later = self.fed.len() + self.aux.len();
        for k in 0..later {
            let t = if k < self.fed.len() {
                self.fed[k]
            } else {
                self.aux[k - self.fed.len()]
            } as usize;
            let (before, after) = pdc(self, t);
            let route = &self.routes[t];
            let read = usize::from(route.bus_in.max(route.input_bus));
            let input = read
                .checked_sub(1)
                .and_then(|b| self.latency.bus.get(b))
                .map_or(0, |&at| at);
            let fader = input.saturating_add(chain(self, t)).saturating_add(before);
            self.latency.input[t] = input;
            self.latency.fader[t] = fader;
            self.fill_buses(t, fader, after);
            if self.routes[t].output == 0 {
                total = total.max(fader.saturating_add(after));
            }
        }
        self.latency.total = total;
        self.delay_side_chains();
    }

    /// A key bus that fills before the effect that listens to it hears its own strip waits.
    fn delay_side_chains(&mut self) {
        let mut heard = self.latency.total;
        for slot in 0..self.master_chain.as_ref().map_or(0, |c| c.fx.len()) {
            let Some(chain) = self.master_chain.as_mut() else {
                break;
            };
            let fx = &mut chain.fx[slot];
            if let Some(bus) = fx.key_bus() {
                let filled = self.latency.bus.get(bus - 1).copied().unwrap_or(0);
                fx.key_delay.set(heard.saturating_sub(filled));
            }
            heard = heard.saturating_add(fx.latency_samples() as u32);
        }
        let (complex, fed) = (self.complex.len(), self.fed.len());
        for k in 0..complex + fed + self.aux.len() {
            let t = if k < complex {
                self.complex[k]
            } else if k < complex + fed {
                self.fed[k - complex]
            } else {
                self.aux[k - complex - fed]
            } as usize;
            let slots = self.chains[t].as_ref().map_or(0, |c| c.fx.len());
            for slot in 0..slots {
                let Some(bus) = self.chains[t].as_ref().and_then(|c| c.fx[slot].key_bus()) else {
                    continue;
                };
                let filled = self.latency.bus.get(bus - 1).copied().unwrap_or(0);
                let wait = self.delay_to_effect(t, slot).saturating_sub(filled);
                if let Some(chain) = self.chains[t].as_mut() {
                    chain.fx[slot].key_delay.set(wait);
                }
            }
        }
    }

    /// Notes when strip `t`, whose fader is `fader` samples late, reaches the buses it plays
    /// into.
    fn fill_buses(&mut self, t: usize, fader: u32, after: u32) {
        let route = &self.routes[t];
        let bus = &mut self.latency.bus;
        let mut reach = |b: u16, at: u32| {
            if let Some(slot) = usize::from(b).checked_sub(1).and_then(|b| bus.get_mut(b)) {
                *slot = (*slot).max(at);
            }
        };
        reach(route.output, fader.saturating_add(after));
        if route.bus_in == 0 {
            for (slot, s) in route.sends.iter().enumerate() {
                let wait = self.pdc[t].as_ref().map_or(0, |p| p.send_len(slot));
                reach(s.bus, fader.saturating_add(wait));
            }
        }
    }

    /// The same for the pads of a Drum Machine, which leave before the track's strip.
    fn fill_buses_from_pads(&mut self, t: usize) {
        let instrument = self.sf[t].as_ref().map_or(0, |p| p.latency_samples()) as u32;
        let Some(pdc) = self.pdc[t].as_ref() else {
            return;
        };
        for (b, wait) in pdc.pad_lens() {
            let bus = usize::from(b).checked_sub(1);
            if let Some(slot) = bus.and_then(|b| self.latency.bus.get_mut(b)) {
                *slot = (*slot).max(instrument.saturating_add(wait));
            }
        }
    }

    /// The delay from the playhead to the input of effect `slot` of strip `t`: what reaches it
    /// was made that many samples ago.
    pub(super) fn delay_to_effect(&self, t: usize, slot: usize) -> u32 {
        let from_bus = self.latency.input[t];
        let instrument = self.sf[t].as_ref().map_or(0, |p| p.latency_samples());
        let chain = self.chains[t].as_ref();
        // A strip with a side chain waits ahead of its effects (see `run_strip`).
        let waited = if chain.is_some_and(|c| c.has_side_chain()) {
            self.pdc[t].as_ref().map_or(0, |p| p.lengths().0)
        } else {
            0
        };
        let before: usize = instrument
            + waited
            + chain.map_or(0, |c| {
                c.fx.iter()
                    .take(slot)
                    .map(|f| f.latency_samples())
                    .sum::<usize>()
            });
        from_bus.saturating_add(before as u32)
    }
}
