//! A pad's channel strip: its filter, insert effects, fader and pan, mute and solo, and sends
//! to the mixer's buses.

use std::f32::consts::FRAC_PI_4;

use super::PadSettings;
use crate::fx::Chain;
use crate::sampler::filter::{Coeffs, Stage};
use crate::send_gain;

/// How long a strip's inserts keep running after its pad stopped, in seconds (their tails).
pub(super) const TAIL_SECONDS: f32 = 8.0;

/// One pad's strip. Built and changed without allocating, apart from its insert chain which is
/// made off the audio thread.
#[derive(Default)]
pub(super) struct Strip {
    pub(super) chain: Option<Box<Chain>>,
    coeffs: Coeffs,
    filter: [Stage; 2],
    pub(super) gain_l: f32,
    pub(super) gain_r: f32,
    /// Frames left before the idle inserts are skipped.
    pub(super) tail: u32,
}

impl Strip {
    /// Takes over the fader, pan and filter of `s`.
    pub(super) fn set(&mut self, s: &PadSettings, sr: f32) {
        let level = 10f32.powf(s.level_db / 20.0);
        let angle = (s.pan + 1.0) * FRAC_PI_4;
        self.gain_l = level * angle.cos();
        self.gain_r = level * angle.sin();
        if s.filter.is_some() {
            self.coeffs = Coeffs::new(s.cutoff_hz, s.resonance, sr);
        }
    }

    /// The filter and inserts, then the fader and pan.
    pub(super) fn process(&mut self, s: &PadSettings, mut l: f32, mut r: f32) -> (f32, f32) {
        if let Some(mode) = s.filter {
            l = self.filter[0].process(l, &self.coeffs, mode);
            r = self.filter[1].process(r, &self.coeffs, mode);
        }
        if let Some(chain) = self.chain.as_mut() {
            (l, r) = chain.process(l, r);
        }
        (l * self.gain_l, r * self.gain_r)
    }
}

/// The buses the pads send to, and what they collect this frame.
pub(super) struct Sends {
    buses: [u16; MAX_PAD_BUSES],
    frame: [[f32; 2]; MAX_PAD_BUSES],
    used: usize,
}

/// Distinct buses a kit can send to.
pub(super) const MAX_PAD_BUSES: usize = 16;

impl Sends {
    pub(super) fn new() -> Self {
        Self {
            buses: [0; MAX_PAD_BUSES],
            frame: [[0.0; 2]; MAX_PAD_BUSES],
            used: 0,
        }
    }

    /// The buses any pad sends to (more than [`MAX_PAD_BUSES`] are not sent).
    pub(super) fn set(&mut self, pads: &[PadSettings]) {
        self.used = 0;
        for send in pads.iter().flat_map(|p| p.sends) {
            if send.bus > 0 && !self.buses[..self.used].contains(&send.bus) && {
                self.used < MAX_PAD_BUSES
            } {
                self.buses[self.used] = send.bus;
                self.used += 1;
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.frame = [[0.0; 2]; MAX_PAD_BUSES];
    }

    pub(super) fn add(&mut self, s: &PadSettings, l: f32, r: f32) {
        for send in s.sends.iter().filter(|x| x.bus > 0) {
            if let Some(k) = self.buses[..self.used].iter().position(|b| *b == send.bus) {
                let g = send_gain(send.level);
                self.frame[k][0] += l * g;
                self.frame[k][1] += r * g;
            }
        }
    }

    /// `(bus, left, right)` of this frame.
    pub(super) fn frames(&self) -> impl Iterator<Item = (u16, f32, f32)> + '_ {
        self.buses[..self.used]
            .iter()
            .zip(&self.frame)
            .map(|(b, f)| (*b, f[0], f[1]))
    }
}
