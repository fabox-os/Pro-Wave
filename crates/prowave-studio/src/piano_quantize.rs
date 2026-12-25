//! The Piano Roll's Time Quantize panel: a grid or one of the project's groove templates,
//! Strength, Swing, Q-Flam, Q-Range and, for a groove, Q-Velocity and Q-Length.
use crate::groove::Saved;
use crate::groove_quantize::quantize;
use crate::groove_quantize::Shape;
use crate::model::Note;
use crate::note_edit;
use crate::note_edit::GRIDS;

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// The place in [`GRIDS`], used when no groove is chosen.
    pub grid: usize,
    /// The groove template's place in the project's list.
    pub groove: Option<usize>,
    pub strength: f32,
    pub swing: f32,
    /// In ticks: see [`Shape::range`].
    pub range: i16,
    /// -100 to 100 percent: see [`Shape::velocity`].
    pub velocity: i8,
    pub length: i8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            grid: 3,
            groove: None,
            strength: 1.0,
            swing: 0.0,
            range: 0,
            velocity: 0,
            length: 0,
        }
    }
}

impl Settings {
    /// Quantizes `notes[targets]`.
    pub fn apply(&self, notes: &mut [Note], targets: &[usize], grooves: &[Saved]) {
        let groove = self.groove.and_then(|i| grooves.get(i));
        if let Some(groove) = groove {
            let shape = Shape {
                strength: (self.strength.clamp(0.0, 1.0) * 100.0).round() as u8,
                range: self.range,
                velocity: self.velocity,
                length: self.length,
            };
            for &i in targets {
                if let Some(n) = notes.get_mut(i) {
                    quantize(n, &groove.template, shape);
                }
            }
            return;
        }
        let grid = GRIDS[self.grid.min(GRIDS.len() - 1)].1;
        let mut inside: Vec<usize> = targets.to_vec();
        inside.retain(|&i| {
            notes.get(i).is_some_and(|n| {
                let away = (n.start - (n.start / grid).round() * grid).abs();
                crate::groove_quantize::in_range(f64::from(away) * 960.0, self.range)
            })
        });
        note_edit::quantize(notes, &inside, grid, self.strength, self.swing);
    }
}

/// The most Q-Range either way, in ticks: a quarter note.
const MOST_RANGE: f32 = 960.0;

/// A slider of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slide {
    Strength,
    Swing,
    Flam,
    Range,
    Velocity,
    Length,
}

impl Slide {
    /// The sliders shown, in order: a groove brings its own swing, and adds Q-Velocity and
    /// Q-Length.
    pub fn shown(v: &Settings) -> &'static [Slide] {
        if v.groove.is_some() {
            &[
                Self::Strength,
                Self::Flam,
                Self::Range,
                Self::Velocity,
                Self::Length,
            ]
        } else {
            &[Self::Strength, Self::Swing, Self::Flam, Self::Range]
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Strength => "Strength",
            Self::Swing => "Swing",
            Self::Flam => "Q-Flam",
            Self::Range => "Q-Range",
            Self::Velocity => "Q-Velocity",
            Self::Length => "Q-Length",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Strength => "strength",
            Self::Swing => "swing",
            Self::Flam => "flam",
            Self::Range => "q_range",
            Self::Velocity => "q_velocity",
            Self::Length => "q_length",
        }
    }

    /// The number in the panel's units.
    fn value(self, v: &Settings, flam_ticks: f32) -> f32 {
        match self {
            Self::Strength => v.strength * 100.0,
            Self::Swing => v.swing * 100.0,
            Self::Flam => flam_ticks,
            Self::Range => f32::from(v.range),
            Self::Velocity => f32::from(v.velocity),
            Self::Length => f32::from(v.length),
        }
    }

    /// The number as written beside the slider.
    pub fn text(self, v: &Settings, flam_ticks: f32) -> String {
        format!("{}", self.value(v, flam_ticks).round() as i32)
    }

    /// Where the handle stands, 0 to 1. A centred slider has nought in the middle.
    pub fn position(self, v: &Settings, flam_ticks: f32) -> f32 {
        let value = self.value(v, flam_ticks);
        match self.centred() {
            Some((most, _)) => 0.5 + value / most / 2.0,
            None => value / 100.0,
        }
    }

    /// The most either way and the step of a slider centred on nought.
    fn centred(self) -> Option<(f32, f32)> {
        match self {
            Self::Strength | Self::Swing => None,
            Self::Flam => Some((crate::piano_extras::MOST_FLAM, 5.0)),
            Self::Range => Some((MOST_RANGE, 10.0)),
            Self::Velocity | Self::Length => Some((100.0, 1.0)),
        }
    }

    /// The handle dragged to `n`, 0 to 1.
    pub fn set(self, v: &mut Settings, flam_ticks: &mut f32, n: f32) {
        let centred = self
            .centred()
            .map(|(most, step)| ((n - 0.5) * 2.0 * most / step).round() * step);
        match (self, centred) {
            (Self::Strength, _) => v.strength = n,
            (Self::Swing, _) => v.swing = n,
            (Self::Flam, Some(x)) => *flam_ticks = x,
            (Self::Range, Some(x)) => v.range = x as i16,
            (Self::Velocity, Some(x)) => v.velocity = x as i8,
            (Self::Length, Some(x)) => v.length = x as i8,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_groove_swaps_swing_for_velocity_and_length() {
        let mut v = Settings::default();
        assert!(Slide::shown(&v).contains(&Slide::Swing));
        v.groove = Some(0);
        assert!(!Slide::shown(&v).contains(&Slide::Swing));
        assert!(Slide::shown(&v).contains(&Slide::Length));
    }

    #[test]
    fn centred_sliders_step_and_the_others_run_to_a_hundred() {
        let (mut v, mut flam) = (Settings::default(), 0.0);
        Slide::Flam.set(&mut v, &mut flam, 0.76);
        assert_eq!((flam, Slide::Flam.text(&v, flam).as_str()), (60.0, "60"));
        Slide::Range.set(&mut v, &mut flam, 0.0);
        assert_eq!(v.range, -960);
        Slide::Strength.set(&mut v, &mut flam, 0.25);
        assert_eq!(Slide::Strength.position(&v, flam), 0.25);
        assert_eq!(Slide::Range.position(&v, flam), 0.0);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;
