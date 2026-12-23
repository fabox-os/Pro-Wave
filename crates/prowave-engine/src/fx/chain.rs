//! The effects of one channel strip, in order, a frame or a block at a time.

use super::{Fx, State, MAX_INSERTS};

/// The effects of one channel strip, in order.
#[derive(Clone, Debug, Default)]
pub struct Chain {
    pub fx: Vec<Fx>,
}

impl Chain {
    /// A chain of at most [`MAX_INSERTS`] effects.
    pub fn new(mut fx: Vec<Fx>) -> Self {
        fx.truncate(MAX_INSERTS);
        Self { fx }
    }

    /// Tells every hosted plug-in in the chain where the song is at the first frame of the next
    /// buffer, at sample rate `rate`.
    pub fn set_clock(&mut self, clock: &crate::plugin::HostPosition, rate: f32) {
        for fx in self.fx.iter_mut() {
            fx.set_clock(clock, rate);
        }
    }

    /// Offline rendering on or off for every hosted plug-in in the chain.
    pub fn set_offline(&mut self, offline: bool) {
        for f in self.fx.iter_mut() {
            f.set_offline(offline);
        }
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        self.process_keyed(l, r, &[], &[])
    }

    /// [`Self::process`] where the side chains listen to the buses `keys_l` and `keys_r`
    /// (bus 1 first).
    #[inline]
    pub fn process_keyed(&mut self, l: f32, r: f32, keys_l: &[f32], keys_r: &[f32]) -> (f32, f32) {
        let key = |b: usize| Some((*keys_l.get(b - 1)?, *keys_r.get(b - 1)?));
        self.process_from(l, r, key)
    }

    /// [`Self::process`] where `key` gives what bus `bus` (from 1) carries.
    #[inline]
    pub(crate) fn process_from(
        &mut self,
        mut l: f32,
        mut r: f32,
        key: impl Fn(usize) -> Option<(f32, f32)>,
    ) -> (f32, f32) {
        for f in self.fx.iter_mut() {
            let heard = f.key_bus().and_then(&key);
            (l, r) = f.process_keyed(l, r, heard);
        }
        (l, r)
    }

    /// [`Self::process_keyed`] over a block, one effect after the other. `key` gives the side
    /// chain that bus `bus` (from 1) carries at frame `frame` of the block.
    pub(crate) fn process_block(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        key: impl Fn(usize, usize) -> Option<(f32, f32)>,
    ) {
        for f in self.fx.iter_mut() {
            let bus = f.key_bus();
            for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
                (*l, *r) = f.process_keyed(*l, *r, bus.and_then(|b| key(b, i)));
            }
        }
    }

    /// Whether an effect in the chain listens to a bus.
    pub(crate) fn has_side_chain(&self) -> bool {
        self.fx.iter().any(|f| !f.bypass && f.key_bus().is_some())
    }

    /// [`Self::process_keyed`] that also reports what effect `slot` heard: its input, and its
    /// side chain or, without one, its output, each summed to mono.
    pub(crate) fn process_tapped(
        &mut self,
        mut l: f32,
        mut r: f32,
        keys: impl Fn(usize) -> Option<(f32, f32)>,
        slot: usize,
        heard: &mut [f32; 2],
    ) -> (f32, f32) {
        for (i, f) in self.fx.iter_mut().enumerate() {
            let key = f.key_bus().and_then(&keys);
            let input = 0.5 * (l + r);
            (l, r) = f.process_keyed(l, r, key);
            if i == slot {
                let other = key.unwrap_or((l, r));
                *heard = [input, 0.5 * (other.0 + other.1)];
            }
        }
        (l, r)
    }

    /// The largest gain reduction of the compressors in the chain, in dB.
    pub fn reduction_db(&self) -> f32 {
        self.fx.iter().map(Fx::reduction_db).fold(0.0, f32::max)
    }

    /// The first pitch corrector's reading (see [`Fx::pitch_reading`]), NaN when there is none.
    pub fn pitch_reading(&self) -> [f32; 3] {
        self.fx
            .iter()
            .find_map(Fx::pitch_reading)
            .unwrap_or([f32::NAN; 3])
    }

    /// The loudest Space Designer input level in the chain (linear).
    pub fn input_level(&self) -> f32 {
        self.fx.iter().map(Fx::input_level).fold(0.0, f32::max)
    }

    /// The delay of the whole chain, in samples.
    pub fn latency_samples(&self) -> usize {
        self.fx.iter().map(Fx::latency_samples).sum()
    }

    /// Automation: moves parameter `param` of effect `slot` (no effect there: nothing).
    pub fn set_param(&mut self, slot: usize, param: usize, value: f32) {
        if let Some(fx) = self.fx.get_mut(slot) {
            fx.set_param(param, value);
        }
    }

    /// Automation: moves parameter `param` of effect `slot` to position `norm` (0..=1) along
    /// the parameter's range.
    pub fn set_param_norm(&mut self, slot: usize, param: usize, norm: f32) {
        if let Some(fx) = self.fx.get_mut(slot) {
            if let State::Plugin(s) = &mut fx.state {
                // A hosted plug-in takes any of its own parameters, not only the generic ones.
                s.set_param(param, norm);
            } else if let Some(info) = fx.kind().params().get(param) {
                fx.set_param(param, info.from_norm(norm));
            }
        }
    }

    /// Puts every effect back to the parameters the user set.
    pub fn restore(&mut self) {
        self.fx.iter_mut().for_each(Fx::restore);
    }
}
