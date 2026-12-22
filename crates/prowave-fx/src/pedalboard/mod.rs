//! Pedalboard: a row of pedals, any of 38, with eight macro knobs (Logic: Pedalboard).
//!
//! The row is the effect's *bank*: [`SLOT_FIELDS`] numbers for each of [`MAX_SLOTS`] slots
//! (pedal number, on, four knobs, and the macro that drives each knob).
mod drive;
mod filter;
mod modulation;
mod pedals;
mod slot;
mod time;
mod tune;

pub use pedals::{PedalInfo, GROUPS, PEDALS};

use crate::dsp::{db_to_gain, Smooth};
use crate::{p, ParamInfo, Processor};
use slot::Slot;

pub mod idx {
    pub const INPUT: usize = 0;
    pub const OUTPUT: usize = 1;
    /// Macro A; B to H follow.
    pub const MACRO_A: usize = 2;
}

const fn macro_param(name: &'static str) -> ParamInfo {
    p(name, 0.0, 10.0, 5.0, "")
}

pub const PARAMS: [ParamInfo; 10] = [
    p("Input", -24.0, 24.0, 0.0, "dB"),
    p("Output", -24.0, 24.0, 0.0, "dB"),
    macro_param("Macro A"),
    macro_param("Macro B"),
    macro_param("Macro C"),
    macro_param("Macro D"),
    macro_param("Macro E"),
    macro_param("Macro F"),
    macro_param("Macro G"),
    macro_param("Macro H"),
];

pub const MAX_SLOTS: usize = 12;
pub const SLOT_FIELDS: usize = 10;
pub const MAX_BANK: usize = MAX_SLOTS * SLOT_FIELDS;

/// The settings of one slot as the bank keeps them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotSettings {
    /// 0 for an empty slot, else a position in [`PEDALS`] plus one.
    pub pedal: usize,
    pub on: bool,
    pub knobs: [f32; 4],
    /// The macro (1..=8) that drives each knob, 0 for none.
    pub macros: [usize; 4],
}

impl SlotSettings {
    pub const EMPTY: SlotSettings = SlotSettings {
        pedal: 0,
        on: true,
        knobs: [0.0; 4],
        macros: [0; 4],
    };

    /// `pedal` with its own default knobs.
    pub fn new(pedal: usize) -> SlotSettings {
        let pedal = if pedal > PEDALS.len() { 0 } else { pedal };
        SlotSettings {
            pedal,
            knobs: pedal
                .checked_sub(1)
                .map_or([0.0; 4], |i| PEDALS[i].defaults),
            ..Self::EMPTY
        }
    }

    pub fn read(fields: &[f32]) -> SlotSettings {
        let get = |i: usize| {
            fields
                .get(i)
                .copied()
                .filter(|x| x.is_finite())
                .unwrap_or(0.0)
        };
        let pedal = get(0).round().max(0.0) as usize;
        SlotSettings {
            pedal: if pedal > PEDALS.len() { 0 } else { pedal },
            on: get(1) >= 0.5,
            knobs: std::array::from_fn(|k| get(2 + k).clamp(0.0, 10.0)),
            macros: std::array::from_fn(|k| (get(6 + k).round().max(0.0) as usize).min(8)),
        }
    }

    pub fn fields(&self) -> [f32; SLOT_FIELDS] {
        let mut f = [0.0; SLOT_FIELDS];
        f[0] = self.pedal as f32;
        f[1] = f32::from(u8::from(self.on));
        f[2..6].copy_from_slice(&self.knobs);
        for (k, m) in self.macros.iter().enumerate() {
            f[6 + k] = *m as f32;
        }
        f
    }
}

/// The slots of a bank, in order.
pub fn slots(bank: &[f32]) -> impl Iterator<Item = SlotSettings> + '_ {
    bank.as_chunks::<SLOT_FIELDS>()
        .0
        .iter()
        .take(MAX_SLOTS)
        .map(|c| SlotSettings::read(c))
}

pub fn bank_of(slots: &[SlotSettings]) -> Vec<f32> {
    slots
        .iter()
        .take(MAX_SLOTS)
        .flat_map(|s| s.fields())
        .collect()
}

/// The row of a new Pedalboard: an overdrive and a delay.
pub fn default_bank() -> Vec<f32> {
    bank_of(&[SlotSettings::new(3), SlotSettings::new(33)])
}

#[derive(Debug, Clone)]
pub struct Pedalboard {
    sr: f32,
    v: [f32; 10],
    slots: Vec<Slot>,
    count: usize,
    input: Smooth,
    output: Smooth,
}

impl Pedalboard {
    pub fn new(sr: f32) -> Self {
        let mut board = Self {
            sr,
            v: std::array::from_fn(|i| PARAMS[i].default),
            slots: (0..MAX_SLOTS).map(|_| Slot::new(sr)).collect(),
            count: 0,
            input: Smooth::default(),
            output: Smooth::default(),
        };
        board.input.time(10.0, sr);
        board.output.time(10.0, sr);
        board.set_bank(&default_bank());
        let v = board.v;
        board.set(&v);
        board
    }

    /// Each slot's live knob values, and its filters for them.
    fn retune(&mut self) {
        let sr = self.sr;
        let v = self.v;
        for slot in self.slots.iter_mut().take(self.count) {
            for k in 0..4 {
                slot.live[k] = match slot.macros[k] {
                    0 => slot.knobs[k],
                    m => v[idx::MACRO_A + m - 1],
                };
            }
            tune::tune(slot, sr);
        }
    }
}

impl Processor for Pedalboard {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        self.input.aim(db_to_gain(self.v[idx::INPUT]));
        self.output.aim(db_to_gain(self.v[idx::OUTPUT]));
        self.retune();
    }

    fn set_bank(&mut self, bank: &[f32]) {
        let mut count = 0;
        for (slot, s) in self.slots.iter_mut().zip(slots(bank)) {
            if slot.id != s.pedal {
                // A new pedal starts silent.
                slot.clear();
                slot.id = s.pedal;
            }
            slot.on = s.on;
            slot.knobs = s.knobs;
            slot.macros = s.macros;
            count += 1;
        }
        self.count = count;
        self.retune();
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let gain = self.input.next();
        let mut x = [l * gain, r * gain];
        let sr = self.sr;
        for slot in self.slots.iter_mut().take(self.count) {
            if !slot.on || slot.id == 0 {
                continue;
            }
            x = match slot.info().map(|i| i.group) {
                Some("Drive") => drive::process(slot, x),
                Some("Modulation") => modulation::process(slot, x, sr),
                Some("Time") => time::process(slot, x, sr),
                Some(_) => drive::others(slot, x, sr),
                None => x,
            };
        }
        let out = self.output.next();
        (x[0] * out, x[1] * out)
    }

    fn reset(&mut self) {
        self.slots.iter_mut().for_each(Slot::clear);
        self.input.reset();
        self.output.reset();
        self.retune();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests;
