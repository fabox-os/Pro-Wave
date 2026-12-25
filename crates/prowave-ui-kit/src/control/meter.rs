//! Level meters. The bars show the level the owner gives (the engine already lets a peak fall);
//! the peak hold lines and the held peak figure are [`MeterBallistics`], which the owner keeps
//! and feeds once per tick, as the egui Mixer does.

use std::rc::Rc;

use gpui::{canvas, App, ElementId, IntoElement, RenderOnce, Rgba, Styled, Window};

use super::button::{Button, ButtonLook, Press};
use super::Taper;
use crate::words::word;
use crate::{dp, Painter, Theme};

/// How fast a peak hold line falls, in dB per second.
pub const HOLD_FALL_DB_PER_S: f32 = 12.0;
/// The level of silence.
pub const SILENCE_DB: f32 = -120.0;
/// A meter shows nothing below this.
const FLOOR_DB: f32 = -60.0;
/// Above this the bar is yellow, and above 0 dB red.
const WARN_DB: f32 = -6.0;

/// The level of a linear amplitude in dB, [`SILENCE_DB`] for nothing.
fn audible(db: f32) -> f32 {
    if db.is_nan() {
        SILENCE_DB
    } else {
        db.max(SILENCE_DB)
    }
}

/// What a stereo meter remembers between ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeterBallistics {
    levels: [f32; 2],
    holds: [f32; 2],
    peak: f32,
}

impl Default for MeterBallistics {
    fn default() -> Self {
        Self {
            levels: [SILENCE_DB; 2],
            holds: [SILENCE_DB; 2],
            peak: SILENCE_DB,
        }
    }
}

impl MeterBallistics {
    /// Takes the levels (dB, left and right) measured `dt` seconds after the last ones. A hold
    /// line jumps up to a level and falls from it; a long pause counts as a tenth of a second.
    pub fn update(&mut self, levels: [f32; 2], dt: f32) {
        let fall = HOLD_FALL_DB_PER_S * dt.clamp(0.0, 0.1);
        for side in 0..2 {
            let level = audible(levels[side]);
            self.levels[side] = level;
            self.holds[side] = level.max(self.holds[side] - fall).max(SILENCE_DB);
            self.peak = self.peak.max(level);
        }
    }

    pub fn levels(&self) -> [f32; 2] {
        self.levels
    }

    pub fn holds(&self) -> [f32; 2] {
        self.holds
    }

    /// The highest level since the last [`MeterBallistics::reset_peak`].
    pub fn peak(&self) -> f32 {
        self.peak
    }

    pub fn reset_peak(&mut self) {
        self.peak = SILENCE_DB;
    }

    /// Whether anything still shows, so that ticks are still worth their drawing.
    pub fn moving(&self) -> bool {
        self.levels
            .iter()
            .chain(&self.holds)
            .any(|&db| db > FLOOR_DB)
    }
}

pub(crate) fn color_of(db: f32, theme: &Theme) -> Rgba {
    if db > 0.0 {
        theme.meter_red
    } else if db > WARN_DB {
        theme.meter_yellow
    } else {
        theme.meter_green
    }
}

/// The lit part of a bar at `level`, in stretches of one colour: from and to as fractions of the
/// travel, and the colour.
pub(crate) fn stretches(
    level: f32,
    taper: &Taper,
    theme: &Theme,
    inactive: bool,
) -> Vec<(f32, f32, Rgba)> {
    let top = taper.fraction(level);
    if level <= FLOOR_DB {
        return Vec::new();
    }
    [(SILENCE_DB, WARN_DB), (WARN_DB, 0.0), (0.0, 24.0)]
        .into_iter()
        .filter_map(|(low, high)| {
            let (from, to) = (taper.fraction(low), taper.fraction(high).min(top));
            (to > from).then(|| {
                // A colour just inside the stretch.
                let color = color_of(high.min(12.0) - 0.1, theme);
                (from, to, if inactive { theme.meter_off } else { color })
            })
        })
        .collect()
}

/// A stereo meter standing upright, filling its parent's height.
#[derive(IntoElement)]
pub struct Meter {
    levels: [f32; 2],
    holds: [f32; 2],
    taper: Taper,
    inset: f32,
    bar: f32,
    inactive: bool,
    marks: Vec<f32>,
}

impl Meter {
    /// The meter of `ballistics` over `taper`, the fader's law next to a fader.
    pub fn new(ballistics: &MeterBallistics, taper: Taper) -> Self {
        Self {
            levels: ballistics.levels(),
            holds: ballistics.holds(),
            taper,
            inset: 0.0,
            bar: 4.0,
            inactive: false,
            marks: Vec::new(),
        }
    }

    /// Room in points left above and below the bars, to line them up with a fader's travel.
    pub fn inset(mut self, points: f32) -> Self {
        self.inset = points;
        self
    }

    /// Grey bars: the strip makes no sound.
    pub fn inactive(mut self, inactive: bool) -> Self {
        self.inactive = inactive;
        self
    }

    /// Ticks beside the bars at these levels.
    pub fn marks(mut self, levels: &[f32]) -> Self {
        self.marks = levels.to_vec();
        self
    }

    /// The width it takes, in points.
    fn width(&self) -> f32 {
        let ticks = if self.marks.is_empty() { 0.0 } else { 5.0 };
        ticks + 2.0 * self.bar + 3.0
    }
}

impl RenderOnce for Meter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let width = self.width();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let mut p = Painter::new(window, bounds);
                let (w, h) = p.size();
                let travel = (h - 2.0 * self.inset).max(0.0);
                let bottom = self.inset + travel;
                let y = |fraction: f32| bottom - fraction * travel;
                let first = w - 2.0 * self.bar - 2.0;
                for &mark in &self.marks {
                    let at = y(self.taper.fraction(mark)).round();
                    p.rect(first - 5.0, at, 3.0, 1.0, theme.text_dim);
                }
                let housing = 2.0 * self.bar + 3.0;
                p.round(
                    first - 1.0,
                    self.inset,
                    housing,
                    travel,
                    1.0,
                    theme.meter_bg,
                );
                for side in 0..2 {
                    let x = first + side as f32 * (self.bar + 1.0);
                    let level = self.levels[side];
                    for (from, to, color) in stretches(level, &self.taper, &theme, self.inactive) {
                        p.rect(x, y(to), self.bar, y(from) - y(to), color);
                    }
                    let hold = self.holds[side];
                    if hold > FLOOR_DB {
                        let color = if self.inactive {
                            theme.meter_off
                        } else {
                            color_of(hold, &theme)
                        };
                        let at = y(self.taper.fraction(hold));
                        p.rect(x, at, self.bar, 1.5, color);
                    }
                }
            },
        )
        .flex_shrink_0()
        .w(dp(width))
        .h_full()
    }
}

/// The held peak of a meter in a dark box: red once it went over 0 dB. A click asks to reset it.
#[derive(IntoElement)]
pub struct PeakReadout {
    id: ElementId,
    peak: f32,
    reset: Option<Press>,
}

impl PeakReadout {
    /// `peak` in dB, as [`MeterBallistics::peak`] gives it.
    pub fn new(id: impl Into<ElementId>, peak: f32) -> Self {
        Self {
            id: id.into(),
            peak,
            reset: None,
        }
    }

    pub fn on_reset(mut self, reset: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.reset = Some(Rc::new(reset));
        self
    }

    /// Nothing until something was heard.
    fn text(&self) -> String {
        if self.peak <= -100.0 {
            String::new()
        } else {
            format!("{:.1}", self.peak)
        }
    }
}

impl RenderOnce for PeakReadout {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ink = if self.peak > 0.0 {
            theme.meter_red
        } else {
            theme.peak_green
        };
        let button = Button::new(self.id.clone())
            .look(ButtonLook::Field)
            .text(self.text())
            .ink(ink)
            .grow()
            .label(word("Peak level"));
        match self.reset {
            Some(reset) => button.on_click(move |window, cx| reset(window, cx)),
            None => button,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_line_jumps_up_and_falls_12_db_a_second() {
        let mut meter = MeterBallistics::default();
        meter.update([-6.0, -12.0], 0.0);
        assert_eq!(meter.holds(), [-6.0, -12.0]);
        for _ in 0..5 {
            meter.update([SILENCE_DB; 2], 0.1);
        }
        let [left, right] = meter.holds();
        assert!((left + 12.0).abs() < 1e-4, "{left}");
        assert!((right + 18.0).abs() < 1e-4, "{right}");
        assert_eq!(meter.levels(), [SILENCE_DB; 2]);
        assert_eq!(meter.peak(), -6.0);
        meter.update([-3.0, -40.0], 0.05);
        assert_eq!(meter.holds()[0], -3.0);
        assert_eq!(meter.peak(), -3.0);
        meter.reset_peak();
        assert_eq!(meter.peak(), SILENCE_DB);
    }

    #[test]
    fn a_long_pause_or_a_bad_level_does_not_upset_it() {
        let mut meter = MeterBallistics::default();
        meter.update([0.0, 0.0], 0.02);
        meter.update([f32::NAN, f32::NEG_INFINITY], 30.0);
        assert_eq!(meter.levels(), [SILENCE_DB; 2]);
        assert!((meter.holds()[0] + 1.2).abs() < 1e-4);
        assert!(meter.moving());
        for _ in 0..100 {
            meter.update([SILENCE_DB; 2], 0.1);
        }
        assert!(!meter.moving());
    }

    #[test]
    fn a_bar_is_green_then_yellow_then_red() {
        let theme = Theme::LOGIC;
        let taper = Taper::linear(-60.0, 6.0);
        let colors = |level| {
            stretches(level, &taper, &theme, false)
                .iter()
                .map(|s| s.2)
                .collect::<Vec<_>>()
        };
        assert_eq!(colors(SILENCE_DB), []);
        assert_eq!(colors(-20.0), [theme.meter_green]);
        assert_eq!(colors(-3.0), [theme.meter_green, theme.meter_yellow]);
        assert_eq!(
            colors(2.0),
            [theme.meter_green, theme.meter_yellow, theme.meter_red]
        );
    }
}
