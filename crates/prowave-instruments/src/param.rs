//! One setting of an instrument: its name and section in the editor, its range and how it is
//! shown.

/// How a setting is drawn and what its numbers mean.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParamKind {
    /// A knob; the text is the unit (may be empty).
    Knob(&'static str),
    /// A knob turned on a logarithmic scale (frequencies and times).
    Log(&'static str),
    /// A whole number chosen with a knob.
    Int(&'static str),
    /// One name of a list; the value is its index.
    Choice(&'static [&'static str]),
    /// Off (0) or on (1).
    Toggle,
    /// Edited by a special view (step grid, envelope editor), not listed with the knobs.
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamSpec {
    pub name: &'static str,
    pub section: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub kind: ParamKind,
}

impl ParamSpec {
    /// `v` put into range (whole for choices, toggles and counts); the default for a number
    /// that is not finite.
    pub fn clamp(&self, v: f32) -> f32 {
        if !v.is_finite() {
            return self.default;
        }
        let v = v.clamp(self.min, self.max);
        match self.kind {
            ParamKind::Choice(_) | ParamKind::Toggle | ParamKind::Int(_) => v.round(),
            _ => v,
        }
    }
}

const fn spec(
    name: &'static str,
    section: &'static str,
    min: f32,
    max: f32,
    default: f32,
    kind: ParamKind,
) -> ParamSpec {
    ParamSpec {
        name,
        section,
        min,
        max,
        default,
        kind,
    }
}

pub(crate) const fn knob(
    name: &'static str,
    section: &'static str,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
) -> ParamSpec {
    spec(name, section, min, max, default, ParamKind::Knob(unit))
}

pub(crate) const fn log(
    name: &'static str,
    section: &'static str,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
) -> ParamSpec {
    spec(name, section, min, max, default, ParamKind::Log(unit))
}

pub(crate) const fn int(
    name: &'static str,
    section: &'static str,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
) -> ParamSpec {
    spec(name, section, min, max, default, ParamKind::Int(unit))
}

/// A level from 0 to 1.
pub(crate) const fn amount(name: &'static str, section: &'static str, default: f32) -> ParamSpec {
    knob(name, section, 0.0, 1.0, default, "")
}

pub(crate) const fn choice(
    name: &'static str,
    section: &'static str,
    names: &'static [&'static str],
    default: usize,
) -> ParamSpec {
    spec(
        name,
        section,
        0.0,
        (names.len() - 1) as f32,
        default as f32,
        ParamKind::Choice(names),
    )
}

pub(crate) const fn toggle(name: &'static str, section: &'static str, on: bool) -> ParamSpec {
    spec(
        name,
        section,
        0.0,
        1.0,
        if on { 1.0 } else { 0.0 },
        ParamKind::Toggle,
    )
}

pub(crate) const fn hidden(min: f32, max: f32, default: f32) -> ParamSpec {
    spec("", "", min, max, default, ParamKind::Hidden)
}

/// Declares the settings of an instrument: a `const` index for each, in order, and the table
/// `SPECS`.
macro_rules! params {
    ($($id:ident => $spec:expr),+ $(,)?) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        enum Index { $($id),+ }
        $( pub const $id: usize = Index::$id as usize; )+
        pub(crate) static SPECS: &[$crate::param::ParamSpec] = &[ $($spec),+ ];
    };
}
pub(crate) use params;

/// The settings of one instrument while it plays.
pub(crate) struct Settings {
    specs: &'static [ParamSpec],
    values: Vec<f32>,
}

impl Settings {
    pub fn new(specs: &'static [ParamSpec], values: Vec<f32>) -> Self {
        Self { specs, values }
    }

    /// Stores a value in range; returns false for an index that does not exist.
    pub fn set(&mut self, index: usize, value: f32) -> bool {
        match (self.specs.get(index), self.values.get_mut(index)) {
            (Some(spec), Some(slot)) => {
                *slot = spec.clamp(value);
                true
            }
            _ => false,
        }
    }

    pub fn get(&self, index: usize) -> f32 {
        self.values.get(index).copied().unwrap_or(0.0)
    }

    pub fn choice(&self, index: usize) -> usize {
        self.get(index) as usize
    }

    pub fn on(&self, index: usize) -> bool {
        self.get(index) >= 0.5
    }
}
