//! Delay Designer's tap editor (Logic: Delay Designer's main display): the taps on a time line,
//! one view for each of what a tap has (level, pan, pitch, cutoff, resonance). Click the empty
//! display to make a tap, drag one to move it in time and value, right-click it to remove it;
//! the selected tap's settings are listed below.
//!
//! The display's places are in the interface's points, from the top left of the area the taps
//! are drawn in.
use crate::i18n::tr;
use prowave_fx::delay_designer::{Tap, MAX_TAPS, MAX_TIME_MS};

/// The views, in the order the egui app offers them.
pub const VIEWS: [View; 5] = [
    View::Level,
    View::Pan,
    View::Pitch,
    View::Cutoff,
    View::Resonance,
];

/// How close to a tap's dot a press must be to take it, in points.
pub const HIT: f32 = 10.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    #[default]
    Level,
    Pan,
    Pitch,
    Cutoff,
    Resonance,
}

impl View {
    pub fn name(self) -> &'static str {
        match self {
            View::Level => tr("Level"),
            View::Pan => tr("Pan"),
            View::Pitch => tr("Transpose"),
            View::Cutoff => tr("Cutoff"),
            View::Resonance => tr("Resonance"),
        }
    }

    /// Where a tap sits (0 at the bottom, 1 at the top).
    pub fn height_of(self, t: &Tap) -> f32 {
        match self {
            View::Level => (t.level_db + 60.0) / 66.0,
            View::Pan => (t.pan + 1.0) / 2.0,
            View::Pitch => (t.pitch + 24.0) / 48.0,
            View::Cutoff => (t.low_pass / 20.0).log10() / 3.0,
            View::Resonance => t.resonance,
        }
    }

    /// Sets what the view shows from a height 0..=1.
    pub fn set_height(self, t: &mut Tap, h: f32) {
        let h = h.clamp(0.0, 1.0);
        match self {
            View::Level => t.level_db = (h * 66.0 - 60.0).clamp(-60.0, 6.0),
            View::Pan => t.pan = h * 2.0 - 1.0,
            View::Pitch => t.pitch = (h * 48.0 - 24.0).round(),
            View::Cutoff => t.low_pass = 20.0 * 1000f32.powf(h),
            View::Resonance => t.resonance = h,
        }
    }

    /// The height a tap's stem starts from.
    pub fn base(self) -> f32 {
        match self {
            View::Pan | View::Pitch => 0.5,
            _ => 0.0,
        }
    }
}

/// The time at the right edge of the display, in ms: room for the last tap, in round steps.
pub fn span_ms(taps: &[Tap]) -> f32 {
    let last = taps.iter().map(|t| t.time_ms).fold(0.0, f32::max);
    ((last * 1.15 / 500.0).ceil() * 500.0).clamp(1_000.0, MAX_TIME_MS)
}

/// The area the taps are drawn in: its size and the time at its right edge.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plot {
    pub width: f32,
    pub height: f32,
    pub span: f32,
}

impl Plot {
    /// Where the dot of tap `t` is.
    pub fn place(&self, t: &Tap, view: View) -> (f32, f32) {
        (
            self.width * t.time_ms / self.span,
            self.height * (1.0 - view.height_of(t)),
        )
    }

    /// The tap under `(x, y)`, the nearest within [`HIT`].
    pub fn hit(&self, taps: &[Tap], view: View, (x, y): (f32, f32)) -> Option<usize> {
        taps.iter()
            .enumerate()
            .map(|(i, t)| {
                let (at, up) = self.place(t, view);
                (i, (at - x).hypot(up - y))
            })
            .filter(|(_, d)| *d <= HIT)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Moves `t` to `(x, y)`: in time and in what the view shows.
    pub fn move_tap(&self, t: &mut Tap, view: View, (x, y): (f32, f32)) {
        t.time_ms = (x / self.width * self.span).round().clamp(1.0, MAX_TIME_MS);
        view.set_height(t, 1.0 - y / self.height);
    }

    /// A new tap where the display was clicked.
    pub fn tap_at(&self, view: View, at: (f32, f32)) -> Tap {
        let mut tap = Tap::default();
        self.move_tap(&mut tap, view, at);
        tap
    }
}

/// Adds a tap where the display was clicked; returns its place in the list, `None` when the
/// list is full.
pub fn add_tap(list: &mut Vec<Tap>, plot: Plot, view: View, at: (f32, f32)) -> Option<usize> {
    if list.len() >= MAX_TAPS {
        return None;
    }
    list.push(plot.tap_at(view, at));
    Some(list.len() - 1)
}

/// Removes tap `i` and keeps `selected` within the list.
pub fn remove_tap(list: &mut Vec<Tap>, i: usize, selected: &mut usize) -> bool {
    if i >= list.len() {
        return false;
    }
    list.remove(i);
    *selected = (*selected).min(list.len().saturating_sub(1));
    true
}

/// A number of a tap, as the row under the display lists them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TapField {
    Time,
    Level,
    Pan,
    Transpose,
    HighCut,
    LowCut,
    Resonance,
}

impl TapField {
    pub const ALL: [TapField; 7] = [
        TapField::Time,
        TapField::Level,
        TapField::Pan,
        TapField::Transpose,
        TapField::HighCut,
        TapField::LowCut,
        TapField::Resonance,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TapField::Time => tr("Time"),
            TapField::Level => tr("Level"),
            TapField::Pan => tr("Pan"),
            TapField::Transpose => tr("Transpose"),
            TapField::HighCut => tr("High Cut"),
            TapField::LowCut => tr("Low Cut"),
            TapField::Resonance => tr("Resonance"),
        }
    }

    pub fn range(self) -> (f32, f32) {
        match self {
            TapField::Time => (1.0, MAX_TIME_MS),
            TapField::Level => (-60.0, 6.0),
            TapField::Pan => (-1.0, 1.0),
            TapField::Transpose => (-24.0, 24.0),
            TapField::HighCut | TapField::LowCut => (20.0, 20_000.0),
            TapField::Resonance => (0.0, 1.0),
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            TapField::Time => " ms",
            TapField::Level => " dB",
            TapField::Transpose => " st",
            TapField::HighCut | TapField::LowCut => " Hz",
            TapField::Pan | TapField::Resonance => "",
        }
    }

    /// What a point of drag changes it by.
    pub fn per_point(self) -> f32 {
        let (lo, hi) = self.range();
        ((hi - lo) / 300.0).max(0.01)
    }

    pub fn get(self, t: &Tap) -> f32 {
        match self {
            TapField::Time => t.time_ms,
            TapField::Level => t.level_db,
            TapField::Pan => t.pan,
            TapField::Transpose => t.pitch,
            TapField::HighCut => t.low_pass,
            TapField::LowCut => t.high_pass,
            TapField::Resonance => t.resonance,
        }
    }

    /// Sets it, kept in its range; a value that is no number is left out.
    pub fn set(self, t: &mut Tap, value: f32) {
        if !value.is_finite() {
            return;
        }
        let (lo, hi) = self.range();
        let value = value.clamp(lo, hi);
        match self {
            TapField::Time => t.time_ms = value,
            TapField::Level => t.level_db = value,
            TapField::Pan => t.pan = value,
            TapField::Transpose => t.pitch = value,
            TapField::HighCut => t.low_pass = value,
            TapField::LowCut => t.high_pass = value,
            TapField::Resonance => t.resonance = value,
        }
    }

    /// How a value reads: one decimal at most, then the unit.
    pub fn text(self, value: f32) -> String {
        let tenths = (value * 10.0).round() / 10.0;
        format!("{tenths}{}", self.suffix())
    }

    /// The number typed into its field, its unit left out; `None` when it is none.
    pub fn parse(self, text: &str) -> Option<f32> {
        let text = text.trim();
        let number = text.strip_suffix(self.suffix().trim()).unwrap_or(text);
        number.trim().parse::<f32>().ok().filter(|v| v.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_value_is_kept_in_range_and_nonsense_is_refused() {
        let mut t = Tap::default();
        TapField::Time.set(&mut t, TapField::Time.parse(" 900 ms ").expect("a number"));
        assert_eq!(t.time_ms, 900.0);
        TapField::Level.set(&mut t, TapField::Level.parse("40").expect("a number"));
        assert_eq!(t.level_db, 6.0);
        for bad in ["", "abc", "NaN", "inf", "12 dB"] {
            assert_eq!(TapField::Time.parse(bad), None, "{bad}");
        }
        assert_eq!(TapField::Level.text(-6.0), "-6 dB");
        assert_eq!(TapField::Pan.text(0.25), "0.3");
        assert!(!remove_tap(&mut vec![t], 3, &mut 0));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;
