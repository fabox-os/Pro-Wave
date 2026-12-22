//! Voice Transformer: pitch and formants moved separately, and a robot voice (Logic: Voice
//! Transformer). A short-time Fourier transform splits the sound into a spectral envelope (the
//! formants) and the rest (the pitch), which are moved apart and put together again. It delays
//! the sound by one frame.
use crate::dsp::{db_to_gain, Fft, Smooth};
use crate::{p, pl, ParamInfo, Processor};
use std::f32::consts::TAU;

pub mod idx {
    pub const PITCH: usize = 0;
    pub const FORMANT: usize = 1;
    pub const ROBOT: usize = 2;
    pub const ROBOT_PITCH: usize = 3;
    pub const MIX: usize = 4;
    pub const OUTPUT: usize = 5;
}

pub const PARAMS: [ParamInfo; 6] = [
    p("Pitch", -24.0, 24.0, 0.0, "st"),
    p("Formant", -24.0, 24.0, 0.0, "st"),
    p("Robotize", 0.0, 1.0, 0.0, ""),
    pl("Robot Pitch", 50.0, 500.0, 120.0, "Hz"),
    p("Mix", 0.0, 100.0, 100.0, "%"),
    p("Output", -24.0, 12.0, 0.0, "dB"),
];

/// Frame length; also the latency.
pub const FRAME: usize = 1_024;
const HOP: usize = FRAME / 4;
const BINS: usize = FRAME / 2 + 1;
/// Quefrencies kept by the envelope (about a millisecond at 48 kHz).
const LIFTER: usize = 48;

#[derive(Debug, Clone)]
struct Channel {
    input: Vec<f32>,
    out: Vec<f32>,
    write: usize,
    since: usize,
    last_phase: Vec<f32>,
    sum_phase: Vec<f32>,
    /// Samples until the next robot pulse.
    next_pulse: f32,
}

impl Channel {
    fn new() -> Self {
        Self {
            input: vec![0.0; FRAME],
            out: vec![0.0; 2 * FRAME],
            write: 0,
            since: 0,
            last_phase: vec![0.0; BINS],
            sum_phase: vec![0.0; BINS],
            next_pulse: 0.0,
        }
    }

    fn clear(&mut self) {
        self.input.fill(0.0);
        self.out.fill(0.0);
        self.last_phase.fill(0.0);
        self.sum_phase.fill(0.0);
        self.write = 0;
        self.since = 0;
        self.next_pulse = 0.0;
    }
}

/// The scratch buffers of one analysis.
#[derive(Debug, Clone)]
struct Work {
    re: Vec<f32>,
    im: Vec<f32>,
    mag: Vec<f32>,
    env: Vec<f32>,
    freq: Vec<f32>,
    new_mag: Vec<f32>,
    new_freq: Vec<f32>,
    window: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct VoiceTransformer {
    sr: f32,
    v: [f32; 6],
    fft: Fft,
    channels: [Channel; 2],
    work: Work,
    dry: [crate::dsp::Line; 2],
    output: Smooth,
}

impl VoiceTransformer {
    pub fn new(sr: f32) -> Self {
        let zeros = || vec![0.0; FRAME];
        let mut s = Self {
            sr,
            v: std::array::from_fn(|i| PARAMS[i].default),
            fft: Fft::new(FRAME),
            channels: [Channel::new(), Channel::new()],
            work: Work {
                re: zeros(),
                im: zeros(),
                mag: vec![0.0; BINS],
                env: vec![0.0; BINS],
                freq: vec![0.0; BINS],
                new_mag: vec![0.0; BINS],
                new_freq: vec![0.0; BINS],
                window: (0..FRAME)
                    .map(|i| 0.5 - 0.5 * (TAU * i as f32 / FRAME as f32).cos())
                    .collect(),
            },
            dry: [crate::dsp::Line::new(FRAME), crate::dsp::Line::new(FRAME)],
            output: Smooth::default(),
        };
        s.output.time(10.0, sr);
        s.output.aim(1.0);
        s
    }
}

/// The smooth spectral envelope of `w.mag`, by keeping the low part of its cepstrum.
fn envelope(fft: &Fft, w: &mut Work) {
    for k in 0..BINS {
        w.re[k] = (w.mag[k] + 1e-6).ln();
        w.im[k] = 0.0;
    }
    for k in BINS..FRAME {
        w.re[k] = w.re[FRAME - k];
        w.im[k] = 0.0;
    }
    fft.process(&mut w.re, &mut w.im, true);
    for q in 0..FRAME {
        let keep = !(LIFTER..=FRAME - LIFTER).contains(&q);
        w.re[q] = if keep { w.re[q] / FRAME as f32 } else { 0.0 };
        w.im[q] = 0.0;
    }
    fft.process(&mut w.re, &mut w.im, false);
    for k in 0..BINS {
        w.env[k] = w.re[k].clamp(-30.0, 30.0).exp();
    }
}

/// One frame of channel `c`: analyse the last [`FRAME`] samples and add the result to its
/// output.
fn frame(fft: &Fft, w: &mut Work, c: &mut Channel, v: &[f32; 6], sr: f32) {
    let start = c.write % FRAME;
    let mut energy = 0.0;
    for i in 0..FRAME {
        let x = c.input[(start + i) % FRAME] * w.window[i];
        energy += x * x;
        w.re[i] = x;
        w.im[i] = 0.0;
    }
    fft.process(&mut w.re, &mut w.im, false);
    let expected = TAU * HOP as f32 / FRAME as f32;
    for k in 0..BINS {
        let (re, im) = (w.re[k], w.im[k]);
        w.mag[k] = (re * re + im * im).sqrt();
        let phase = im.atan2(re);
        let mut d = phase - c.last_phase[k] - k as f32 * expected;
        c.last_phase[k] = phase;
        d -= TAU * (d / TAU).round();
        w.freq[k] = k as f32 + d / expected;
    }
    envelope(fft, w);
    let formant = 2f32.powf(v[idx::FORMANT] / 12.0);
    let env_at = |env: &[f32], x: f32| -> f32 {
        let x = x.clamp(0.0, (BINS - 1) as f32);
        let i = x as usize;
        let next = (i + 1).min(BINS - 1);
        env[i] + (env[next] - env[i]) * (x - i as f32)
    };
    if v[idx::ROBOT] >= 0.5 {
        robot(fft, w, c, v, sr, energy, formant, env_at);
        return;
    }
    let ratio = 2f32.powf(v[idx::PITCH] / 12.0);
    w.new_mag.fill(0.0);
    for k in 0..BINS {
        let j = (k as f32 * ratio).round() as usize;
        if j < BINS {
            let residual = w.mag[k] / w.env[k].max(1e-6);
            // Keep the loudest partial that lands in a bin.
            if residual >= w.new_mag[j] {
                w.new_freq[j] = w.freq[k] * ratio;
            }
            w.new_mag[j] += residual;
        }
    }
    for k in 0..BINS {
        let mag = w.new_mag[k] * env_at(&w.env, k as f32 / formant);
        c.sum_phase[k] += expected * w.new_freq[k];
        c.sum_phase[k] -= TAU * (c.sum_phase[k] / TAU).round();
        let (sin, cos) = c.sum_phase[k].sin_cos();
        w.re[k] = mag * cos;
        w.im[k] = mag * sin;
    }
    for k in BINS..FRAME {
        w.re[k] = w.re[FRAME - k];
        w.im[k] = -w.im[FRAME - k];
    }
    fft.process(&mut w.re, &mut w.im, true);
    // Hann in and out at 75 % overlap adds up to 1.5.
    let scale = 1.0 / (FRAME as f32 * 1.5);
    for i in 0..FRAME {
        // `write` is the next sample to be heard.
        let at = (c.write + i) % (2 * FRAME);
        c.out[at] += w.re[i] * w.window[i] * scale;
    }
}

/// Robot voice: the envelope played as pulses at a fixed pitch, at the frame's own level.
#[allow(clippy::too_many_arguments)]
fn robot(
    fft: &Fft,
    w: &mut Work,
    c: &mut Channel,
    v: &[f32; 6],
    sr: f32,
    energy: f32,
    formant: f32,
    env_at: impl Fn(&[f32], f32) -> f32,
) {
    let period = sr / v[idx::ROBOT_PITCH];
    for k in 0..BINS {
        w.re[k] = env_at(&w.env, k as f32 / formant);
        w.im[k] = 0.0;
    }
    for k in BINS..FRAME {
        w.re[k] = w.re[FRAME - k];
        w.im[k] = 0.0;
    }
    fft.process(&mut w.re, &mut w.im, true);
    // Centre the zero-phase pulse and fade its ends.
    let mut pulse_energy = 0.0;
    for i in 0..FRAME / 2 {
        w.re.swap(i, i + FRAME / 2);
    }
    for (i, x) in w.re.iter_mut().enumerate().take(FRAME) {
        *x *= 0.5 - 0.5 * (TAU * i as f32 / FRAME as f32).cos();
        pulse_energy += *x * *x;
    }
    // The frame's mean square (the Hann window passes 3/8 of it), per period.
    let want = energy / (FRAME as f32 * 0.375) * period;
    let gain = if pulse_energy > 1e-20 {
        (want / pulse_energy).sqrt()
    } else {
        0.0
    };
    // Pulses that start inside this hop.
    while c.next_pulse < HOP as f32 {
        let begin = c.write + c.next_pulse as usize;
        for (i, x) in w.re.iter().enumerate().take(FRAME) {
            let at = (begin + i) % (2 * FRAME);
            c.out[at] += *x * gain;
        }
        c.next_pulse += period;
    }
    c.next_pulse -= HOP as f32;
}

impl Processor for VoiceTransformer {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.output.aim(db_to_gain(self.v[idx::OUTPUT]));
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let gain = self.output.next();
        let mix = self.v[idx::MIX] / 100.0;
        let input = [l, r];
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let c = &mut self.channels[ch];
            c.input[c.write % FRAME] = input[ch];
            // The output ring is twice the frame, so `write` walks it too.
            let at = c.write % (2 * FRAME);
            let wet = c.out[at];
            c.out[at] = 0.0;
            c.write = (c.write + 1) % (2 * FRAME);
            c.since += 1;
            if c.since >= HOP {
                c.since = 0;
                frame(&self.fft, &mut self.work, c, &self.v, self.sr);
            }
            self.dry[ch].push(input[ch]);
            let dry = self.dry[ch].read(FRAME as f32);
            out[ch] = (dry * (1.0 - mix) + wet * mix) * gain;
        }
        (out[0], out[1])
    }

    fn reset(&mut self) {
        self.channels.iter_mut().for_each(Channel::clear);
        self.dry.iter_mut().for_each(crate::dsp::Line::clear);
        self.output.reset();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{rms, sine, tone, with};

    fn run(set: &[(usize, f32)], input: &[f32]) -> Vec<f32> {
        let mut fx = with(VoiceTransformer::new(48_000.0), &PARAMS, set);
        input.iter().map(|&x| fx.process(x, x, None).0).collect()
    }

    #[test]
    fn unchanged_settings_give_the_sound_back_delayed() {
        let input = sine(400.0, 1.0, 0.5, 48_000.0);
        let out = run(&[], &input);
        let tail = &out[24_000..];
        assert!(
            (tone(tail, 400.0, 48_000.0) - 0.5).abs() < 0.06,
            "{}",
            tone(tail, 400.0, 48_000.0)
        );
    }

    #[test]
    fn pitch_and_formant_together_move_a_tone_up_an_octave() {
        let input = sine(220.0, 1.0, 0.5, 48_000.0);
        let out = run(&[(idx::PITCH, 12.0), (idx::FORMANT, 12.0)], &input);
        let tail = &out[24_000..];
        let up = tone(tail, 440.0, 48_000.0);
        assert!(up > 0.25, "{up}");
        assert!(tone(tail, 220.0, 48_000.0) < up / 4.0);
    }

    /// Harmonics of 150 Hz under a resonance at 900 Hz, as a vowel is.
    fn vowel() -> Vec<f32> {
        let mut out = vec![0.0f32; 48_000];
        for h in 1..40 {
            let hz = 150.0 * h as f32;
            let amp = 0.2 / (1.0 + ((hz - 900.0) / 200.0).powi(2));
            for (o, x) in out.iter_mut().zip(sine(hz, 1.0, amp, 48_000.0)) {
                *o += x;
            }
        }
        out
    }

    /// Where the spectrum's weight sits.
    fn centroid(x: &[f32]) -> f32 {
        let (mut sum, mut weight) = (0.0, 0.0);
        let mut hz = 75.0;
        while hz < 4_000.0 {
            let a = tone(x, hz, 48_000.0).powi(2);
            sum += a * hz;
            weight += a;
            hz += 25.0;
        }
        sum / weight
    }

    #[test]
    fn formants_stay_when_only_the_pitch_moves_and_move_on_their_own() {
        let input = vowel();
        let base = centroid(&input[24_000..]);
        let pitched = run(&[(idx::PITCH, 7.0)], &input);
        let formed = run(&[(idx::FORMANT, 7.0)], &input);
        let a = centroid(&pitched[24_000..]);
        let b = centroid(&formed[24_000..]);
        assert!(
            (a / base - 1.0).abs() < 0.15,
            "pitch moved the formants: {base} {a}"
        );
        assert!(b / base > 1.25, "the formants did not move: {base} {b}");
        // The harmonics did move: a fifth up puts one at 225 Hz.
        let up = &pitched[24_000..];
        assert!(tone(up, 150.0 * 1.4983, 48_000.0) > 3.0 * tone(up, 150.0, 48_000.0));
    }

    #[test]
    fn robotize_fixes_the_pitch_and_keeps_a_level() {
        let input = sine(330.0, 1.0, 0.5, 48_000.0);
        let out = run(&[(idx::ROBOT, 1.0), (idx::ROBOT_PITCH, 100.0)], &input);
        let tail = &out[24_000..];
        // A 100 Hz pulse train has its harmonics every 100 Hz.
        assert!(tone(tail, 300.0, 48_000.0) > 5.0 * tone(tail, 350.0, 48_000.0));
        let level = rms(tail);
        assert!((0.05..1.0).contains(&level), "{level}");
    }
}
