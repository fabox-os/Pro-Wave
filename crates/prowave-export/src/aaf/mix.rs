//! A track's volume and pan in an AAF file: its sequence goes into a Mono Audio Gain operation,
//! and that into a Mono Audio Pan operation (AAF Object Specification, "Audio Track Volume and
//! Pan"). A setting that moves is a `VaryingValue` with linear interpolation.
use super::model::{auid, class, component, data_definition, Object, SOUND};
use super::object::{text, Value};

/// The fader or the pan knob of a track over the timeline.
#[derive(Clone, Debug, PartialEq)]
pub enum Level {
    Fixed(f32),
    /// Values at frames of the timeline, in order, joined by straight lines.
    Moving(Vec<(u64, f32)>),
}

/// How the other program is to mix a track.
#[derive(Clone, Debug, PartialEq)]
pub struct Mix {
    /// Linear gain: 1 leaves the audio as it is.
    pub gain: Level,
    /// From 0 (hard left) over 0.5 (centre) to 1 (hard right).
    pub pan: Level,
}

/// The most points kept of one moving setting.
pub const MAX_POINTS: usize = 4096;
const MAX_GAIN: f32 = 16.0;

impl Level {
    /// The level with every value finite and from 0 to `most`, and the points in order.
    fn checked(self, most: f32) -> Self {
        let value = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, most)
            } else {
                0.0
            }
        };
        match self {
            Self::Fixed(v) => Self::Fixed(value(v)),
            Self::Moving(mut points) => {
                points.truncate(MAX_POINTS);
                points.sort_by_key(|p| p.0);
                points.iter_mut().for_each(|p| p.1 = value(p.1));
                match points.as_slice() {
                    [] => Self::Fixed(0.0),
                    [(_, only)] => Self::Fixed(*only),
                    _ => Self::Moving(points),
                }
            }
        }
    }
}

impl Mix {
    pub(super) fn checked(self) -> Self {
        Self {
            gain: self.gain.checked(MAX_GAIN),
            pan: self.pan.checked(1.0),
        }
    }
}

// Property identifiers of the dictionary's sets.
pub(super) const OPERATION_DEFINITIONS: u16 = 0x2603;
const PARAMETER_DEFINITIONS: u16 = 0x2604;
pub(super) const INTERPOLATION_DEFINITIONS: u16 = 0x2609;
const IDENTIFICATION: u16 = 0x1B01;

// Classes of the object model.
const OPERATION_GROUP: u8 = 0x0A;
const CONTROL_POINT: u8 = 0x19;
const OPERATION_DEFINITION: u8 = 0x1C;
const PARAMETER_DEFINITION: u8 = 0x1D;
const INTERPOLATION_DEFINITION: u8 = 0x21;
const CONSTANT_VALUE: u8 = 0x3D;
const VARYING_VALUE: u8 = 0x3E;

/// The identifiers the specification gives its operations and parameters.
const fn registered(first: u32, second: u16) -> [u8; 16] {
    auid(
        first,
        second,
        0x11D3,
        [0x8A, 0x38, 0x00, 0x50, 0x04, 0x0E, 0xF7, 0xD2],
    )
}
const MONO_GAIN: [u8; 16] = registered(0x9D2E_A894, 0x0968);
const MONO_PAN: [u8; 16] = registered(0x9D2E_A893, 0x0968);
const fn parameter(first: u32) -> [u8; 16] {
    auid(
        first,
        0x2267,
        0x11D3,
        [0x8A, 0x4C, 0x00, 0x50, 0x04, 0x0E, 0xF7, 0xD2],
    )
}
const AMPLITUDE: [u8; 16] = parameter(0xE496_2321);
const PAN: [u8; 16] = parameter(0xE496_2322);
const LINEAR: [u8; 16] = auid(
    0x5B6C_85A4,
    0x0EDE,
    0x11D3,
    [0x80, 0xA9, 0x00, 0x60, 0x08, 0x14, 0x3E, 0x6F],
);
/// The type of the values: a rational number.
const RATIONAL: [u8; 16] = auid(
    0x0301_0100,
    0x0000,
    0x0000,
    [0x06, 0x0E, 0x2B, 0x34, 0x01, 0x04, 0x01, 0x01],
);
/// The denominators values and times are written with.
const VALUE_UNIT: i32 = 1 << 20;
const TIME_UNIT: i32 = 1 << 30;

fn rational(numerator: i32, denominator: i32) -> Vec<u8> {
    [numerator.to_le_bytes(), denominator.to_le_bytes()].concat()
}

/// A value whose type is stored with it: byte order, type, value.
fn indirect(value: f32) -> Vec<u8> {
    let n = (f64::from(value) * f64::from(VALUE_UNIT)).round() as i32;
    let mut out = vec![0x4C];
    out.extend_from_slice(&RATIONAL);
    out.extend_from_slice(&rational(n, VALUE_UNIT));
    out
}

fn value_object(definition: [u8; 16], level: &Level, total: u64) -> Object {
    match level {
        Level::Fixed(v) => Object::new(class(CONSTANT_VALUE))
            .data(0x4C01, definition)
            .data(0x4D01, indirect(*v)),
        Level::Moving(points) => {
            let points = points
                .iter()
                .map(|&(frame, v)| {
                    // Where in the operation the point is, from 0 to 1.
                    let at = frame.min(total) as f64 / total.max(1) as f64;
                    let at = (at * f64::from(TIME_UNIT)).round() as i32;
                    Object::new(class(CONTROL_POINT))
                        .data(0x1A02, indirect(v))
                        .data(0x1A03, rational(at, TIME_UNIT))
                })
                .collect();
            Object::new(class(VARYING_VALUE))
                .data(0x4C01, definition)
                // Table 3: Header / Dictionary / InterpolationDefinitions.
                .with(0x4E01, Value::Weak(3, IDENTIFICATION, LINEAR.to_vec()))
                .with(0x4E02, Value::Vector("PointList-4e02", points))
        }
    }
}

fn operation(definition: [u8; 16], input: Object, setting: Object, total: u64) -> Object {
    component(OPERATION_GROUP, SOUND, total)
        // Table 2: Header / Dictionary / OperationDefinitions.
        .with(0x0B01, Value::Weak(2, IDENTIFICATION, definition.to_vec()))
        .with(0x0B02, Value::Vector("InputSegments-b02", vec![input]))
        .with(0x0B03, Value::Vector("Parameters-b03", vec![setting]))
}

/// The track's `sequence` with its volume and pan around it.
pub(super) fn wrap(sequence: Object, total: u64, mix: &Mix) -> Object {
    let gain = value_object(AMPLITUDE, &mix.gain, total);
    let pan = value_object(PAN, &mix.pan, total);
    let faded = operation(MONO_GAIN, sequence, gain, total);
    operation(MONO_PAN, faded, pan, total)
}

fn definition(kind: u8, id: [u8; 16], name: &str) -> Object {
    Object::new(class(kind))
        .data(IDENTIFICATION, id)
        .data(0x1B02, text(name))
}

fn set(pid: u16, name: &'static str, objects: Vec<([u8; 16], Object)>) -> (u16, Value) {
    let objects = objects
        .into_iter()
        .map(|(id, o)| (id.to_vec(), o))
        .collect();
    (pid, Value::Set(name, IDENTIFICATION, objects))
}

/// What the dictionary defines for the operations.
pub(super) fn definitions() -> [(u16, Value); 3] {
    let operations = [
        (MONO_GAIN, "OperationDef_MonoAudioGain"),
        (MONO_PAN, "OperationDef_MonoAudioPan"),
    ]
    .map(|(id, name)| {
        let object = data_definition(definition(OPERATION_DEFINITION, id, name), SOUND, 0x1E01)
            // One input.
            .data(0x1E07, 1i32.to_le_bytes());
        (id, object)
    });
    let parameters = [
        (AMPLITUDE, "ParameterDef_Amplitude"),
        (PAN, "ParameterDef_Pan"),
    ]
    .map(|(id, name)| (id, definition(PARAMETER_DEFINITION, id, name)));
    let linear = definition(INTERPOLATION_DEFINITION, LINEAR, "LinearInterp");
    [
        set(
            OPERATION_DEFINITIONS,
            "OperationDefs-2603",
            operations.into(),
        ),
        set(
            PARAMETER_DEFINITIONS,
            "ParameterDefs-2604",
            parameters.into(),
        ),
        set(
            INTERPOLATION_DEFINITIONS,
            "InterpDefs-2609",
            vec![(LINEAR, linear)],
        ),
    ]
}
