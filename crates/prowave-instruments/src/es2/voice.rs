//! One ES2 voice: three oscillators, two filters and three envelopes.
use super::params::*;
use super::router::{Frame, Mod};
use crate::dsp::{db_gain, pulse, saw, sine, soft_clip, triangle, wrap, Noise};
use crate::env::{Adsr, AdsrTimes};
use crate::expression::NoteExpression;
use crate::filter::{Svf, SvfCoefs};
use crate::param::Settings;

#[derive(Clone, Copy)]
pub struct Voice {
    pub note: u8,
    /// The pitch heard, gliding towards `note`.
    pub pitch: f32,
    pub velocity: f32,
    phase: [f32; 3],
    pub env: [Adsr; 3],
    filters: [Svf; 3],
    /// Seconds since the note started (the vector envelope's clock).
    pub age: f32,
    pub vector_released: f32,
    /// This note's own bend, pressure and timbre.
    pub expr: NoteExpression,
}

impl Voice {
    pub fn new(seed: u32) -> Self {
        let mut n = Noise::new(seed);
        Self {
            note: 60,
            pitch: 60.0,
            velocity: 0.0,
            phase: [n.unit(), n.unit(), n.unit()],
            env: Default::default(),
            filters: Default::default(),
            age: 0.0,
            vector_released: 0.0,
            expr: NoteExpression::default(),
        }
    }

    pub fn start(&mut self, note: u8, velocity: f32, retrigger: bool) {
        self.note = note;
        self.velocity = velocity;
        self.expr = NoteExpression::default();
        if retrigger {
            self.age = 0.0;
            self.vector_released = 0.0;
            self.env.iter_mut().for_each(Adsr::start);
        }
    }

    pub fn release(&mut self) {
        self.env.iter_mut().for_each(Adsr::release);
    }

    pub fn active(&self) -> bool {
        self.env[2].active()
    }

    /// One sample, mono.
    pub fn tick(&mut self, s: &Settings, m: &Mod, f: &Frame, times: &[AdsrTimes; 3]) -> f32 {
        let _ = self.env[0].next(&times[0]);
        let _ = self.env[1].next(&times[1]);
        let amp = self.env[2].next(&times[2]);
        self.age += f.sample_time;
        let dt = m.dt;
        let o2 = self.osc(s.choice(WAVE2), 1, dt[1], m.pw[1], 0.0);
        let o1 = self.osc(s.choice(WAVE1), 0, dt[0], m.pw[0], o2 * m.fm);
        let o3 = self.osc(s.choice(WAVE3), 2, dt[2], m.pw[2], 0.0);
        let mix = (o1 * m.level[0] + o2 * m.level[1] + o3 * m.level[2]) * 0.4;
        let drive = s.get(DRIVE1);
        let x = if drive > 0.0 {
            soft_clip(mix * (1.0 + drive * 8.0)) / (1.0 + drive * 2.0)
        } else {
            mix
        };
        let mode = s.choice(MODE1);
        let first = self.filters[0].mode(x, &m.filter1, mode);
        let parallel = s.choice(ROUTING_MODE) == 1;
        let source = if parallel { x } else { first };
        let mut second = self.filters[1].tick(source, &m.filter2).low;
        if s.choice(SLOPE2) == 1 {
            second = self.filters[2].tick(second, &m.filter2).low;
        }
        let out = if parallel {
            (first + second) * 0.5
        } else {
            second
        };
        out * amp * m.volume
    }

    fn osc(&mut self, wave: usize, i: usize, dt: f32, pw: f32, pm: f32) -> f32 {
        self.phase[i] = wrap(self.phase[i] + dt);
        let t = wrap(self.phase[i] + pm);
        match wave {
            0 => saw(t, dt),
            1 => pulse(t, dt, pw),
            2 => sine(t),
            _ => triangle(t),
        }
    }
}

/// The settings of one voice for the next few samples.
pub fn prepare(s: &Settings, voice: &Voice, f: &Frame, amounts: &[f32]) -> Mod {
    let d = |i: usize| amounts.get(i).copied().unwrap_or(0.0);
    let pitch = |i: usize| {
        let a = d(1 + i) * d(1 + i).abs() + d(4) * d(4).abs();
        a * 24.0
    };
    let semis = [SEMI1, SEMI2, SEMI3];
    let fines = [FINE1, FINE2, FINE3];
    let pws = [PW1, PW2, PW3];
    let levels = [LEVEL1, LEVEL2, LEVEL3];
    let mut dt = [0.0; 3];
    let mut pw = [0.5; 3];
    let mut level = [0.0; 3];
    let weights = if s.on(VECTOR_MIX) {
        Some(triangle_weights(f.vector.0, f.vector.1))
    } else {
        None
    };
    for i in 0..3 {
        let note =
            voice.pitch + f.bend_semis + s.get(semis[i]) + s.get(fines[i]) / 100.0 + pitch(i);
        dt[i] = (crate::dsp::note_hz(note, f.tuning) / f.sample_rate).clamp(0.0, 0.45);
        pw[i] = (s.get(pws[i]) + d(5 + i) * 0.45).clamp(0.02, 0.98);
        level[i] = (s.get(levels[i]) + d(9 + i)).clamp(0.0, 1.5);
        if let Some(w) = weights {
            level[i] *= w[i] * 2.0;
        }
    }
    let env2 = voice.env[1].level;
    let own = voice.expr.cutoff();
    let c1 = s.get(CUTOFF1) * (env2 * s.get(ENV_TO_CUTOFF) * 6.0 + d(12) * 5.0).exp2() * own;
    let c2 = s.get(CUTOFF2) * (d(14) * 5.0).exp2() * own;
    Mod {
        dt,
        pw,
        level,
        fm: (s.get(FM) + d(8)).clamp(0.0, 1.0),
        filter1: SvfCoefs::new(c1, s.get(RESO1) + d(13), f.sample_rate),
        filter2: SvfCoefs::new(c2, s.get(RESO2), f.sample_rate),
        volume: db_gain(s.get(VOLUME)) * (1.0 + d(16)).clamp(0.0, 2.0) * voice.expr.gain(),
    }
}

/// How much each oscillator sounds at (`x`, `y`) of the vector triangle: the top corner is
/// oscillator 1, the lower left 2 and the lower right 3.
pub fn triangle_weights(x: f32, y: f32) -> [f32; 3] {
    let corners: [(f32, f32); 3] = [(0.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    let mut w = [0.0; 3];
    for (w, (cx, cy)) in w.iter_mut().zip(corners) {
        let dist = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        *w = 1.0 / (dist * dist + 0.05);
    }
    let sum: f32 = w.iter().sum();
    w.map(|v| v / sum)
}
