//! An attack-decay-sustain-release envelope: a straight attack, curved decay and release.

#[derive(Clone, Copy, Default)]
pub struct AdsrTimes {
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
}

impl AdsrTimes {
    /// Times in seconds, sustain 0..1.
    pub fn new(attack: f32, decay: f32, sustain: f32, release: f32, sr: f32) -> Self {
        // A curve reaches -60 dB in the given time.
        let curve = |t: f32| (-6.9 / (t.max(0.001) * sr)).exp();
        Self {
            attack: 1.0 / (attack.max(0.0005) * sr),
            decay: curve(decay),
            sustain: sustain.clamp(0.0, 1.0),
            release: curve(release),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Stage {
    #[default]
    Idle,
    Attack,
    Decay,
    Release,
}

#[derive(Clone, Copy, Default)]
pub struct Adsr {
    pub stage: Stage,
    pub level: f32,
}

impl Adsr {
    pub fn start(&mut self) {
        self.stage = Stage::Attack;
    }

    pub fn release(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }

    pub fn active(&self) -> bool {
        self.stage != Stage::Idle
    }

    pub fn next(&mut self, t: &AdsrTimes) -> f32 {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level += t.attack;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level = t.sustain + (self.level - t.sustain) * t.decay;
                if t.sustain <= 0.0 && self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
            Stage::Release => {
                self.level *= t.release;
                if self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}
