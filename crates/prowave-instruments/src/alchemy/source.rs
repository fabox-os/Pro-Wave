//! Source B: a sample played at the note's speed, or cut into grains; and the built-in
//! sound it plays until a file is loaded.
use crate::dsp::{sine, Noise};
use crate::sample::Sample;

/// A tone made in code: a soft chord of partials whose colour moves along its length, at
/// middle C. It loops without a click.
pub fn built_in() -> Sample {
    const RATE: f32 = 32_000.0;
    const LEN: usize = 64_000;
    let root = 261.625_56_f32;
    let mut data = vec![0.0; LEN];
    for (i, out) in data.iter_mut().enumerate() {
        let t = i as f32 / LEN as f32;
        let secs = i as f32 / RATE;
        let mut x = 0.0;
        for h in 1..=12u32 {
            // The formant moves up from the third to the ninth partial and back.
            let centre = 3.0 + 6.0 * (0.5 - 0.5 * (t * std::f32::consts::TAU).cos());
            let gain = (-((h as f32 - centre) / 2.0).powi(2)).exp() + 0.25 / h as f32;
            // Whole cycles in the file, so the end meets the start.
            let cycles = (root * h as f32 * LEN as f32 / RATE).round();
            x += sine(t * cycles + h as f32 * 0.31) * gain;
        }
        *out = x * 0.18 * (1.0 + 0.15 * sine(secs * 2.0));
    }
    Sample {
        data: data.into(),
        rate: RATE,
        root: 60,
    }
}

#[derive(Clone, Copy, Default)]
struct Grain {
    pos: f64,
    step: f64,
    age: u32,
    len: u32,
}

const GRAINS: usize = 8;

/// The playing state of source B for one voice.
#[derive(Clone, Copy, Default)]
pub struct Player {
    pos: f64,
    grains: [Grain; GRAINS],
    wait: f32,
}

/// The granular settings.
#[derive(Clone, Copy)]
pub struct Cloud {
    pub position: f32,
    pub length: f32,
    pub interval: f32,
    pub spray: f32,
    pub spread_cents: f32,
}

impl Player {
    pub fn start(&mut self, sample: &Sample, position: f32) {
        *self = Player::default();
        self.pos = f64::from(position.clamp(0.0, 1.0)) * (sample.data.len() - 1) as f64;
    }

    /// The next sample of plain playback; `step` is samples of the file per output sample.
    pub fn play(&mut self, sample: &Sample, step: f64, looped: bool) -> f32 {
        let len = sample.data.len() as f64;
        if self.pos >= len {
            if !looped {
                return 0.0;
            }
            self.pos %= len;
        }
        let x = sample.at(self.pos);
        self.pos += step;
        x
    }

    /// The next sample of the grain cloud.
    pub fn grains(&mut self, sample: &Sample, step: f64, c: &Cloud, noise: &mut Noise) -> f32 {
        self.wait -= 1.0;
        if self.wait <= 0.0 {
            self.wait += c.interval.max(1.0);
            if let Some(g) = self.grains.iter_mut().find(|g| g.age >= g.len) {
                let jitter = noise.next() * c.spray;
                let at = (c.position + jitter).rem_euclid(1.0);
                let detune = f64::from(noise.next() * c.spread_cents / 1200.0).exp2();
                *g = Grain {
                    pos: f64::from(at) * (sample.data.len() - 1) as f64,
                    step: step * detune,
                    age: 0,
                    len: c.length.max(8.0) as u32,
                };
            }
        }
        let mut out = 0.0;
        for g in self.grains.iter_mut().filter(|g| g.age < g.len) {
            let t = g.age as f32 / g.len as f32;
            let window = 0.5 - 0.5 * (t * std::f32::consts::TAU).cos();
            let pos = g.pos.rem_euclid(sample.data.len() as f64);
            out += sample.at(pos) * window;
            g.pos += g.step;
            g.age += 1;
        }
        // Keep the level about steady whatever the overlap.
        let overlap = (c.length / c.interval.max(1.0)).clamp(1.0, GRAINS as f32);
        out / overlap.sqrt()
    }
}
