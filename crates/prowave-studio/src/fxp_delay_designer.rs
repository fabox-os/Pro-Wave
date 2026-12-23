//! Delay Designer's tap editor (Logic: Delay Designer's main display): the taps on a time line,
//! one view for each of what a tap has (level, pan, pitch, cutoff, resonance). Click the empty
//! display to make a tap, drag one to move it in time and value, right-click it to remove it;
//! the selected tap's settings are listed below.
use crate::i18n::tr;
use prowave_fx::delay_designer::Tap;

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
