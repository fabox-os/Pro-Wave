//! The settings of each MIDI effect as data: its lists, its figures and their limits. Both
//! interfaces draw these in the MIDI FX window.
use crate::i18n::{tr, trf};
use crate::midi_fx::{
    ArpPattern, ChordKind, FxSlot, LfoShape, MidiFx, ModTarget, MAX_FX, MOD_PERIODS,
};
use crate::midi_fx_slot::SlotAction;
use crate::pattern::StepRate;
use crate::step_editor::NOTE_NAMES;

/// The controller a Modulator starts with when it is asked to move one.
const CONTROLLER: u8 = 74;

pub fn shape_name(s: LfoShape) -> &'static str {
    match s {
        LfoShape::Sine => tr("Sine"),
        LfoShape::Triangle => tr("Triangle"),
        LfoShape::Saw => tr("Saw"),
        LfoShape::Square => tr("Square"),
        LfoShape::Random => tr("Random"),
    }
}

/// A Modulator's cycle length as text: quarter notes, or bars of four when longer.
pub fn period_text(i: usize) -> String {
    let beats = MOD_PERIODS[i.min(MOD_PERIODS.len() - 1)];
    if beats >= 4.0 {
        trf("{} bars", &[&(beats / 4.0)])
    } else {
        trf("{} beats", &[&beats])
    }
}

pub fn chord_name(k: ChordKind) -> &'static str {
    match k {
        ChordKind::Major => tr("Major"),
        ChordKind::Minor => tr("Minor"),
        ChordKind::Seventh => tr("Dominant 7th"),
        ChordKind::MajorSeventh => tr("Major 7th"),
        ChordKind::MinorSeventh => tr("Minor 7th"),
        ChordKind::Sus4 => tr("Sus4"),
        ChordKind::Fifth => tr("Power Chord"),
        ChordKind::Octave => tr("Octave"),
    }
}

pub fn pattern_name(p: ArpPattern) -> &'static str {
    match p {
        ArpPattern::Up => tr("Up"),
        ArpPattern::Down => tr("Down"),
        ArpPattern::UpDown => tr("Up and Down"),
        ArpPattern::Random => tr("Random"),
        ArpPattern::AsPlayed => tr("As Played"),
    }
}

/// A list of an effect's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Shape,
    Cycle,
    /// What a Modulator moves.
    Target,
    Root,
    /// A Scale Quantizer's major or minor, two buttons.
    Mode,
    Chord,
    Rate,
    Pattern,
}

impl List {
    /// The words before it.
    pub fn label(self) -> &'static str {
        match self {
            List::Shape => tr("Shape:"),
            List::Cycle => tr("Cycle:"),
            List::Target => tr("Moves:"),
            List::Root => tr("Root:"),
            List::Mode => "",
            List::Chord => tr("Chord:"),
            List::Rate => tr("Rate:"),
            List::Pattern => tr("Pattern:"),
        }
    }

    /// What it offers and the place of the one chosen; `None` when the effect has no such list.
    pub fn choices(self, fx: &MidiFx) -> Option<(Vec<String>, usize)> {
        let names = |names: &[&str]| names.iter().map(|n| (*n).to_string()).collect::<Vec<_>>();
        Some(match (self, fx) {
            (List::Shape, &MidiFx::Modulator { shape, .. }) => (
                names(&LfoShape::ALL.map(shape_name)),
                usize::from(shape.index()),
            ),
            (List::Cycle, &MidiFx::Modulator { period, .. }) => (
                (0..MOD_PERIODS.len()).map(period_text).collect(),
                usize::from(period),
            ),
            (List::Target, &MidiFx::Modulator { target, .. }) => (
                names(&[tr("Velocity"), tr("Pitch"), tr("Controller")]),
                match target {
                    ModTarget::Velocity => 0,
                    ModTarget::Pitch => 1,
                    ModTarget::Controller { .. } => 2,
                },
            ),
            (List::Root, &MidiFx::Scale { root, .. }) => {
                (names(&NOTE_NAMES), usize::from(root % 12))
            }
            (List::Mode, &MidiFx::Scale { minor, .. }) => {
                (names(&[tr("Major"), tr("Minor")]), usize::from(minor))
            }
            (List::Chord, &MidiFx::Chord { kind }) => (
                names(&ChordKind::ALL.map(chord_name)),
                usize::from(kind.index()),
            ),
            (List::Rate, &(MidiFx::Repeater { rate } | MidiFx::Arpeggiator { rate, .. })) => (
                StepRate::ALL.iter().map(|r| r.name().to_string()).collect(),
                StepRate::ALL.iter().position(|r| *r == rate).unwrap_or(0),
            ),
            (List::Pattern, &MidiFx::Arpeggiator { pattern, .. }) => (
                names(&ArpPattern::ALL.map(pattern_name)),
                usize::from(pattern.index()),
            ),
            _ => return None,
        })
    }

    /// Takes the choice at `index`. Returns whether the effect changed.
    pub fn choose(self, fx: &mut MidiFx, index: usize) -> bool {
        let before = fx.clone();
        let byte = index.min(255) as u8;
        match (self, fx as &mut MidiFx) {
            (List::Shape, MidiFx::Modulator { shape, .. }) => *shape = LfoShape::from_index(byte),
            (List::Cycle, MidiFx::Modulator { period, .. }) => {
                *period = byte.min(MOD_PERIODS.len() as u8 - 1);
            }
            (List::Target, MidiFx::Modulator { target, .. }) => {
                let to = match index {
                    0 => ModTarget::Velocity,
                    1 => ModTarget::Pitch,
                    _ => ModTarget::Controller { number: CONTROLLER },
                };
                // The controller chosen stays when "Controller" is chosen again.
                if std::mem::discriminant(target) != std::mem::discriminant(&to) {
                    *target = to;
                }
            }
            (List::Root, MidiFx::Scale { root, .. }) => *root = byte.min(11),
            (List::Mode, MidiFx::Scale { minor, .. }) => *minor = index != 0,
            (List::Chord, MidiFx::Chord { kind }) => *kind = ChordKind::from_index(byte),
            (List::Rate, MidiFx::Repeater { rate } | MidiFx::Arpeggiator { rate, .. }) => {
                if let Some(&r) = StepRate::ALL.get(index) {
                    *rate = r;
                }
            }
            (List::Pattern, MidiFx::Arpeggiator { pattern, .. }) => {
                *pattern = ArpPattern::from_index(byte);
            }
            _ => {}
        }
        *fx != before
    }
}

/// A figure of an effect's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Figure {
    Depth,
    /// The controller a Modulator moves.
    Number,
    Semitones,
    Add,
    Scale,
    Octaves,
    Gate,
    PitchSpread,
    VelocitySpread,
    Timing,
}

impl Figure {
    pub fn label(self) -> &'static str {
        match self {
            Figure::Depth => tr("Depth:"),
            Figure::Number => tr("Number:"),
            Figure::Semitones => tr("Semitones:"),
            Figure::Add => tr("Add:"),
            Figure::Scale => tr("Scale:"),
            Figure::Octaves => tr("Octaves:"),
            Figure::Gate => tr("Gate:"),
            Figure::PitchSpread => tr("Pitch:"),
            Figure::VelocitySpread => tr("Velocity:"),
            Figure::Timing => tr("Timing:"),
        }
    }

    /// The least and greatest value, all of them whole.
    pub fn range(self) -> (f32, f32) {
        match self {
            Figure::Depth => (0.0, 100.0),
            Figure::Number => (0.0, 127.0),
            Figure::Semitones => (-48.0, 48.0),
            Figure::Add => (-127.0, 127.0),
            Figure::Scale => (10.0, 200.0),
            Figure::Octaves => (1.0, 4.0),
            Figure::Gate => (5.0, 100.0),
            Figure::PitchSpread => (0.0, 24.0),
            Figure::VelocitySpread => (0.0, 127.0),
            Figure::Timing => (0.0, 100.0),
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Figure::Depth | Figure::Scale | Figure::Gate | Figure::Timing => " %",
            _ => "",
        }
    }

    /// The value, when the effect has this figure.
    pub fn get(self, fx: &MidiFx) -> Option<f32> {
        Some(match (self, fx) {
            (Figure::Depth, &MidiFx::Modulator { depth, .. }) => f32::from(depth),
            (
                Figure::Number,
                &MidiFx::Modulator {
                    target: ModTarget::Controller { number },
                    ..
                },
            ) => f32::from(number),
            (Figure::Semitones, &MidiFx::Transposer { semitones }) => f32::from(semitones),
            (Figure::Add, &MidiFx::Velocity { add, .. }) => f32::from(add),
            (Figure::Scale, &MidiFx::Velocity { scale, .. }) => f32::from(scale),
            (Figure::Octaves, &MidiFx::Arpeggiator { octaves, .. }) => f32::from(octaves),
            (Figure::Gate, &MidiFx::Arpeggiator { gate, .. }) => f32::from(gate),
            (Figure::PitchSpread, &MidiFx::Randomizer { pitch, .. }) => f32::from(pitch),
            (Figure::VelocitySpread, &MidiFx::Randomizer { velocity, .. }) => f32::from(velocity),
            (Figure::Timing, &MidiFx::Randomizer { timing, .. }) => f32::from(timing),
            _ => return None,
        })
    }

    /// Sets the value. Returns whether the effect changed.
    pub fn set(self, fx: &mut MidiFx, value: f32) -> bool {
        if !value.is_finite() || self.get(fx).is_none() {
            return false;
        }
        let before = fx.clone();
        let (min, max) = self.range();
        let v = value.round().clamp(min, max);
        let (byte, signed) = (v as u8, v as i8);
        match (self, fx as &mut MidiFx) {
            (Figure::Depth, MidiFx::Modulator { depth, .. }) => *depth = byte,
            (Figure::Number, MidiFx::Modulator { target, .. }) => {
                *target = ModTarget::Controller { number: byte };
            }
            (Figure::Semitones, MidiFx::Transposer { semitones }) => *semitones = signed,
            (Figure::Add, MidiFx::Velocity { add, .. }) => *add = signed,
            (Figure::Scale, MidiFx::Velocity { scale, .. }) => *scale = byte,
            (Figure::Octaves, MidiFx::Arpeggiator { octaves, .. }) => *octaves = byte,
            (Figure::Gate, MidiFx::Arpeggiator { gate, .. }) => *gate = byte,
            (Figure::PitchSpread, MidiFx::Randomizer { pitch, .. }) => *pitch = byte,
            (Figure::VelocitySpread, MidiFx::Randomizer { velocity, .. }) => *velocity = byte,
            (Figure::Timing, MidiFx::Randomizer { timing, .. }) => *timing = byte,
            _ => {}
        }
        *fx != before
    }
}

/// One control of an effect's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    List(List),
    Figure(Figure),
}

/// The lines of the settings of `fx`, each a row of controls.
pub fn rows(fx: &MidiFx) -> Vec<Vec<Control>> {
    use Control::{Figure as N, List as L};
    match fx {
        MidiFx::Scripter { .. } => Vec::new(),
        MidiFx::Modulator { target, .. } => {
            let mut moves = vec![N(Figure::Depth), L(List::Target)];
            if matches!(target, ModTarget::Controller { .. }) {
                moves.push(N(Figure::Number));
            }
            vec![vec![L(List::Shape), L(List::Cycle)], moves]
        }
        MidiFx::Transposer { .. } => vec![vec![N(Figure::Semitones)]],
        MidiFx::Velocity { .. } => vec![vec![N(Figure::Add), N(Figure::Scale)]],
        MidiFx::Scale { .. } => vec![vec![L(List::Root), L(List::Mode)]],
        MidiFx::Chord { .. } => vec![vec![L(List::Chord)]],
        MidiFx::Repeater { .. } => vec![vec![L(List::Rate)]],
        MidiFx::Arpeggiator { .. } => vec![
            vec![L(List::Rate), L(List::Pattern)],
            vec![N(Figure::Octaves), N(Figure::Gate)],
        ],
        MidiFx::Randomizer { .. } => vec![vec![
            N(Figure::PitchSpread),
            N(Figure::VelocitySpread),
            N(Figure::Timing),
        ]],
    }
}

/// Whether the effect offers New Variation: it uses random numbers.
pub fn varies(fx: &MidiFx) -> bool {
    matches!(
        fx,
        MidiFx::Modulator {
            shape: LfoShape::Random,
            ..
        } | MidiFx::Randomizer { .. }
    )
}

/// Another take of the effect's random numbers. Returns whether it has any.
pub fn new_variation(fx: &mut MidiFx) -> bool {
    match fx {
        MidiFx::Modulator { seed, .. } | MidiFx::Randomizer { seed, .. } => {
            *seed = seed.wrapping_add(1);
            true
        }
        _ => false,
    }
}

/// The note under an effect that sends a controller instead of changing notes.
pub fn note(fx: &MidiFx) -> Option<&'static str> {
    matches!(
        fx,
        MidiFx::Modulator {
            target: ModTarget::Controller { .. },
            ..
        }
    )
    .then(|| tr("Sent to External MIDI tracks"))
}

/// Moves effect `i` one place up the chain. Returns whether it moved.
pub fn move_up(chain: &mut [FxSlot], i: usize) -> bool {
    if i == 0 || i >= chain.len() {
        return false;
    }
    chain.swap(i - 1, i);
    true
}

/// Whether another effect fits, and what adds the one at `kind` in [`MidiFx::all_defaults`].
pub fn add_action(chain: &[FxSlot], kind: usize) -> Option<SlotAction> {
    (chain.len() < MAX_FX).then_some(SlotAction::Add(kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_of_every_effect_reads_and_takes_its_values() {
        for mut fx in MidiFx::all_defaults() {
            for control in rows(&fx).into_iter().flatten() {
                match control {
                    Control::List(list) => {
                        let (names, now) = list.choices(&fx).expect("the list");
                        assert!(now < names.len());
                        for i in (0..names.len()).rev() {
                            list.choose(&mut fx, i);
                            assert_eq!(list.choices(&fx).expect("the list").1, i, "{list:?}");
                        }
                        assert!(!list.choose(&mut fx, 0), "chosen already");
                    }
                    Control::Figure(figure) => {
                        let (min, max) = figure.range();
                        assert!(figure.set(&mut fx, max + 50.0) || figure.get(&fx) == Some(max));
                        assert_eq!(figure.get(&fx), Some(max), "{figure:?}");
                        figure.set(&mut fx, min - 50.0);
                        assert_eq!(figure.get(&fx), Some(min), "{figure:?}");
                        assert!(!figure.set(&mut fx, f32::NAN));
                    }
                }
            }
        }
    }

    #[test]
    fn a_modulator_shows_its_controller_and_offers_a_variation_for_random() {
        let mut fx = MidiFx::all_defaults()[1].clone();
        assert_eq!(rows(&fx)[1].len(), 2);
        assert!(!varies(&fx) && note(&fx).is_none());
        assert_eq!(Figure::Number.get(&fx), None);
        assert!(List::Target.choose(&mut fx, 2));
        assert_eq!(rows(&fx)[1].len(), 3);
        assert_eq!(Figure::Number.get(&fx), Some(f32::from(CONTROLLER)));
        assert!(note(&fx).is_some());
        Figure::Number.set(&mut fx, 11.0);
        assert!(!List::Target.choose(&mut fx, 2), "the number stays");
        assert!(List::Shape.choose(&mut fx, 4));
        assert!(varies(&fx) && new_variation(&mut fx));
        assert!(!new_variation(&mut MidiFx::all_defaults()[2].clone()));
    }

    #[test]
    fn effects_move_up_and_a_full_chain_takes_no_more() {
        let slot = |i: usize| FxSlot {
            fx: MidiFx::all_defaults()[i].clone(),
            on: true,
        };
        let mut chain = vec![slot(2), slot(3)];
        assert!(!move_up(&mut chain, 0) && !move_up(&mut chain, 2));
        assert!(move_up(&mut chain, 1));
        assert_eq!(chain[0].fx.name(), "velocity");
        assert_eq!(add_action(&chain, 2), Some(SlotAction::Add(2)));
        chain.resize(MAX_FX, slot(2));
        assert_eq!(add_action(&chain, 2), None);
    }
}
