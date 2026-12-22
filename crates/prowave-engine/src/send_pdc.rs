//! Delay compensation on the paths that leave a strip besides its output: its sends and a
//! Drum Machine pad's sends. Once a strip fed from a bus feeds another one, the buses no longer
//! all fill at the same time, so each path into a bus has its own delay.

use crate::fx::Pdc;
use crate::routing::MAX_SENDS;
use prowave_fx::dsp::Line;

/// The longest delay, as for the strip's own compensation (4 s at 48 kHz).
const MAX_DELAY: u32 = 192_000;

/// Samples each path into a bus waits, on top of the strip's own delay.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SendDelays {
    /// The strip's send slots.
    pub slots: [u32; MAX_SENDS],
    /// A Drum Machine's pads, one entry per bus they send to: (bus, samples). The pads leave
    /// from their own strips, before the track's effects, so they wait for those too.
    pub pads: Vec<(u16, u32)>,
}

/// One stereo delay. Made off the audio thread with its exact length.
#[derive(Clone, Debug)]
struct Lane {
    lines: [Line; 2],
    len: u32,
}

impl Lane {
    fn new(samples: u32) -> Option<Self> {
        let len = samples.min(MAX_DELAY);
        (len > 0).then(|| Self {
            lines: [Line::new(len as usize), Line::new(len as usize)],
            len,
        })
    }

    #[inline]
    fn through(&mut self, l: f32, r: f32) -> (f32, f32) {
        self.lines[0].push(l);
        self.lines[1].push(r);
        let at = self.len as f32;
        (self.lines[0].read(at), self.lines[1].read(at))
    }
}

/// The delay lines of [`SendDelays`].
#[derive(Clone, Debug)]
pub(crate) struct SendLines {
    slots: [Option<Lane>; MAX_SENDS],
    pads: Vec<(u16, Lane)>,
}

impl Pdc {
    /// Adds the delays of the strip's sends and of its pads' sends.
    pub fn with_sends(mut self, delays: &SendDelays) -> Self {
        let lines = SendLines {
            slots: delays.slots.map(Lane::new),
            pads: delays
                .pads
                .iter()
                .filter_map(|&(bus, samples)| Lane::new(samples).map(|lane| (bus, lane)))
                .collect(),
        };
        let needed = !lines.pads.is_empty() || lines.slots.iter().any(Option::is_some);
        self.sends = needed.then(|| Box::new(lines));
        self
    }

    /// Samples send slot `slot` waits.
    pub(crate) fn send_len(&self, slot: usize) -> u32 {
        let lane = self
            .sends
            .as_ref()
            .and_then(|s| s.slots.get(slot)?.as_ref());
        lane.map_or(0, |l| l.len)
    }

    /// The buses the pads' sends wait for, and how long.
    pub(crate) fn pad_lens(&self) -> impl Iterator<Item = (u16, u32)> + '_ {
        self.sends
            .iter()
            .flat_map(|s| s.pads.iter().map(|(bus, lane)| (*bus, lane.len)))
    }

    /// One frame of send slot `slot`, as late as it has to be. In 64 bits where it does not
    /// wait; the delay line holds 32.
    #[inline]
    pub(crate) fn delay_send(&mut self, slot: usize, l: f64, r: f64) -> (f64, f64) {
        let lane = self
            .sends
            .as_mut()
            .and_then(|s| s.slots.get_mut(slot)?.as_mut());
        match lane {
            Some(lane) => {
                let (a, b) = lane.through(l as f32, r as f32);
                (f64::from(a), f64::from(b))
            }
            None => (l, r),
        }
    }

    /// One frame of the pads' send to `bus`, as late as it has to be.
    #[inline]
    pub(crate) fn delay_pad(&mut self, bus: u16, l: f32, r: f32) -> (f32, f32) {
        let lane = self
            .sends
            .as_mut()
            .and_then(|s| s.pads.iter_mut().find(|p| p.0 == bus));
        match lane {
            Some((_, lane)) => lane.through(l, r),
            None => (l, r),
        }
    }
}
