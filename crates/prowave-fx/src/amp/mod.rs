//! Amp Designer: four valve stages that clip softly (with a little asymmetry for the even
//! harmonics), the model's tone stack, a speaker cabinet, and a microphone with a type, a
//! position and a distance (Logic: Amp Designer). The valves run at twice the sample rate,
//! through a half-band filter, so the harmonics they make do not fold back into the audible
//! range. Cabinets are synthesised from resonances and low-passes, not recordings.
mod voices;

use crate::dsp::{db_to_gain, Biquad, Halfband, Line, Shape, Smooth, HALFBAND_PAIR_LATENCY};
use crate::{p, ParamInfo, Processor};
use voices::{AMP_CAB_VOICES, AMP_VOICES};

pub mod idx {
    pub const AMP: usize = 0;
    pub const GAIN: usize = 1;
    pub const BASS: usize = 2;
    pub const MID: usize = 3;
    pub const TREBLE: usize = 4;
    pub const PRESENCE: usize = 5;
    pub const MASTER: usize = 6;
    pub const CABINET: usize = 7;
    pub const MIC: usize = 8;
    pub const MIC_TYPE: usize = 9;
    pub const MIC_DISTANCE: usize = 10;
}

/// The position of "Off" in [`AMP_CABS`].
pub const CAB_OFF: usize = 3;

pub const PARAMS: [ParamInfo; 11] = [
    p("Amp", 0.0, 12.0, 0.0, ""),
    p("Gain", 0.0, 40.0, 12.0, "dB"),
    p("Bass", -12.0, 12.0, 0.0, "dB"),
    p("Mid", -12.0, 12.0, 0.0, "dB"),
    p("Treble", -12.0, 12.0, 0.0, "dB"),
    p("Presence", 0.0, 10.0, 5.0, ""),
    p("Master", -24.0, 6.0, -6.0, "dB"),
    p("Cabinet", 0.0, 9.0, 0.0, ""),
    p("Mic", 0.0, 1.0, 0.5, ""),
    p("Mic Type", 0.0, 2.0, 0.0, ""),
    p("Mic Distance", 0.0, 1.0, 0.0, ""),
];

/// The amp models, in the order of the "Amp" parameter. Positions are saved in projects.
pub const AMP_MODELS: [&str; 13] = [
    "Clean Combo",
    "Tweed",
    "British Crunch",
    "Plexi Lead",
    "Bass Amp",
    "Small Valve",
    "Chime Top",
    "Boutique Drive",
    "Modern Metal",
    "Jazz Clean",
    "Vintage Bass",
    "Battery Mini",
    "Transistor",
];

/// The speaker cabinets, in the order of the "Cabinet" parameter ("Off" is a direct signal).
pub const AMP_CABS: [&str; 10] = [
    "1x12 Combo",
    "4x12 British",
    "4x10 Bass",
    "Off",
    "1x8 Mini",
    "1x10 Combo",
    "2x12 Open Back",
    "4x12 Closed",
    "1x15 Bass",
    "8x10 Bass",
];

pub const MIC_TYPES: [&str; 3] = ["Dynamic", "Condenser", "Ribbon"];

/// Room reflections a distant microphone hears, in ms.
const REFLECTIONS: [f32; 4] = [1.3, 2.9, 4.7, 7.1];

#[derive(Clone, Debug)]
pub struct AmpDesigner {
    sr: f32,
    v: [f32; 11],
    input_hp: [Biquad; 2],
    pre_lp: [Biquad; 2],
    coupling: [[Biquad; 3]; 2],
    tone: [[Biquad; 4]; 2],
    cab: [[Biquad; 5]; 2],
    mic: [[Biquad; 3]; 2],
    room: [Line; 2],
    up: [Halfband; 2],
    down: [Halfband; 2],
    dc_in: [f32; 2],
    dc_out: [f32; 2],
    /// Gain of each valve stage, from the Gain knob and the model.
    stage_gain: [f32; 4],
    bias: f32,
    bias_dc: f32,
    master: Smooth,
}

impl AmpDesigner {
    pub fn new(sr: f32) -> Self {
        let room = || Line::new((0.01 * sr) as usize + 4);
        let mut amp = Self {
            sr,
            v: std::array::from_fn(|i| PARAMS[i].default),
            input_hp: [Biquad::unity(); 2],
            pre_lp: [Biquad::unity(); 2],
            coupling: [[Biquad::unity(); 3]; 2],
            tone: [[Biquad::unity(); 4]; 2],
            cab: [[Biquad::unity(); 5]; 2],
            mic: [[Biquad::unity(); 3]; 2],
            room: [room(), room()],
            up: [Halfband::default(); 2],
            down: [Halfband::default(); 2],
            dc_in: [0.0; 2],
            dc_out: [0.0; 2],
            stage_gain: [1.0; 4],
            bias: 0.0,
            bias_dc: 0.0,
            master: Smooth::default(),
        };
        amp.master.time(10.0, sr);
        let v = amp.v;
        amp.set(&v);
        amp
    }

    /// One sample through the four valve stages, at twice the sample rate.
    #[inline]
    fn distort(&mut self, ch: usize, mut x: f32) -> f32 {
        for stage in 0..4 {
            // The coupling capacitor between the valves takes out the DC the bias adds.
            if stage > 0 {
                x = self.coupling[ch][stage - 1].tick(x);
            }
            x = (x * self.stage_gain[stage] + self.bias).tanh() - self.bias_dc;
        }
        x
    }

    fn retune(&mut self) {
        let pr = self.v;
        let sr = self.sr;
        let model = &AMP_VOICES[(pr[idx::AMP].round().max(0.0) as usize).min(AMP_VOICES.len() - 1)];
        // The Gain knob is spread over the four valves, so each one clips in turn.
        let drive = (db_to_gain(pr[idx::GAIN]) * model.input).max(1e-6);
        for (stage, trim) in self.stage_gain.iter_mut().zip(model.stages) {
            *stage = (drive.powf(0.25) * trim).max(1e-3);
        }
        self.bias = model.bias;
        self.bias_dc = model.bias.tanh();
        self.master
            .aim(db_to_gain(pr[idx::MASTER] + model.level_db));
        let mic = pr[idx::MIC];
        // The coupling capacitors sit between valves, so they run at the doubled rate.
        let sr2 = sr * 2.0;
        let input_hp = Biquad::make(Shape::High, model.input_hp, 0.7, 0.0, sr);
        let pre_lp = Biquad::make(Shape::Low, model.pre_lp, 0.7, 0.0, sr);
        let coupling = Biquad::make(Shape::High, model.coupling_hz, 0.7, 0.0, sr2);
        let presence =
            ((pr[idx::PRESENCE] - 5.0) / 5.0 * 6.0 * model.presence_amt).clamp(-12.0, 12.0);
        let tone = [
            Biquad::make(Shape::LowShelf, model.bass_hz, 0.7, pr[idx::BASS], sr),
            Biquad::make(Shape::Peak, model.mid_hz, model.mid_q, pr[idx::MID], sr),
            Biquad::make(Shape::HighShelf, model.treble_hz, 0.7, pr[idx::TREBLE], sr),
            Biquad::make(Shape::HighShelf, model.presence_hz, 0.7, presence, sr),
        ];
        let cab_index = (pr[idx::CABINET].round().max(0.0) as usize).min(AMP_CABS.len() - 1);
        let cab = if cab_index == CAB_OFF {
            [Biquad::unity(); 5]
        } else {
            // "Off" sits in the middle of the list: the voices skip it.
            let c = &AMP_CAB_VOICES[cab_index - usize::from(cab_index > CAB_OFF)];
            // Towards the edge of the cone the microphone hears less of the top.
            let edge = 0.6 + 0.4 * mic;
            let off_axis = (mic - 0.5) * 2.0;
            [
                Biquad::make(Shape::High, c.hp, 0.7, 0.0, sr),
                Biquad::make(Shape::Peak, c.peak1[0], c.peak1[2], c.peak1[1], sr),
                Biquad::make(
                    Shape::Peak,
                    c.peak2[0],
                    c.peak2[2],
                    c.peak2[1] + off_axis,
                    sr,
                ),
                Biquad::make(Shape::Low, c.lp1 * edge, 0.75, 0.0, sr),
                Biquad::make(Shape::Low, c.lp2 * edge, 0.6, 0.0, sr),
            ]
        };
        // (low shelf Hz and dB, high shelf) of the microphone; the dynamic is the reference.
        let mic_type = (pr[idx::MIC_TYPE].round().max(0.0) as usize).min(MIC_TYPES.len() - 1);
        let (body_hz, body_db, air) = match mic_type {
            // A condenser hears further down and up.
            1 => (
                120.0,
                2.0,
                Biquad::make(Shape::HighShelf, 7_000.0, 0.7, 4.0, sr),
            ),
            // A ribbon is warm and soft on top.
            2 => (
                220.0,
                3.0,
                Biquad::make(Shape::HighShelf, 4_500.0, 0.7, -6.0, sr),
            ),
            _ => (180.0, 0.0, Biquad::unity()),
        };
        // Moving away loses the proximity bass.
        let body_db = body_db - 7.0 * pr[idx::MIC_DISTANCE];
        let body = if body_db == 0.0 {
            Biquad::unity()
        } else {
            Biquad::make(Shape::LowShelf, body_hz, 0.7, body_db, sr)
        };
        let shelf = Biquad::make(Shape::HighShelf, 3_500.0, 0.7, -4.0 + 6.0 * mic, sr);
        for ch in 0..2 {
            // Keep each filter's memory so a moving knob does not click.
            self.input_hp[ch] = self.input_hp[ch].retuned(input_hp);
            self.pre_lp[ch] = self.pre_lp[ch].retuned(pre_lp);
            for old in self.coupling[ch].iter_mut() {
                *old = old.retuned(coupling);
            }
            for (old, n) in self.tone[ch].iter_mut().zip(tone) {
                *old = old.retuned(n);
            }
            for (old, n) in self.cab[ch].iter_mut().zip(cab) {
                *old = old.retuned(n);
            }
            for (old, n) in self.mic[ch].iter_mut().zip([shelf, body, air]) {
                *old = old.retuned(n);
            }
        }
    }
}

impl Processor for AmpDesigner {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.retune();
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let master = self.master.next();
        let distance = self.v[idx::MIC_DISTANCE];
        let input = [l, r];
        let mut out = [0f32; 2];
        for ch in 0..2 {
            let filtered = self.input_hp[ch].tick(input[ch]);
            let x = self.pre_lp[ch].tick(filtered);
            // Twice the rate around the valves, so their harmonics fold back far above what
            // is heard. The half-band filter restores the level.
            let u0 = self.up[ch].tick(x) * 2.0;
            let u1 = self.up[ch].tick(0.0) * 2.0;
            let y0 = self.distort(ch, u0);
            let y1 = self.distort(ch, u1);
            let _ = self.down[ch].tick(y0);
            let mut y = self.down[ch].tick(y1);
            for f in self.tone[ch].iter_mut() {
                y = f.tick(y);
            }
            for f in self.cab[ch].iter_mut().chain(self.mic[ch].iter_mut()) {
                y = f.tick(y);
            }
            self.room[ch].push(y);
            if distance > 0.0 {
                let mut heard = 0.0;
                for (k, ms) in REFLECTIONS.iter().enumerate() {
                    let at = ms * (1.0 + 0.13 * ch as f32) * (0.4 + 0.6 * distance);
                    let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
                    heard += sign * self.room[ch].read(at * 0.001 * self.sr) / (k + 2) as f32;
                }
                y = y * (1.0 - 0.3 * distance) + heard * distance * 0.7;
            }
            // The output coupling capacitor: no DC leaves the amplifier.
            let dc = y - self.dc_in[ch] + 0.995 * self.dc_out[ch];
            self.dc_in[ch] = y;
            self.dc_out[ch] = dc;
            out[ch] = dc * master;
        }
        (out[0], out[1])
    }

    fn reset(&mut self) {
        self.input_hp
            .iter_mut()
            .chain(self.pre_lp.iter_mut())
            .chain(self.coupling.iter_mut().flatten())
            .chain(self.tone.iter_mut().flatten())
            .chain(self.cab.iter_mut().flatten())
            .chain(self.mic.iter_mut().flatten())
            .for_each(|b| *b = b.cleared());
        self.room.iter_mut().for_each(Line::clear);
        self.up.iter_mut().for_each(Halfband::clear);
        self.down.iter_mut().for_each(Halfband::clear);
        self.dc_in = [0.0; 2];
        self.dc_out = [0.0; 2];
        self.master.reset();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

/// The delay of the oversampling filters.
pub const LATENCY: usize = HALFBAND_PAIR_LATENCY;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{rms, run_mono, sine, with};

    fn sound(set: &[(usize, f32)], hz: f32) -> Vec<f32> {
        let mut amp = with(AmpDesigner::new(48_000.0), &PARAMS, set);
        run_mono(&mut amp, &sine(hz, 0.4, 0.2, 48_000.0))[9_600..].to_vec()
    }

    #[test]
    fn every_model_and_cabinet_sounds_different() {
        let models: Vec<Vec<f32>> = (0..AMP_MODELS.len())
            .map(|m| sound(&[(idx::AMP, m as f32), (idx::GAIN, 24.0)], 220.0))
            .collect();
        let cabs: Vec<Vec<f32>> = (0..AMP_CABS.len())
            .map(|c| sound(&[(idx::CABINET, c as f32), (idx::GAIN, 0.0)], 2_000.0))
            .collect();
        for set in [models, cabs] {
            for (a, x) in set.iter().enumerate() {
                for (b, y) in set.iter().enumerate().skip(a + 1) {
                    let different = x.iter().zip(y).any(|(p, q)| (p - q).abs() > 1e-3);
                    assert!(different, "{a} and {b} sound alike");
                }
            }
        }
    }

    #[test]
    fn the_microphones_and_the_distance_change_the_tone() {
        let level = |set: &[(usize, f32)], hz: f32| {
            let mut s = vec![(idx::GAIN, 0.0)];
            s.extend_from_slice(set);
            rms(&sound(&s, hz))
        };
        // Condenser brighter than dynamic, ribbon darker.
        let dynamic = level(&[], 7_000.0);
        assert!(level(&[(idx::MIC_TYPE, 1.0)], 7_000.0) > dynamic * 1.2);
        assert!(level(&[(idx::MIC_TYPE, 2.0)], 7_000.0) < dynamic * 0.7);
        // Further away: less low end.
        assert!(level(&[(idx::MIC_DISTANCE, 1.0)], 100.0) < level(&[], 100.0) * 0.8);
    }
}
