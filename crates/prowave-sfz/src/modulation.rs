//! The pitch and filter envelope and LFO opcodes (`pitcheg_*`, `fileg_*`, `pitchlfo_*`,
//! `amplfo_*`, `fillfo_*`). The delay stage of the envelopes, their `start` level and the
//! velocity (`_vel2*`) and controller variants are not read.

use crate::values::{parse_number, parse_seconds};

/// An envelope that moves the pitch or the cutoff: times in seconds, a sustain level 0..=1
/// and how far it moves at the top, in cents (-12000 to 12000).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModEnvelope {
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub depth_cents: f32,
}

impl Default for ModEnvelope {
    fn default() -> Self {
        Self {
            attack: 0.0,
            hold: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
            depth_cents: 0.0,
        }
    }
}

impl ModEnvelope {
    fn apply(&mut self, key: &str, value: &str) {
        let seconds = || parse_seconds(value);
        match key {
            "attack" => self.attack = seconds().unwrap_or(self.attack),
            "hold" => self.hold = seconds().unwrap_or(self.hold),
            "decay" => self.decay = seconds().unwrap_or(self.decay),
            "release" => self.release = seconds().unwrap_or(self.release),
            "sustain" => {
                if let Some(v) = parse_number(value) {
                    self.sustain = (v / 100.0).clamp(0.0, 1.0);
                }
            }
            "depth" => {
                if let Some(v) = parse_number(value) {
                    self.depth_cents = v.clamp(-12_000.0, 12_000.0);
                }
            }
            _ => {}
        }
    }
}

/// An LFO: its frequency, the seconds before it starts and over which it fades in, and its
/// depth (cents for pitch and cutoff, dB for level).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lfo {
    pub freq_hz: f32,
    pub delay: f32,
    pub fade: f32,
    pub depth: f32,
}

impl Lfo {
    fn apply(&mut self, key: &str, value: &str, depth_limit: f32) {
        match key {
            "freq" => {
                if let Some(v) = parse_number(value) {
                    self.freq_hz = v.clamp(0.0, 20.0);
                }
            }
            "delay" => self.delay = parse_seconds(value).unwrap_or(self.delay),
            "fade" => self.fade = parse_seconds(value).unwrap_or(self.fade),
            "depth" => {
                if let Some(v) = parse_number(value) {
                    self.depth = v.clamp(-depth_limit, depth_limit);
                }
            }
            _ => {}
        }
    }
}

/// What the current section says about modulation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Modulation {
    pitch_eg: ModEnvelope,
    filter_eg: ModEnvelope,
    pitch_lfo: Lfo,
    amp_lfo: Lfo,
    filter_lfo: Lfo,
}

impl Modulation {
    pub(crate) fn apply(&mut self, key: &str, value: &str) {
        let Some((head, rest)) = key.split_once('_') else {
            return;
        };
        match head {
            "pitcheg" => self.pitch_eg.apply(rest, value),
            "fileg" => self.filter_eg.apply(rest, value),
            "pitchlfo" => self.pitch_lfo.apply(rest, value, 1200.0),
            "amplfo" => self.amp_lfo.apply(rest, value, 10.0),
            "fillfo" => self.filter_lfo.apply(rest, value, 1200.0),
            _ => {}
        }
    }

    pub(crate) fn pitch_eg(&self) -> Option<ModEnvelope> {
        (self.pitch_eg.depth_cents != 0.0).then_some(self.pitch_eg)
    }

    pub(crate) fn filter_eg(&self) -> Option<ModEnvelope> {
        (self.filter_eg.depth_cents != 0.0).then_some(self.filter_eg)
    }

    pub(crate) fn pitch_lfo(&self) -> Option<Lfo> {
        heard(self.pitch_lfo)
    }

    pub(crate) fn amp_lfo(&self) -> Option<Lfo> {
        heard(self.amp_lfo)
    }

    pub(crate) fn filter_lfo(&self) -> Option<Lfo> {
        heard(self.filter_lfo)
    }
}

fn heard(lfo: Lfo) -> Option<Lfo> {
    (lfo.depth != 0.0 && lfo.freq_hz > 0.0).then_some(lfo)
}

#[cfg(test)]
mod tests {
    use crate::parse;

    #[test]
    fn envelope_and_lfo_opcodes_are_read_inherited_and_clamped() {
        let text = "<group> pitcheg_depth=1200 pitcheg_attack=0.1 pitcheg_sustain=50 \
                    fillfo_freq=4 fillfo_depth=600\n\
                    <region> sample=a.wav pitcheg_decay=0.2 fileg_depth=99999 fileg_release=2\n\
                    <region> sample=b.wav pitcheg_depth=0 fillfo_freq=0 amplfo_freq=99 \
                    amplfo_depth=-40 amplfo_fade=1.5 pitchlfo_depth=100\n";
        let Ok(i) = parse(text) else {
            panic!("parses");
        };
        let [a, b] = &i.regions[..] else {
            panic!("two regions");
        };
        let Some(p) = a.pitch_eg else {
            panic!("a pitch envelope");
        };
        assert_eq!(
            (p.attack, p.decay, p.sustain, p.depth_cents),
            (0.1, 0.2, 0.5, 1200.0)
        );
        assert_eq!(
            a.filter_eg.map(|e| (e.release, e.depth_cents)),
            Some((2.0, 12_000.0))
        );
        assert_eq!(
            a.filter_lfo.map(|l| (l.freq_hz, l.depth)),
            Some((4.0, 600.0))
        );
        assert_eq!((a.pitch_lfo, a.amp_lfo), (None, None));
        assert_eq!((b.pitch_eg, b.filter_lfo), (None, None));
        assert_eq!(
            b.amp_lfo.map(|l| (l.freq_hz, l.depth, l.fade)),
            Some((20.0, -10.0, 1.5))
        );
        // A depth with no frequency moves nothing.
        assert_eq!(b.pitch_lfo, None);
        // The group's settings stay with its regions only.
        let Ok(j) = parse("<group> pitcheg_depth=100\n<group>\n<region> sample=c.wav") else {
            panic!("parses");
        };
        assert_eq!(j.regions[0].pitch_eg, None);
    }
}
