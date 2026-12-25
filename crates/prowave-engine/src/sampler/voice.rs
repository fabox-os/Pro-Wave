//! One sounding note: where it is in its sample, its amplitude envelope, its modulation and its
//! filter.

use prowave_instruments::NoteExpression;
use std::f32::consts::FRAC_PI_4;

use super::filter::{Coeffs, Stage as FilterStage};
use super::modulation::{self, ModEnv, Sources, CONTROL};
use super::settings::{ModDest, ModSource, SamplerSettings, LFOS};
use super::zone::{LoopMode, Zone};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Phase {
    Attack,
    Hold,
    Decay,
    Sustain,
    Release,
}

/// What every voice reads that is not its own.
pub(crate) struct Context<'a> {
    pub(crate) settings: &'a SamplerSettings,
    pub(crate) sr: f32,
    /// The modulation wheel, 0 to 1.
    pub(crate) mod_wheel: f32,
    /// The pitch bend, -1 to 1.
    pub(crate) bend: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Voice {
    pub(crate) active: bool,
    pub(crate) zone: usize,
    pub(crate) key: u8,
    pub(crate) vel: u8,
    pub(crate) pos: f64,
    /// Frames of the sample per output frame, before modulation and pitch bend.
    pub(crate) step_base: f64,
    pub(crate) step: f64,
    /// The level from velocity and the zone's volume.
    pub(crate) gain: f32,
    pub(crate) gain_l: f32,
    pub(crate) gain_r: f32,
    pub(crate) ramp_l: f32,
    pub(crate) ramp_r: f32,
    pub(crate) stage: Phase,
    pub(crate) env: f32,
    pub(crate) attack_step: f32,
    pub(crate) hold_left: u32,
    pub(crate) decay_mul: f32,
    pub(crate) sustain: f32,
    pub(crate) release_mul: f32,
    pub(crate) looping: bool,
    /// The key came up while the sustain pedal was down.
    pub(crate) held_by_pedal: bool,
    pub(crate) age: u32,
    pub(crate) countdown: u32,
    pub(crate) lfo_phase: [f32; LFOS],
    pub(crate) lfo_held: [f32; LFOS],
    pub(crate) lfo_rate_oct: [f32; LFOS],
    pub(crate) rng: u32,
    pub(crate) random: f32,
    pub(crate) env2: ModEnv,
    pub(crate) env3: ModEnv,
    pub(crate) coeffs: Coeffs,
    pub(crate) second: Coeffs,
    pub(crate) filter: [[FilterStage; 2]; 2],
    /// This note's own bend, pressure and timbre (MPE).
    pub(crate) expr: NoteExpression,
}

impl Voice {
    pub(crate) fn idle() -> Self {
        Self {
            active: false,
            zone: 0,
            key: 0,
            vel: 0,
            pos: 0.0,
            step_base: 0.0,
            step: 0.0,
            gain: 0.0,
            gain_l: 0.0,
            gain_r: 0.0,
            ramp_l: 0.0,
            ramp_r: 0.0,
            stage: Phase::Release,
            env: 0.0,
            attack_step: 0.0,
            hold_left: 0,
            decay_mul: 1.0,
            sustain: 1.0,
            release_mul: 0.0,
            looping: false,
            held_by_pedal: false,
            age: 0,
            countdown: 0,
            lfo_phase: [0.0; LFOS],
            lfo_held: [0.0; LFOS],
            lfo_rate_oct: [0.0; LFOS],
            rng: 1,
            random: 0.0,
            env2: ModEnv::default(),
            env3: ModEnv::default(),
            coeffs: Coeffs::default(),
            second: Coeffs::default(),
            filter: Default::default(),
            expr: NoteExpression::default(),
        }
    }

    /// The source values a note has when it starts (the LFOs and envelopes read zero).
    pub(crate) fn start_sources(&self, ctx: &Context<'_>) -> Sources {
        let mut s = Sources::new();
        s.set(ModSource::Velocity, f32::from(self.vel) / 127.0);
        s.set(ModSource::Key, (f32::from(self.key) - 60.0) / 60.0);
        s.set(ModSource::ModWheel, ctx.mod_wheel);
        s.set(ModSource::PitchBend, ctx.bend);
        s.set(ModSource::Random, self.random);
        s
    }

    /// Updates the modulation, the pitch, the gains and the filter for the next block.
    fn control(&mut self, zone: &Zone, ctx: &Context<'_>) {
        let set = ctx.settings;
        let dt = CONTROL as f32 / ctx.sr;
        let first = self.age == 0;
        let age = self.age as f32 / ctx.sr;
        let mut src = self.start_sources(ctx);
        for (i, lfo) in set.lfos.iter().enumerate() {
            if !first {
                let rate = lfo.rate_hz * self.lfo_rate_oct[i].exp2();
                self.lfo_phase[i] += (rate * dt).clamp(0.0, 0.5);
                if self.lfo_phase[i] >= 1.0 {
                    self.lfo_phase[i] -= 1.0;
                    self.lfo_held[i] = modulation::random(&mut self.rng);
                }
            }
            let wave = modulation::lfo_wave(lfo.shape, self.lfo_phase[i], self.lfo_held[i]);
            let value = wave * modulation::lfo_fade(age, lfo.delay, lfo.fade);
            src.set(
                [ModSource::Lfo1, ModSource::Lfo2, ModSource::Lfo3][i],
                value,
            );
        }
        let released = self.stage == Phase::Release;
        if !first {
            self.env2.step(&set.env2, released, dt);
            self.env3.step(&set.env3, released, dt);
        }
        src.set(ModSource::Env2, self.env2.level);
        src.set(ModSource::Env3, self.env3.level);
        src.set(ModSource::AmpEnv, self.env);
        let m = modulation::mix(set, &src);
        self.lfo_rate_oct = [
            modulation::dest(&m, ModDest::Lfo1Rate),
            modulation::dest(&m, ModDest::Lfo2Rate),
            modulation::dest(&m, ModDest::Lfo3Rate),
        ];
        let semitones = modulation::dest(&m, ModDest::Pitch)
            + ctx.bend * f32::from(set.bend_range)
            + self.expr.bend;
        self.step = (self.step_base * f64::from(semitones / 12.0).exp2()).clamp(1e-4, 64.0);
        let volume = modulation::dest(&m, ModDest::Volume);
        let level = self.gain * 10f32.powf(volume.clamp(-96.0, 24.0) / 20.0) * self.expr.gain();
        let pan = if zone.pan.is_finite() { zone.pan } else { 0.0 };
        let pan = (pan + modulation::dest(&m, ModDest::Pan)).clamp(-1.0, 1.0);
        let angle = (pan + 1.0) * FRAC_PI_4;
        let (l, r) = (level * angle.cos(), level * angle.sin());
        if first {
            (self.gain_l, self.gain_r, self.ramp_l, self.ramp_r) = (l, r, 0.0, 0.0);
        } else {
            self.ramp_l = (l - self.gain_l) / CONTROL as f32;
            self.ramp_r = (r - self.gain_r) / CONTROL as f32;
        }
        let f = &set.filter;
        if f.on {
            let offset = if zone.cutoff_oct.is_finite() {
                zone.cutoff_oct.clamp(-10.0, 10.0)
            } else {
                0.0
            };
            let oct = f.key_track * (f32::from(self.key) - 60.0) / 12.0
                + offset
                + modulation::dest(&m, ModDest::Cutoff);
            let hz = f.cutoff_hz * oct.clamp(-12.0, 12.0).exp2() * self.expr.cutoff();
            let res = f.resonance + modulation::dest(&m, ModDest::Resonance);
            self.coeffs = Coeffs::new(hz, res, ctx.sr);
            self.second = Coeffs::new(hz, 0.3, ctx.sr);
        }
    }

    /// Moves the amplitude envelope one frame; false when the note has faded out.
    fn envelope(&mut self) -> bool {
        match self.stage {
            Phase::Attack => {
                self.env += self.attack_step;
                if self.env >= 1.0 {
                    self.env = 1.0;
                    self.stage = Phase::Hold;
                }
            }
            Phase::Hold => {
                if self.hold_left > 0 {
                    self.hold_left -= 1;
                } else {
                    self.stage = if self.decay_mul > 0.0 && self.sustain < 1.0 {
                        Phase::Decay
                    } else {
                        Phase::Sustain
                    };
                }
            }
            Phase::Decay => {
                self.env = self.sustain + (self.env - self.sustain) * self.decay_mul;
                if self.env - self.sustain < 1e-4 {
                    self.env = self.sustain;
                    self.stage = Phase::Sustain;
                }
            }
            Phase::Sustain => self.env = self.sustain,
            Phase::Release => {
                self.env *= self.release_mul;
                if self.env < 1e-4 {
                    return false;
                }
            }
        }
        true
    }

    /// One frame of the note, added to `out`. Sets `active` false when it is over.
    pub(crate) fn render(&mut self, zone: &Zone, ctx: &Context<'_>, out: &mut (f32, f32)) {
        if !self.envelope() {
            self.active = false;
            return;
        }
        if self.countdown == 0 {
            self.control(zone, ctx);
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        let frames = &zone.sample.frames;
        // The sample, with a 4-point cubic between its frames.
        let i = self.pos.floor() as i64;
        let f = (self.pos - i as f64) as f32;
        let mut p = [[0.0f32; 2]; 4];
        for (k, slot) in p.iter_mut().enumerate() {
            let mut j = i + k as i64 - 1;
            if self.looping && j >= zone.loop_end as i64 {
                let len = (zone.loop_end - zone.loop_start) as i64;
                j = zone.loop_start as i64 + (j - zone.loop_end as i64) % len;
            }
            if j >= zone.start as i64 && (j as usize) < zone.end.min(frames.len()) {
                *slot = frames[j as usize];
            }
        }
        let cubic = |a: f32, b: f32, c: f32, d: f32| {
            b + 0.5
                * f
                * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)))
        };
        let mut s = [
            cubic(p[0][0], p[1][0], p[2][0], p[3][0]),
            cubic(p[0][1], p[1][1], p[2][1], p[3][1]),
        ];
        let flt = &ctx.settings.filter;
        if flt.on {
            for (x, stages) in s.iter_mut().zip(self.filter.iter_mut()) {
                *x = stages[0].process(*x, &self.coeffs, flt.mode);
                if flt.four_pole {
                    *x = stages[1].process(*x, &self.second, flt.mode);
                }
            }
        }
        self.gain_l += self.ramp_l;
        self.gain_r += self.ramp_r;
        out.0 += s[0] * self.gain_l * self.env;
        out.1 += s[1] * self.gain_r * self.env;
        // On to the next frame; the loop, or the end.
        self.pos += self.step;
        if self.looping && self.pos >= zone.loop_end as f64 {
            let len = (zone.loop_end - zone.loop_start) as f64;
            self.pos = zone.loop_start as f64 + (self.pos - zone.loop_end as f64) % len;
        } else if self.pos >= zone.end.min(frames.len()) as f64 {
            self.active = false;
        }
        self.age = self.age.saturating_add(1);
    }

    /// The key came up (the pedal is up too): fade out, unless the zone plays to its end.
    pub(crate) fn release(&mut self, loop_mode: LoopMode) {
        self.held_by_pedal = false;
        match loop_mode {
            LoopMode::OneShot => {}
            LoopMode::Sustain => {
                self.looping = false;
                self.stage = Phase::Release;
            }
            _ => self.stage = Phase::Release,
        }
    }
}
