//! Navigate > Go to Position… (key command `/`): puts the playhead on a bar position
//! (bar, beat, division, tick) or on a SMPTE time. The field typed in last is the one used.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::tracks_area::TracksView;

/// The furthest bar that can be asked for.
const MAX_BAR: u32 = 100_000;

#[derive(Debug)]
pub struct GotoDialog {
    /// "bar beat division tick"
    pub position: String,
    /// "hh:mm:ss:ff.ss"
    pub time: String,
    pub by_time: bool,
    /// The position field takes the keyboard on the next frame (so the `/` that opened the
    /// window is not typed into it).
    pub focus: bool,
    pub opened_at: u64,
}

/// The entries run here. The key command is in `keys/defaults.rs`.
const LABELS: &[&str] = &["Go to Position…"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, p, s| s.goto = Some(GotoDialog::at(p)),
    window: Some(WindowId::GotoPosition),
    ..Feature::NONE
};

impl GotoDialog {
    fn at(p: &Project) -> Self {
        let (bar, beat, div, tick) = p.bbdt(p.position_beats);
        Self {
            position: format!("{bar} {beat} {div} {tick}"),
            time: p.timecode(),
            by_time: false,
            focus: true,
            opened_at: 0,
        }
    }

    /// Where the dialog sends the playhead; `None` when the field cannot be read.
    pub fn target(&self, p: &Project) -> Option<f64> {
        if self.by_time {
            parse_time(p, &self.time)
        } else {
            parse_position(p, &self.position)
        }
    }
}

/// Puts the playhead on `beat` and brings it into view in the Tracks area.
pub fn go(p: &mut Project, v: &mut TracksView, beat: f64) {
    p.position_beats = beat;
    let beat_px = v.bar_w / p.bar_len(0) as f32;
    let x = beat as f32 * beat_px - v.scroll_x;
    if x < 0.0 || x > v.lanes_w - 30.0 {
        v.scroll_x = (beat as f32 * beat_px - v.lanes_w * 0.1).max(0.0);
    }
}

/// The numbers in `text`, which spaces, dots, colons, semicolons or bars separate.
fn numbers(text: &str, most: usize) -> Option<Vec<u32>> {
    let parts: Vec<u32> = text
        .split([' ', '.', ':', ';', '|'])
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().ok())
        .collect::<Option<_>>()?;
    (1..=most).contains(&parts.len()).then_some(parts)
}

/// The position "bar beat division tick", in quarter notes. Each counts from 1 and the last
/// ones may be left out. Values past the end of a bar or beat carry into the next.
pub fn parse_position(p: &Project, text: &str) -> Option<f64> {
    let parts = numbers(text, 4)?;
    let part = |i: usize| parts.get(i).copied().unwrap_or(1);
    let (bar, beat, div, tick) = (part(0), part(1), part(2), part(3));
    if bar > MAX_BAR || [bar, beat, div, tick].contains(&0) {
        return None;
    }
    let bar0 = bar - 1;
    let start = p.bar_to_beats(f64::from(bar0));
    let unit = p.beat_unit_at(start);
    // As `Project::bbdt` counts them: sixteenths, or the whole beat when a beat is shorter.
    let division = unit / (unit * 4.0).max(1.0);
    Some(
        start
            + f64::from(beat - 1) * unit
            + f64::from(div - 1) * division
            + f64::from(tick - 1) / 240.0 * division,
    )
}

/// The position of the SMPTE time "hh:mm:ss:ff.ss" (subframes of 80), in quarter notes; the
/// last parts may be left out. A time before the start of the project is its start.
pub fn parse_time(p: &Project, text: &str) -> Option<f64> {
    let parts = numbers(text, 5)?;
    let part = |i: usize| parts.get(i).copied().unwrap_or(0);
    let (h, m, s, f, sub) = (part(0), part(1), part(2), part(3), part(4));
    if h > 23 || m > 59 || s > 59 || f > 59 || sub > 79 {
        return None;
    }
    let time = prowave_engine::Smpte {
        h: h as u8,
        m: m as u8,
        s: s as u8,
        f: f as u8,
        // The display counts 80 subframes to a frame, the tempo map 100.
        subframe: ((sub * 100 + 40) / 80) as u8,
    };
    let beat = p
        .tempo_map()
        .beat_at_smpte(time, p.smpte_rate, p.smpte_offset_frames());
    Some(beat.max(0.0))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
