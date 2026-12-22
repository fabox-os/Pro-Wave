//! Where the mix's signals are in time: the strips' effects (and instruments) look ahead, so
//! what reaches a fader or the Stereo Out is behind the playhead. Plug-in delay compensation
//! (the app's `Command::SetPdc`) lines the strips up; the metronome and the automation have to
//! wait as long.

use super::{EngineCore, MAX_TRACKS};

/// The delays of the mix, in samples, measured from the strips' effects and compensation.
pub(super) struct Latency {
    /// From the playhead to each strip's fader and sends (only filled for the strips that run
    /// on their own; the others have no delay).
    pub(super) fader: Vec<u32>,
    /// When the signals that feed the buses arrive there.
    pub(super) bus_arrival: u32,
    /// From the playhead to the Stereo Out: what the metronome waits.
    pub(super) total: u32,
}

impl Latency {
    pub(super) fn new() -> Self {
        Self {
            fader: vec![0; MAX_TRACKS],
            bus_arrival: 0,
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
        let (mut bus_arrival, mut total) = (0u32, 0u32);
        for k in 0..self.complex.len() {
            let t = self.complex[k] as usize;
            let (before, after) = pdc(self, t);
            let fader = chain(self, t).saturating_add(before);
            self.latency.fader[t] = fader;
            bus_arrival = bus_arrival.max(fader);
            if self.routes[t].output == 0 {
                total = total.max(fader.saturating_add(after));
            }
        }
        // A plain strip can still have an instrument that is late.
        for k in 0..self.sf_tracks.len() {
            let t = self.sf_tracks[k] as usize;
            if self.strip_kind[t] == 0 {
                let fader = chain(self, t);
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
            let fader = bus_arrival
                .saturating_add(chain(self, t))
                .saturating_add(before);
            self.latency.fader[t] = fader;
            if self.routes[t].output == 0 {
                total = total.max(fader.saturating_add(after));
            }
        }
        self.latency.bus_arrival = bus_arrival;
        self.latency.total = total;
    }

    /// The delay from the playhead to the input of effect `slot` of strip `t`: what reaches it
    /// was made that many samples ago.
    pub(super) fn delay_to_effect(&self, t: usize, slot: usize) -> u32 {
        let from_bus = if self.strip_kind[t] >= 2 {
            self.latency.bus_arrival
        } else {
            0
        };
        let instrument = self.sf[t].as_ref().map_or(0, |p| p.latency_samples());
        let before: usize = instrument
            + self.chains[t].as_ref().map_or(0, |c| {
                c.fx.iter()
                    .take(slot)
                    .map(|f| f.latency_samples())
                    .sum::<usize>()
            });
        from_bus.saturating_add(before as u32)
    }
}
