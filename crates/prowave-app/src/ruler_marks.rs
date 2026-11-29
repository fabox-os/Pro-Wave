//! The marks of the bar ruler over the Tracks area (Logic Pro: the ruler of the main window).
//!
//! The ruler adapts to the zoom as Logic's does. Zoomed out, only every 2nd, 4th, 8th… bar is
//! numbered. Zoomed in, the beats get lines and then numbers: first short ("2", "3", "4") and,
//! when there is room, in full ("5.2", "5.3", "5.4"). Zoomed in further, the divisions (16th
//! notes) get lines and then numbers too ("5.2.3"). Whether a row of numbers fits is decided by
//! measuring its widest label, so the ruler never prints numbers over each other at any zoom
//! or font size.
//!
//! The tiering (a finer row of headings that appears when the zoom gives its measured labels
//! room, in a short form first and in full when there is more) is adapted from the decade and
//! year headings of the OpenTimeline renderer (`open-timeline-renderer`, `Engine::update_headings`
//! and `Engine::update_measured_layout_params`), which is under the MIT licence:
//!
//! Copyright 2025 Harry Hudson
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy of this software
//! and associated documentation files (the "Software"), to deal in the Software without
//! restriction, including without limitation the rights to use, copy, modify, merge, publish,
//! distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
//! Software is furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all copies or
//! substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
//! BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
//! NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
//! DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

use crate::model::BarInfo;

/// What a mark of the ruler stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkLevel {
    Bar,
    Beat,
    Division,
}

/// One line of the ruler, with its number when it has one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RulerMark {
    /// Where it is, in quarter notes.
    pub beat: f64,
    pub level: MarkLevel,
    pub label: Option<String>,
}

/// Font sizes of the numbers of bars, beats and divisions, in points.
pub(crate) const BAR_FONT: f32 = 11.5;
pub(crate) const BEAT_FONT: f32 = 10.0;
pub(crate) const DIVISION_FONT: f32 = 9.0;

/// Quarter notes in one division: a 16th note, Logic's default Division.
const DIVISION_QN: f64 = 0.25;
/// Room kept on each side of a number, in points.
const LABEL_PAD: f32 = 7.0;
/// Least room between two beat lines, and between two division lines, for them to be drawn.
const MIN_BEAT_LINE_PX: f32 = 10.0;
const MIN_DIVISION_LINE_PX: f32 = 6.0;

/// The marks for `bars` (the bars in view, in order) at `beat_px` points per quarter note.
/// `width(text, font_size)` measures a label, in points.
pub(crate) fn ruler_marks(
    bars: &[BarInfo],
    beat_px: f32,
    width: &dyn Fn(&str, f32) -> f32,
) -> Vec<RulerMark> {
    let Some(last) = bars.last() else {
        return Vec::new();
    };
    let beat_px = beat_px.max(1e-3);
    let fits = |space: f32, probe: &str, font: f32| space >= width(probe, font) + 2.0 * LABEL_PAD;
    // The widest numbers in view: the last bar's number, with the most beats any bar has.
    let last_bar = last.bar0 + 1;
    let most_beats = bars.iter().map(|b| b.num).max().unwrap_or(4).max(1);
    let most_divs = bars.iter().map(divisions_per_beat).max().unwrap_or(0);

    // Bars: number every `stride`th bar (1, 2, 4, 8, …), the narrowest bar deciding.
    let narrowest = bars
        .iter()
        .map(|b| b.num as f32 * b.unit as f32 * beat_px)
        .fold(f32::INFINITY, f32::min);
    let bar_probe = last_bar.to_string();
    let mut stride = 1u32;
    while stride < 4096 && !fits(stride as f32 * narrowest, &bar_probe, BAR_FONT) {
        stride *= 2;
    }

    // Beats: numbered in full ("5.2") when it fits, else short ("2"), else not at all.
    let shortest_beat = bars
        .iter()
        .map(|b| b.unit as f32 * beat_px)
        .fold(f32::INFINITY, f32::min);
    let beat_lines = stride == 1 && shortest_beat >= MIN_BEAT_LINE_PX;
    let beat_full = beat_lines
        && fits(
            shortest_beat,
            &format!("{last_bar}.{most_beats}"),
            BEAT_FONT,
        );
    let beat_short =
        beat_lines && !beat_full && fits(shortest_beat, &most_beats.to_string(), BEAT_FONT);

    // Divisions: lines when they have room, numbers ("5.2.3") only beside full beat numbers.
    let div_px = DIVISION_QN as f32 * beat_px;
    let div_lines = beat_lines && most_divs > 0 && div_px >= MIN_DIVISION_LINE_PX;
    let div_full = div_lines
        && beat_full
        && fits(
            div_px,
            &format!("{last_bar}.{most_beats}.{most_divs}"),
            DIVISION_FONT,
        );

    let mut out = Vec::new();
    for bar in bars {
        let number = bar.bar0 + 1;
        out.push(RulerMark {
            beat: bar.start,
            level: MarkLevel::Bar,
            label: (bar.bar0 % stride == 0).then(|| number.to_string()),
        });
        if !beat_lines {
            continue;
        }
        let divs = if div_lines {
            divisions_per_beat(bar)
        } else {
            0
        };
        for beat in 0..bar.num.max(1) {
            let beat_start = bar.start + beat as f64 * bar.unit;
            if beat > 0 {
                let label = if beat_full {
                    Some(format!("{number}.{}", beat + 1))
                } else if beat_short {
                    Some((beat + 1).to_string())
                } else {
                    None
                };
                out.push(RulerMark {
                    beat: beat_start,
                    level: MarkLevel::Beat,
                    label,
                });
            }
            for div in 1..divs {
                out.push(RulerMark {
                    beat: beat_start + div as f64 * DIVISION_QN,
                    level: MarkLevel::Division,
                    label: div_full.then(|| format!("{number}.{}.{}", beat + 1, div + 1)),
                });
            }
        }
    }
    out
}

/// Divisions in one beat of `bar`: 4 in a quarter-note beat, 2 in an eighth-note beat, none
/// when a beat is a division or shorter.
fn divisions_per_beat(bar: &BarInfo) -> u32 {
    let n = (bar.unit / DIVISION_QN).round();
    if n >= 2.0 {
        n as u32
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character is 0.6 em wide.
    fn width(text: &str, font: f32) -> f32 {
        text.chars().count() as f32 * font * 0.6
    }

    /// `count` bars of `num`/`den` from bar 1.
    fn bars(count: u32, num: u8, den: u8) -> Vec<BarInfo> {
        let unit = 4.0 / den as f64;
        (0..count)
            .map(|bar0| BarInfo {
                bar0,
                start: bar0 as f64 * num as f64 * unit,
                num,
                unit,
            })
            .collect()
    }

    fn labels(marks: &[RulerMark], level: MarkLevel) -> Vec<String> {
        marks
            .iter()
            .filter(|m| m.level == level)
            .filter_map(|m| m.label.clone())
            .collect()
    }

    fn count(marks: &[RulerMark], level: MarkLevel) -> usize {
        marks.iter().filter(|m| m.level == level).count()
    }

    #[test]
    fn no_bars_no_marks() {
        assert!(ruler_marks(&[], 20.0, &width).is_empty());
    }

    #[test]
    fn zoomed_out_numbers_every_few_bars() {
        // A 4/4 bar is 8 points: "16" needs 2 × 6.9 + 14 = 27.8, so every 4th bar (32 points).
        let marks = ruler_marks(&bars(16, 4, 4), 2.0, &width);
        assert_eq!(labels(&marks, MarkLevel::Bar), ["1", "5", "9", "13"]);
        assert_eq!(count(&marks, MarkLevel::Bar), 16);
        assert_eq!(count(&marks, MarkLevel::Beat), 0);
    }

    #[test]
    fn every_bar_numbered_with_plain_beat_lines() {
        // Beats 12 points apart: lines, but "4" needs 6 + 14 = 20 points.
        let marks = ruler_marks(&bars(4, 4, 4), 12.0, &width);
        assert_eq!(labels(&marks, MarkLevel::Bar), ["1", "2", "3", "4"]);
        assert_eq!(count(&marks, MarkLevel::Beat), 12);
        assert!(labels(&marks, MarkLevel::Beat).is_empty());
        assert_eq!(count(&marks, MarkLevel::Division), 0);
    }

    #[test]
    fn short_then_full_beat_numbers() {
        // 22 points: "4" fits (20), "4.4" does not (32).
        let marks = ruler_marks(&bars(4, 4, 4), 22.0, &width);
        assert_eq!(&labels(&marks, MarkLevel::Beat)[..3], ["2", "3", "4"]);
        // 34 points: "4.4" fits.
        let marks = ruler_marks(&bars(4, 4, 4), 34.0, &width);
        assert_eq!(
            &labels(&marks, MarkLevel::Beat)[..4],
            ["1.2", "1.3", "1.4", "2.2"]
        );
    }

    #[test]
    fn divisions_get_lines_then_numbers() {
        // Divisions 9 points apart: lines (3 per quarter-note beat), no numbers.
        let marks = ruler_marks(&bars(2, 4, 4), 36.0, &width);
        assert_eq!(count(&marks, MarkLevel::Division), 2 * 4 * 3);
        assert!(labels(&marks, MarkLevel::Division).is_empty());
        // "2.4.4" needs 5 × 5.4 + 14 = 41 points; divisions 45 points apart fit it.
        let marks = ruler_marks(&bars(2, 4, 4), 180.0, &width);
        let divs = labels(&marks, MarkLevel::Division);
        assert_eq!(&divs[..4], ["1.1.2", "1.1.3", "1.1.4", "1.2.2"]);
        let at = marks
            .iter()
            .find(|m| m.label.as_deref() == Some("1.2.3"))
            .map(|m| m.beat);
        assert_eq!(at, Some(1.5));
    }

    #[test]
    fn eighth_note_beats_have_two_divisions() {
        // 6/8: six beats of an eighth note, each split in two 16ths.
        let marks = ruler_marks(&bars(1, 6, 8), 200.0, &width);
        assert_eq!(count(&marks, MarkLevel::Beat), 5);
        assert_eq!(count(&marks, MarkLevel::Division), 6);
        assert_eq!(labels(&marks, MarkLevel::Beat)[4], "1.6");
    }

    #[test]
    fn sixteenth_note_beats_have_no_divisions() {
        let marks = ruler_marks(&bars(1, 7, 16), 400.0, &width);
        assert_eq!(count(&marks, MarkLevel::Beat), 6);
        assert_eq!(count(&marks, MarkLevel::Division), 0);
    }

    #[test]
    fn mixed_signatures_follow_each_bar() {
        // A 4/4 bar, then a 3/4 bar: the second has two beat lines after its bar line.
        let mut b = bars(1, 4, 4);
        b.push(BarInfo {
            bar0: 1,
            start: 4.0,
            num: 3,
            unit: 1.0,
        });
        let marks = ruler_marks(&b, 40.0, &width);
        let beats: Vec<f64> = marks
            .iter()
            .filter(|m| m.level == MarkLevel::Beat)
            .map(|m| m.beat)
            .collect();
        assert_eq!(beats, [1.0, 2.0, 3.0, 5.0, 6.0]);
        assert_eq!(labels(&marks, MarkLevel::Beat)[3], "2.2");
    }
}
