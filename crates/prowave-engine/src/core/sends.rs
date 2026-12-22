//! A strip's sends into the buses, sample by sample.

use super::EngineCore;
use crate::pan::pan_gains;
use crate::routing::{send_gain, SendSpec, MAX_SENDS};

impl EngineCore {
    /// The pre-fader (`pre`) or post-fader sends of strip `t`. `before` is the strip's signal
    /// ahead of its fader and `after` behind its fader and pan. A send that waits for its bus
    /// keeps running while the strip is silent, so what left before a mute still arrives.
    #[inline]
    pub(super) fn run_sends(
        &mut self,
        t: usize,
        sends: &[SendSpec; MAX_SENDS],
        pre: bool,
        audible: bool,
        before: (f64, f64),
        after: (f64, f64),
    ) {
        for (slot, s) in sends.iter().enumerate() {
            if s.bus == 0 || s.pre != pre {
                continue;
            }
            let (l, r) = match s.tap.pan {
                Some(pan) => {
                    let fader = if pre { 1.0 } else { self.fader_gain(t) };
                    let [ll, rr, lr, rl] = pan_gains(fader, pan, self.pan_width[t]);
                    let (l, r) = before;
                    (
                        l * f64::from(ll) + r * f64::from(rl),
                        r * f64::from(rr) + l * f64::from(lr),
                    )
                }
                None if s.tap.before_pan && !pre => {
                    let fader = f64::from(self.fader_gain(t));
                    (before.0 * fader, before.1 * fader)
                }
                None => after,
            };
            let level = self.auto_send[t][slot].unwrap_or(s.level);
            let g = if audible {
                send_gain(level) as f64
            } else {
                0.0
            };
            let mut x = (l * g, r * g);
            if let Some(pdc) = self.pdc[t].as_mut() {
                x = pdc.delay_send(slot, x.0, x.1);
            }
            self.bus_l[s.bus as usize - 1] += x.0;
            self.bus_r[s.bus as usize - 1] += x.1;
        }
    }

    /// Where strip `t`'s fader is now, without its pan: read back from the four gains the
    /// pan law made of it (see [`pan_gains`]).
    fn fader_gain(&self, t: usize) -> f32 {
        let ll = self.track_gain_l[t];
        match self.pan_width[t] {
            None => ((ll * ll + self.track_gain_r[t] * self.track_gain_r[t]) * 0.5).sqrt(),
            Some(_) => ll.hypot(self.track_gain_lr[t]),
        }
    }
}
