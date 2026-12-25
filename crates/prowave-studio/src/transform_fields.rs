//! The fields of the MIDI Transform window as data: which notes it matches (a range of each
//! thing a note has) and what it does to them (an operation each, with its figures). Both
//! interfaces draw these, so that the choices, their first values and their limits are one.
use crate::i18n::tr;
use crate::transform::{ChannelOp, LengthOp, PitchOp, PositionOp, Transform, VelocityOp};

/// Lengths and positions at or above these mean "no limit".
const LONGEST: f32 = 64.0;
const LATEST: f32 = 1024.0;

/// One of the five things a note has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Pitch,
    Velocity,
    Length,
    Position,
    Channel,
}

/// A figure of an operation.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub value: f32,
    pub min: f32,
    pub max: f32,
    /// How much a point of drag changes it.
    pub speed: f32,
    /// Only whole numbers.
    pub whole: bool,
    /// What follows the number, its space included.
    pub suffix: String,
    /// The words before it, when it is not the first.
    pub before: Option<&'static str>,
}

fn whole(value: f32, min: f32, max: f32) -> Figure {
    Figure {
        value,
        min,
        max,
        speed: 1.0,
        whole: true,
        suffix: String::new(),
        before: None,
    }
}

fn beats(value: f32, min: f32, max: f32, speed: f32) -> Figure {
    Figure {
        value,
        min,
        max,
        speed,
        whole: false,
        suffix: format!(" {}", tr("beats")),
        before: None,
    }
}

fn percent(value: f32, min: f32, max: f32) -> Figure {
    Figure {
        suffix: " %".to_string(),
        ..whole(value, min, max)
    }
}

fn semitones(value: f32, min: f32, max: f32) -> Figure {
    Figure {
        suffix: format!(" {}", tr("semitones")),
        ..whole(value, min, max)
    }
}

fn to(figure: Figure) -> Figure {
    Figure {
        before: Some(tr("to")),
        ..figure
    }
}

impl Field {
    /// The order of Logic's Transform window.
    pub const ALL: [Field; 5] = [
        Field::Position,
        Field::Channel,
        Field::Pitch,
        Field::Velocity,
        Field::Length,
    ];

    /// The field's name, with the colon the egui window puts after it.
    pub fn label(self) -> &'static str {
        match self {
            Field::Pitch => tr("Pitch:"),
            Field::Velocity => tr("Velocity:"),
            Field::Length => tr("Length:"),
            Field::Position => tr("Position:"),
            Field::Channel => tr("Channel:"),
        }
    }

    /// The least and greatest end of the range a note must be in.
    pub fn bounds(self) -> (f32, f32) {
        match self {
            Field::Pitch => (0.0, 127.0),
            Field::Velocity => (1.0, 127.0),
            Field::Length => (0.0, LONGEST),
            Field::Position => (0.0, LATEST),
            Field::Channel => (1.0, 16.0),
        }
    }

    /// Whether the range is of whole numbers.
    pub fn whole_range(self) -> bool {
        !matches!(self, Field::Length | Field::Position)
    }

    /// The range as shown: channels counted from one, "no limit" as the greatest end.
    pub fn range(self, t: &Transform) -> (f32, f32) {
        let pair = |(lo, hi): (u8, u8)| (f32::from(lo), f32::from(hi));
        match self {
            Field::Pitch => pair(t.pitch),
            Field::Velocity => pair(t.velocity),
            Field::Length => (t.length.0, t.length.1.min(LONGEST)),
            Field::Position => (t.position.0, t.position.1.min(LATEST)),
            Field::Channel => (
                f32::from(t.channel.0) + 1.0,
                f32::from(t.channel.1.min(15)) + 1.0,
            ),
        }
    }

    /// Sets one end of the range (`upper` the second), keeping the two in order.
    pub fn set_range(self, t: &mut Transform, upper: bool, value: f32) {
        let (min, max) = self.bounds();
        let mut range = self.range(t);
        let mut value = value.clamp(min, max);
        if self.whole_range() {
            value = value.round();
        }
        if upper {
            range.1 = value;
        } else {
            range.0 = value;
        }
        if range.0 > range.1 {
            range = (range.1, range.0);
        }
        let bytes = (range.0 as u8, range.1 as u8);
        let open = |end: f32, most: f32| if end >= most { f32::MAX } else { end };
        match self {
            Field::Pitch => t.pitch = bytes,
            Field::Velocity => t.velocity = bytes,
            Field::Length => t.length = (range.0, open(range.1, LONGEST)),
            Field::Position => t.position = (range.0, open(range.1, LATEST)),
            Field::Channel => {
                t.channel = (bytes.0.max(1) - 1, bytes.1.max(1) - 1);
            }
        }
    }

    /// What can be done to the field, in the order of its list.
    pub fn operations(self) -> Vec<&'static str> {
        match self {
            Field::Pitch => vec![
                tr("Keep"),
                tr("Add"),
                tr("Set"),
                tr("Reverse"),
                tr("Randomize"),
            ],
            Field::Velocity => vec![
                tr("Keep"),
                tr("Add"),
                tr("Set"),
                tr("Scale"),
                tr("Randomize"),
                tr("Limit"),
                tr("Crescendo"),
            ],
            Field::Length => vec![
                tr("Keep"),
                tr("Set"),
                tr("Scale"),
                tr("Legato"),
                tr("At least"),
                tr("At most"),
            ],
            Field::Position => vec![
                tr("Keep"),
                tr("Shift"),
                tr("Quantize"),
                tr("Randomize"),
                tr("Scale"),
                tr("Reverse"),
            ],
            Field::Channel => vec![tr("Keep"), tr("Set")],
        }
    }

    /// The place in [`Field::operations`] of what `t` does to the field.
    pub fn operation(self, t: &Transform) -> usize {
        match self {
            Field::Pitch => match t.pitch_op {
                PitchOp::Keep => 0,
                PitchOp::Add(_) => 1,
                PitchOp::Set(_) => 2,
                PitchOp::Flip => 3,
                PitchOp::Randomize(_) => 4,
            },
            Field::Velocity => match t.velocity_op {
                VelocityOp::Keep => 0,
                VelocityOp::Add(_) => 1,
                VelocityOp::Set(_) => 2,
                VelocityOp::Scale(_) => 3,
                VelocityOp::Randomize(_) => 4,
                VelocityOp::Limit(..) => 5,
                VelocityOp::Ramp(..) => 6,
            },
            Field::Length => match t.length_op {
                LengthOp::Keep => 0,
                LengthOp::Set(_) => 1,
                LengthOp::Scale(_) => 2,
                LengthOp::Legato => 3,
                LengthOp::AtLeast(_) => 4,
                LengthOp::AtMost(_) => 5,
            },
            Field::Position => match t.position_op {
                PositionOp::Keep => 0,
                PositionOp::Shift(_) => 1,
                PositionOp::Quantize { .. } => 2,
                PositionOp::Randomize(_) => 3,
                PositionOp::Scale(_) => 4,
                PositionOp::Reverse => 5,
            },
            Field::Channel => match t.channel_op {
                ChannelOp::Keep => 0,
                ChannelOp::Set(_) => 1,
            },
        }
    }

    /// Takes the operation at `index`, with its first figures. The one it has already is left
    /// as it is.
    pub fn choose(self, t: &mut Transform, index: usize) {
        if index == self.operation(t) {
            return;
        }
        match self {
            Field::Pitch => {
                t.pitch_op = match index {
                    0 => PitchOp::Keep,
                    1 => PitchOp::Add(12),
                    2 => PitchOp::Set(60),
                    3 => PitchOp::Flip,
                    _ => PitchOp::Randomize(12),
                };
            }
            Field::Velocity => {
                t.velocity_op = match index {
                    0 => VelocityOp::Keep,
                    1 => VelocityOp::Add(10),
                    2 => VelocityOp::Set(100),
                    3 => VelocityOp::Scale(120),
                    4 => VelocityOp::Randomize(8),
                    5 => VelocityOp::Limit(1, 100),
                    _ => VelocityOp::Ramp(40, 120),
                };
            }
            Field::Length => {
                t.length_op = match index {
                    0 => LengthOp::Keep,
                    1 => LengthOp::Set(0.5),
                    2 => LengthOp::Scale(50),
                    3 => LengthOp::Legato,
                    4 => LengthOp::AtLeast(0.25),
                    _ => LengthOp::AtMost(0.5),
                };
            }
            Field::Position => {
                t.position_op = match index {
                    0 => PositionOp::Keep,
                    1 => PositionOp::Shift(0.25),
                    2 => PositionOp::Quantize {
                        grid: 0.25,
                        strength: 100,
                    },
                    3 => PositionOp::Randomize(0.03),
                    4 => PositionOp::Scale(200),
                    _ => PositionOp::Reverse,
                };
            }
            Field::Channel => {
                t.channel_op = match index {
                    0 => ChannelOp::Keep,
                    _ => ChannelOp::Set(0),
                };
            }
        }
    }

    /// The figures of what is done to the field.
    pub fn figures(self, t: &Transform) -> Vec<Figure> {
        match self {
            Field::Pitch => match t.pitch_op {
                PitchOp::Add(d) => vec![semitones(f32::from(d), -48.0, 48.0)],
                PitchOp::Set(p) => vec![whole(f32::from(p), 0.0, 127.0)],
                PitchOp::Randomize(most) => vec![semitones(f32::from(most), 0.0, 48.0)],
                PitchOp::Keep | PitchOp::Flip => Vec::new(),
            },
            Field::Velocity => match t.velocity_op {
                VelocityOp::Add(d) => vec![whole(f32::from(d), -127.0, 127.0)],
                VelocityOp::Set(v) => vec![whole(f32::from(v), 1.0, 127.0)],
                VelocityOp::Scale(p) => vec![percent(f32::from(p), 10.0, 400.0)],
                VelocityOp::Randomize(a) => vec![whole(f32::from(a), 0.0, 127.0)],
                VelocityOp::Limit(a, b) | VelocityOp::Ramp(a, b) => vec![
                    whole(f32::from(a), 1.0, 127.0),
                    to(whole(f32::from(b), 1.0, 127.0)),
                ],
                VelocityOp::Keep => Vec::new(),
            },
            Field::Length => match t.length_op {
                LengthOp::Set(l) | LengthOp::AtLeast(l) | LengthOp::AtMost(l) => {
                    vec![beats(l, 0.01, 64.0, 0.05)]
                }
                LengthOp::Scale(p) => vec![percent(f32::from(p), 10.0, 400.0)],
                LengthOp::Keep | LengthOp::Legato => Vec::new(),
            },
            Field::Position => match t.position_op {
                PositionOp::Shift(d) => vec![beats(d, -64.0, 64.0, 0.01)],
                PositionOp::Quantize { grid, strength } => {
                    let mut strength = percent(f32::from(strength), 0.0, 100.0);
                    strength.before = Some(tr("Strength:"));
                    vec![beats(grid, 0.01, 4.0, 0.01), strength]
                }
                PositionOp::Randomize(a) => vec![beats(a, 0.0, 1.0, 0.005)],
                PositionOp::Scale(p) => vec![percent(f32::from(p), 10.0, 400.0)],
                PositionOp::Keep | PositionOp::Reverse => Vec::new(),
            },
            Field::Channel => match t.channel_op {
                ChannelOp::Set(c) => vec![whole(f32::from(c) + 1.0, 1.0, 16.0)],
                ChannelOp::Keep => Vec::new(),
            },
        }
    }

    /// Sets figure `index` of [`Field::figures`].
    pub fn set_figure(self, t: &mut Transform, index: usize, value: f32) {
        let Some(figure) = self.figures(t).into_iter().nth(index) else {
            return;
        };
        if !value.is_finite() {
            return;
        }
        let mut v = value.clamp(figure.min, figure.max);
        if figure.whole {
            v = v.round();
        }
        let (byte, wide) = (v as u8, v as u16);
        match self {
            Field::Pitch => match &mut t.pitch_op {
                PitchOp::Add(d) => *d = v as i8,
                PitchOp::Set(p) | PitchOp::Randomize(p) => *p = byte,
                PitchOp::Keep | PitchOp::Flip => {}
            },
            Field::Velocity => match &mut t.velocity_op {
                VelocityOp::Add(d) => *d = v as i16,
                VelocityOp::Set(a) | VelocityOp::Randomize(a) => *a = byte,
                VelocityOp::Scale(p) => *p = wide,
                VelocityOp::Limit(low, high) => {
                    if index == 0 {
                        *low = byte;
                    } else {
                        *high = byte;
                    }
                    // The limit's ends stay in order.
                    *high = (*high).max(*low);
                }
                VelocityOp::Ramp(from, until) => {
                    if index == 0 {
                        *from = byte;
                    } else {
                        *until = byte;
                    }
                }
                VelocityOp::Keep => {}
            },
            Field::Length => match &mut t.length_op {
                LengthOp::Set(l) | LengthOp::AtLeast(l) | LengthOp::AtMost(l) => *l = v,
                LengthOp::Scale(p) => *p = wide,
                LengthOp::Keep | LengthOp::Legato => {}
            },
            Field::Position => match &mut t.position_op {
                PositionOp::Shift(d) | PositionOp::Randomize(d) => *d = v,
                PositionOp::Quantize { grid, strength } => {
                    if index == 0 {
                        *grid = v;
                    } else {
                        *strength = byte;
                    }
                }
                PositionOp::Scale(p) => *p = wide,
                PositionOp::Keep | PositionOp::Reverse => {}
            },
            Field::Channel => {
                if let ChannelOp::Set(c) = &mut t.channel_op {
                    *c = byte.clamp(1, 16) - 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transform::Preset;

    #[test]
    fn every_operation_has_a_name_and_its_figures_are_in_range() {
        for field in Field::ALL {
            let mut t = Transform::default();
            assert_eq!(field.operation(&t), 0, "{field:?}");
            for i in 0..field.operations().len() {
                field.choose(&mut t, i);
                assert_eq!(field.operation(&t), i, "{field:?}");
                for f in field.figures(&t) {
                    assert!((f.min..=f.max).contains(&f.value), "{field:?} {i}: {f:?}");
                }
            }
        }
    }

    #[test]
    fn figures_are_clamped_rounded_and_kept_as_the_operation_has_them() {
        let mut t = Preset::Transpose.transform();
        Field::Pitch.set_figure(&mut t, 0, -99.0);
        assert_eq!(t.pitch_op, PitchOp::Add(-48));
        Field::Velocity.choose(&mut t, 5);
        Field::Velocity.set_figure(&mut t, 0, 110.4);
        assert_eq!(
            t.velocity_op,
            VelocityOp::Limit(110, 110),
            "low pushes high"
        );
        Field::Velocity.choose(&mut t, 6);
        Field::Velocity.set_figure(&mut t, 1, 20.0);
        assert_eq!(t.velocity_op, VelocityOp::Ramp(40, 20), "a ramp may fall");
        Field::Channel.choose(&mut t, 1);
        Field::Channel.set_figure(&mut t, 0, 3.0);
        assert_eq!(t.channel_op, ChannelOp::Set(2));
        Field::Position.choose(&mut t, 2);
        Field::Position.set_figure(&mut t, 1, 40.0);
        Field::Position.set_figure(&mut t, 0, f32::NAN);
        assert_eq!(
            t.position_op,
            PositionOp::Quantize {
                grid: 0.25,
                strength: 40
            }
        );
        Field::Length.set_figure(&mut t, 0, 9.0);
        assert_eq!(t.length_op, LengthOp::Keep, "no figure, no change");
    }

    #[test]
    fn a_range_keeps_its_ends_in_order_and_its_top_is_no_limit() {
        let mut t = Transform::default();
        Field::Pitch.set_range(&mut t, false, 90.0);
        Field::Pitch.set_range(&mut t, true, 40.0);
        assert_eq!(t.pitch, (40, 90));
        assert_eq!(Field::Length.range(&t), (0.0, LONGEST));
        Field::Length.set_range(&mut t, true, 1.5);
        assert_eq!(t.length, (0.0, 1.5));
        Field::Length.set_range(&mut t, true, LONGEST);
        assert_eq!(t.length, (0.0, f32::MAX));
        Field::Position.set_range(&mut t, false, 8.0);
        assert_eq!(t.position, (8.0, f32::MAX));
        Field::Channel.set_range(&mut t, false, 3.0);
        Field::Channel.set_range(&mut t, true, 1.0);
        assert_eq!(t.channel, (0, 2));
        assert_eq!(Field::Channel.range(&t), (1.0, 3.0));
    }
}
