//! The oracle of the compressor's cached settings: the sample written out as it was before
//! `Coeffs`, everything worked out anew each time, compared bit for bit.
// The channel number indexes several arrays at once.
#![allow(clippy::needless_range_loop)]

use super::*;

struct Plain {
    sr: f32,
    v: [f32; 15],
    reduction: f32,
    slow: f32,
    mean_square: f32,
    side: [Biquad; 2],
    heard: [f32; 2],
    limit: f32,
    dc: [[f32; 2]; 2],
    make_up: Smooth,
}

impl Plain {
    fn new(c: &Compressor) -> Self {
        Self {
            sr: c.sr,
            v: c.v,
            reduction: c.reduction,
            slow: c.slow,
            mean_square: c.mean_square,
            side: c.side,
            heard: c.heard,
            limit: c.limit,
            dc: c.dc,
            make_up: c.make_up,
        }
    }

    fn level_db(&mut self, x: [f32; 2], model: Model) -> f32 {
        let mut s = x;
        if self.v[idx::SIDE_FILTER] > 20.5 {
            for ch in 0..2 {
                s[ch] = self.side[ch].tick(s[ch]);
            }
        }
        let peak = s[0].abs().max(s[1].abs());
        let rms = match model {
            Model::Platinum => self.v[idx::DETECTOR] >= 0.5,
            Model::StudioVca | Model::VintageVca | Model::Opto => true,
            _ => false,
        };
        if rms {
            let square = 0.5 * (s[0] * s[0] + s[1] * s[1]);
            self.mean_square += (square - self.mean_square) * one_pole(8.0, self.sr);
            gain_to_db(self.mean_square.sqrt() * std::f32::consts::SQRT_2)
        } else {
            gain_to_db(peak)
        }
    }

    fn process(&mut self, l: f32, r: f32, key: Option<(f32, f32)>) -> (f32, f32) {
        let v = self.v;
        let model = Model::from_param(v[idx::MODEL]);
        let feedback = model.feedback() && key.is_none();
        let heard = match key {
            Some((a, b)) => [a, b],
            None if feedback => self.heard,
            None => [l, r],
        };
        let level = self.level_db(heard, model);
        let ratio = v[idx::RATIO];
        let target = if feedback {
            let over = reduction_for(level, v[idx::THRESHOLD], f32::INFINITY, knee_db(&v));
            over * (ratio - 1.0)
        } else {
            reduction_for(level, v[idx::THRESHOLD], ratio, knee_db(&v))
        };
        let mut attack = v[idx::ATTACK] * model.attack_factor();
        if model == Model::Opto {
            attack = attack.max(10.0);
        }
        let rising = target > self.reduction;
        let mut k = one_pole(if rising { attack } else { v[idx::RELEASE] }, self.sr);
        if feedback {
            k = k.min(0.5 / ratio.max(1.0));
        }
        self.reduction += (target - self.reduction) * k;
        self.reduction = self.reduction.clamp(0.0, 100.0);
        let mut reduction = self.reduction;
        if matches!(model, Model::VintageVca | Model::Opto) {
            let up = self.reduction > self.slow;
            let ms = if up { 400.0 } else { v[idx::RELEASE] * 8.0 };
            self.slow += (self.reduction - self.slow) * one_pole(ms, self.sr);
            reduction = reduction.max(self.slow * 0.6);
        }
        let gain = db_to_gain(-reduction) * self.make_up.next();
        let mut out = [l * gain, r * gain];
        self.heard = [l * db_to_gain(-reduction), r * db_to_gain(-reduction)];
        let (even, drive) = model.colour();
        for ch in 0..2 {
            let mut y = out[ch];
            if drive > 0.0 {
                let g = 1.0 + drive;
                y = y * (1.0 - drive) + (y * g).tanh() / g * drive;
            }
            if even > 0.0 {
                let harmonic = y * y * even;
                let [last_in, last_out] = self.dc[ch];
                let blocked = harmonic - last_in + 0.995 * last_out;
                self.dc[ch] = [harmonic, blocked];
                y += blocked;
            }
            out[ch] = match v[idx::DISTORTION].round() as i32 {
                1 => (y * 1.2).tanh() / 1.2,
                2 => (y * 3.0).tanh() / 2.0,
                3 => y.clamp(-1.0, 1.0),
                _ => y,
            };
        }
        if v[idx::LIMITER] >= 0.5 {
            let ceiling = db_to_gain(v[idx::LIMITER_THRESHOLD]);
            let peak = out[0].abs().max(out[1].abs());
            let want = (ceiling / peak.max(1e-9)).min(1.0);
            self.limit = if want < self.limit {
                want
            } else {
                self.limit + (want - self.limit) * one_pole(50.0, self.sr)
            };
            out = [out[0] * self.limit, out[1] * self.limit];
        }
        let mix = v[idx::MIX] / 100.0;
        (
            l * (1.0 - mix) + out[0] * mix,
            r * (1.0 - mix) + out[1] * mix,
        )
    }
}

/// Noise whose loudness sweeps from silence to over full scale, so that the level crosses
/// every threshold and knee many times, with exact silences.
fn signal(n: usize) -> Vec<(f32, f32)> {
    let mut seed = 0x2545_f491_u32;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    (0..n)
        .map(|i| {
            let db = -90.0 + 96.0 * ((i % 7_000) as f32 / 7_000.0);
            let g = if (i / 3_000) % 5 == 4 {
                0.0
            } else {
                db_to_gain(db)
            };
            (noise() * g, noise() * g)
        })
        .collect()
}

#[test]
fn the_cached_settings_give_the_bits_of_the_plain_sample() {
    let x = signal(60_000);
    for model in 0..MODELS.len() {
        for variant in 0..4 {
            let mut v: [f32; 15] = std::array::from_fn(|i| PARAMS[i].default);
            v[idx::MODEL] = model as f32;
            v[idx::THRESHOLD] = [-18.0, -60.0, 0.0, -30.0][variant];
            v[idx::KNEE] = [0.5, 0.0, 1.0, 0.25][variant];
            v[idx::RATIO] = [3.0, 20.0, 1.0, 8.0][variant];
            v[idx::DETECTOR] = (variant % 2) as f32;
            v[idx::SIDE_FILTER] = [20.0, 20.0, 400.0, 150.0][variant];
            v[idx::DISTORTION] = variant as f32;
            v[idx::LIMITER] = (variant / 2) as f32;
            v[idx::MIX] = [100.0, 100.0, 50.0, 100.0][variant];
            v[idx::AUTO_GAIN] = (variant % 3) as f32;
            let mut fast = Compressor::new(48_000.0);
            fast.set(&v);
            let mut plain = Plain::new(&fast);
            for (i, &(l, r)) in x.iter().enumerate() {
                let key = (variant == 3 && i % 2_000 > 1_000).then_some((r, l));
                let a = fast.process(l, r, key);
                let b = plain.process(l, r, key);
                assert_eq!(
                    (a.0.to_bits(), a.1.to_bits()),
                    (b.0.to_bits(), b.1.to_bits()),
                    "model {model}, variant {variant}, sample {i}"
                );
            }
            assert_eq!(fast.reduction.to_bits(), plain.reduction.to_bits());
        }
    }
}
