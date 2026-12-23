//! One strip with effects or sends over a segment of frames. The job holds everything it
//! touches, so strips that do not depend on each other can run on any thread.

use super::{run_chain, FxTap};
use crate::fx::{Chain, Pdc};
use crate::pan::pan_gains;
use crate::routing::{send_gain, Route, MAX_SENDS};

/// Frames mixed at a time at most. Shorter when a side chain or the Atmos room needs it, or
/// when there are very many strips.
pub(super) const MAX_SEGMENT: usize = 256;
/// The lane of the strip's own output, after the lanes of the send slots.
pub(super) const MAIN: usize = MAX_SENDS;
const LANES: usize = MAX_SENDS + 1;

/// A strip's signal and settings over one segment. Made off the audio thread.
pub(super) struct StripJob {
    /// Its place in the order the strips run.
    pub index: usize,
    pub track: usize,
    pub frames: usize,
    pub route: Route,
    pub audible: bool,
    pub width: Option<f32>,
    pub chain: Option<Box<Chain>>,
    pub pdc: Option<Box<Pdc>>,
    pub tap: Option<Box<FxTap>>,
    /// The fader and pan gains `[ll, rr, lr, rl]` of each frame.
    pub gains: Box<[[f32; 4]]>,
    /// The send levels of each frame.
    pub levels: Box<[[f32; MAX_SENDS]]>,
    /// The signal in the effects.
    x_l: Box<[f32]>,
    x_r: Box<[f32]>,
    /// What goes to each send's bus and to the strip's own output.
    out: Box<[[f64; 2]]>,
    pub pre_peak: (f32, f32),
    pub peak: (f32, f32),
}

/// Where a fader is, without its pan: read back from the four gains the pan law made of it
/// (see [`pan_gains`]).
fn fader_gain([ll, rr, lr, _]: [f32; 4], width: Option<f32>) -> f32 {
    match width {
        None => ((ll * ll + rr * rr) * 0.5).sqrt(),
        Some(_) => ll.hypot(lr),
    }
}

impl StripJob {
    pub fn new() -> Box<Self> {
        let zeros = || vec![0.0; MAX_SEGMENT].into_boxed_slice();
        Box::new(Self {
            index: 0,
            track: 0,
            frames: 0,
            route: Route::default(),
            audible: true,
            width: None,
            chain: None,
            pdc: None,
            tap: None,
            gains: vec![[0.0; 4]; MAX_SEGMENT].into_boxed_slice(),
            levels: vec![[0.0; MAX_SENDS]; MAX_SEGMENT].into_boxed_slice(),
            x_l: zeros(),
            x_r: zeros(),
            out: vec![[0.0; 2]; LANES * MAX_SEGMENT].into_boxed_slice(),
            pre_peak: (0.0, 0.0),
            peak: (0.0, 0.0),
        })
    }

    /// Frame `i` of what the strip hears: its own sound and the bus it listens to.
    #[inline]
    pub fn set_input(&mut self, i: usize, l: f64, r: f64) {
        // The effects work in 32 bits.
        let (l, r) = if self.audible { (l, r) } else { (0.0, 0.0) };
        self.x_l[i] = l as f32;
        self.x_r[i] = r as f32;
    }

    /// What lane `lane` (a send slot, or [`MAIN`]) puts out.
    pub fn lane(&self, lane: usize) -> &[[f64; 2]] {
        &self.out[lane * MAX_SEGMENT..][..self.frames]
    }

    /// Effects, delay compensation, pre-fader sends, fader and pan and post-fader sends.
    /// `key(bus, frame)` is what bus `bus` (from 1) carries, for the side chains.
    pub fn run(&mut self, key: impl Fn(usize, usize) -> Option<(f32, f32)>) {
        self.effects(key);
        self.fader();
    }

    fn effects(&mut self, key: impl Fn(usize, usize) -> Option<(f32, f32)>) {
        let n = self.frames;
        let (l, r) = (&mut self.x_l[..n], &mut self.x_r[..n]);
        // With a side chain, the strip waits ahead of its effects, so that they hear it at
        // the time of the buses they listen to.
        let keyed = self.chain.as_ref().is_some_and(|c| c.has_side_chain());
        let mut wait = |l: &mut [f32], r: &mut [f32]| {
            if let Some(pdc) = self.pdc.as_mut() {
                for (l, r) in l.iter_mut().zip(r.iter_mut()) {
                    (*l, *r) = pdc.delay_before(*l, *r);
                }
            }
        };
        if keyed {
            wait(l, r);
        }
        if let Some(chain) = self.chain.as_deref_mut() {
            match self.tap.as_deref_mut() {
                None => chain.process_block(l, r, &key),
                Some(tap) => {
                    for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
                        (*l, *r) = run_chain(chain, Some(&mut *tap), (*l, *r), |b| key(b, i));
                    }
                }
            }
        }
        if !keyed {
            wait(l, r);
        }
        self.pre_peak = l
            .iter()
            .zip(r.iter())
            .fold((0.0, 0.0), |p: (f32, f32), (l, r)| {
                (p.0.max(l.abs()), p.1.max(r.abs()))
            });
    }

    fn fader(&mut self) {
        let n = self.frames;
        let (sends, main) = self.out.split_at_mut(MAIN * MAX_SEGMENT);
        let main = &mut main[..n];
        let x = self.x_l[..n].iter().zip(&self.x_r[..n]);
        for ((y, (l, r)), g) in main.iter_mut().zip(x).zip(self.gains.iter()) {
            let (xl, xr) = (f64::from(*l), f64::from(*r));
            let [ll, rr, lr, rl] = g.map(f64::from);
            *y = [xl * ll + xr * rl, xr * rr + xl * lr];
        }
        // An Aux strip feeds no bus.
        if self.route.bus_in == 0 {
            for (slot, lane) in sends
                .as_chunks_mut::<MAX_SEGMENT>()
                .0
                .iter_mut()
                .enumerate()
            {
                let s = self.route.sends[slot];
                if s.bus == 0 {
                    continue;
                }
                // A send with its own position is panned anew only when its fader moves.
                let mut panned: Option<(u32, [f64; 4])> = None;
                for (i, out) in lane[..n].iter_mut().enumerate() {
                    let before = (f64::from(self.x_l[i]), f64::from(self.x_r[i]));
                    let after = (main[i][0], main[i][1]);
                    let (l, r) = match s.tap.pan {
                        Some(pan) => {
                            let fader = if s.pre {
                                1.0
                            } else {
                                fader_gain(self.gains[i], self.width)
                            };
                            let [ll, rr, lr, rl] = match panned {
                                Some((at, g)) if at == fader.to_bits() => g,
                                _ => {
                                    let g = pan_gains(fader, pan, self.width).map(f64::from);
                                    panned = Some((fader.to_bits(), g));
                                    g
                                }
                            };
                            (before.0 * ll + before.1 * rl, before.1 * rr + before.0 * lr)
                        }
                        None if s.pre => before,
                        None if s.tap.before_pan => {
                            let fader = f64::from(fader_gain(self.gains[i], self.width));
                            (before.0 * fader, before.1 * fader)
                        }
                        None => after,
                    };
                    let g = if self.audible {
                        f64::from(send_gain(self.levels[i][slot]))
                    } else {
                        0.0
                    };
                    let mut x = (l * g, r * g);
                    // A send that waits for its bus keeps running while the strip is silent,
                    // so what left before a mute still arrives.
                    if let Some(pdc) = self.pdc.as_mut() {
                        x = pdc.delay_send(slot, x.0, x.1);
                    }
                    *out = [x.0, x.1];
                }
            }
        }
        self.peak = (0.0, 0.0);
        if self.audible {
            for y in main.iter() {
                self.peak.0 = self.peak.0.max(y[0].abs() as f32);
                self.peak.1 = self.peak.1.max(y[1].abs() as f32);
            }
        }
        // The compensation after the fader keeps running while the strip is silent, so its
        // timing is right the moment it is heard.
        if let Some(pdc) = self.pdc.as_mut() {
            for y in main.iter_mut() {
                let (a, b) = pdc.delay_after(y[0] as f32, y[1] as f32);
                *y = [f64::from(a), f64::from(b)];
            }
        }
    }
}
