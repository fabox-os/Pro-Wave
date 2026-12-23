//! The tempo changes and the markers of a project.
use super::*;

/// A tempo change on the Tempo track (Logic: a tempo point): `bpm` from `beat` (quarter notes
/// from the start) until the next change, or, with `ramp`, moving in a straight line to the
/// next change's tempo (a tempo curve).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TempoPoint {
    pub beat: f64,
    pub bpm: f32,
    pub ramp: bool,
}

/// A marker on the Marker track (Logic: Intro, Verse, Chorus...): from `beat` (quarter notes
/// from the start) until the next marker.
#[derive(Clone, PartialEq, Debug)]
pub struct Marker {
    pub beat: f64,
    pub name: String,
    pub color: Rgb,
}

pub const MARKER_COLORS: [Rgb; 8] = [
    Rgb(0x3f, 0x8f, 0xd8),
    Rgb(0x4e, 0xb0, 0x4a),
    Rgb(0xd9, 0xaa, 0x2a),
    Rgb(0xd8, 0x6a, 0x2c),
    Rgb(0xc8, 0x3c, 0x3c),
    Rgb(0xb0, 0x4f, 0xb8),
    Rgb(0x7a, 0x4f, 0xc0),
    Rgb(0x3c, 0xa8, 0xa0),
];

/// Logic Pro's tempo range.
pub const MIN_BPM: f32 = 5.0;

pub const MAX_BPM: f32 = 990.0;

impl Project {
    /// Adds a marker at `beat` named "Marker <n>" (or replaces the name of one already there).
    /// Returns its index.
    pub fn add_marker(&mut self, beat: f64) -> usize {
        let beat = beat.max(0.0);
        if let Some(i) = self
            .markers
            .iter()
            .position(|m| (m.beat - beat).abs() <= 1e-6)
        {
            return i;
        }
        let n = (1..)
            .find(|n| !self.markers.iter().any(|m| m.name == format!("Marker {n}")))
            .unwrap_or(1);
        let i = self.markers.partition_point(|m| m.beat < beat);
        let color = MARKER_COLORS[self.markers.len() % MARKER_COLORS.len()];
        self.markers.insert(
            i,
            Marker {
                beat,
                name: format!("Marker {n}"),
                color,
            },
        );
        i
    }

    /// The marker the playhead at `beat` is in (the last one at or before it).
    pub fn marker_at(&self, beat: f64) -> Option<usize> {
        let n = self.markers.partition_point(|m| m.beat <= beat + 1e-6);
        n.checked_sub(1)
    }

    /// Start of the first marker after `beat`.
    pub fn next_marker(&self, beat: f64) -> Option<f64> {
        self.markers
            .iter()
            .map(|m| m.beat)
            .find(|b| *b > beat + 1e-6)
    }

    /// Start of the last marker before `beat`.
    pub fn previous_marker(&self, beat: f64) -> Option<f64> {
        self.markers
            .iter()
            .rev()
            .map(|m| m.beat)
            .find(|b| *b < beat - 1e-6)
    }

    /// Sorts the markers and drops invalid ones (negative or non-finite positions, a second
    /// marker on the same beat).
    pub fn tidy_markers(&mut self) {
        self.markers.retain(|m| m.beat.is_finite() && m.beat >= 0.0);
        self.markers.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        self.markers
            .dedup_by(|b, a| (a.beat - b.beat).abs() <= 1e-6);
    }

    /// The Tempo track as (beat, bpm, ramps to the next) points; the first is the start tempo.
    pub fn tempo_points(&self) -> Vec<TempoPoint> {
        std::iter::once(TempoPoint {
            beat: 0.0,
            bpm: self.tempo,
            ramp: self.tempo_ramp,
        })
        .chain(self.tempo_changes.iter().copied())
        .collect()
    }

    /// The tempo in effect at `beat`: a point's own tempo until the next one, or, on a tempo
    /// curve, the straight line from its tempo to the next point's.
    pub fn tempo_at(&self, beat: f64) -> f32 {
        let i = self.tempo_changes.partition_point(|t| t.beat <= beat);
        let (from, ramp) = match i.checked_sub(1) {
            Some(j) => (self.tempo_changes[j], self.tempo_changes[j].ramp),
            None => (
                TempoPoint {
                    beat: 0.0,
                    bpm: self.tempo,
                    ramp: self.tempo_ramp,
                },
                self.tempo_ramp,
            ),
        };
        match self.tempo_changes.get(i) {
            Some(next) if ramp && next.beat > from.beat => {
                let t = ((beat - from.beat) / (next.beat - from.beat)).clamp(0.0, 1.0) as f32;
                from.bpm + (next.bpm - from.bpm) * t
            }
            _ => from.bpm,
        }
    }

    /// Sets the tempo in effect at `beat`, as dragging the tempo in the control bar does in
    /// Logic: the change before it (or the start tempo) takes the new tempo; on a tempo curve
    /// that change moves by as much as the displayed tempo did.
    pub fn set_tempo_at(&mut self, beat: f64, bpm: f32) {
        let shown = self.tempo_at(beat);
        let bpm = bpm.clamp(MIN_BPM, MAX_BPM);
        let moved = |own: f32| (own + (bpm - shown)).clamp(MIN_BPM, MAX_BPM);
        match self.tempo_changes.iter_mut().rev().find(|t| t.beat <= beat) {
            Some(t) if t.ramp => t.bpm = moved(t.bpm),
            Some(t) => t.bpm = bpm,
            None if self.tempo_ramp => self.tempo = moved(self.tempo),
            None => self.tempo = bpm,
        }
    }

    /// Adds a tempo change at `beat` (replacing one already there). Returns its index. A change
    /// inside a tempo curve keeps the curve going.
    pub fn add_tempo_change(&mut self, beat: f64, bpm: f32) -> usize {
        let beat = beat.max(0.0);
        let bpm = bpm.clamp(MIN_BPM, MAX_BPM);
        if beat <= 0.0 {
            self.tempo = bpm;
            return usize::MAX;
        }
        self.tempo_changes.retain(|t| (t.beat - beat).abs() > 1e-6);
        let i = self.tempo_changes.partition_point(|t| t.beat < beat);
        // Inside a curve (a point before and another after it) the new point continues it.
        let ramp = i < self.tempo_changes.len()
            && match i.checked_sub(1) {
                Some(j) => self.tempo_changes[j].ramp,
                None => self.tempo_ramp,
            };
        self.tempo_changes.insert(i, TempoPoint { beat, bpm, ramp });
        i
    }

    /// Makes the tempo point `i` (0 is the start tempo) ramp to the next point, or hold. The
    /// last point has nothing to ramp to.
    pub fn set_tempo_ramp(&mut self, i: usize, ramp: bool) {
        if i >= self.tempo_changes.len() {
            // Nothing follows the last point: a flag there would only surprise the next point
            // added.
            return;
        }
        if i == 0 {
            self.tempo_ramp = ramp;
        } else {
            self.tempo_changes[i - 1].ramp = ramp;
        }
    }

    /// Sorts the tempo changes and drops invalid ones: at or before the start, duplicates of a
    /// beat (the last one wins) and non-finite values.
    pub fn tidy_tempo(&mut self) {
        self.tempo_changes
            .retain(|t| t.beat.is_finite() && t.beat > 1e-6 && t.bpm.is_finite());
        for t in &mut self.tempo_changes {
            t.bpm = t.bpm.clamp(MIN_BPM, MAX_BPM);
        }
        self.tempo_changes.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        let mut out: Vec<TempoPoint> = Vec::with_capacity(self.tempo_changes.len());
        for t in self.tempo_changes.drain(..) {
            match out.last_mut() {
                Some(last) if (last.beat - t.beat).abs() <= 1e-6 => *last = t,
                _ => out.push(t),
            }
        }
        self.tempo_changes = out;
        // The last point has nothing to ramp to.
        match self.tempo_changes.last_mut() {
            Some(last) => last.ramp = false,
            None => self.tempo_ramp = false,
        }
    }

    /// The tempo and signature as the engine's tempo map.
    pub fn tempo_map(&self) -> prowave_engine::TempoMap {
        use prowave_engine::{SignatureEvent, TempoCurve, TempoEvent};
        let curve = |ramp: bool| {
            if ramp {
                TempoCurve::Linear
            } else {
                TempoCurve::Step
            }
        };
        let tempos = self
            .tempo_points()
            .into_iter()
            .map(|t| TempoEvent {
                beat: t.beat,
                bpm: t.bpm,
                curve: curve(t.ramp),
            })
            .collect();
        let sigs = std::iter::once(SignatureEvent {
            bar: 0,
            num: self.sig.0,
            den: self.sig.1,
        })
        .chain(self.sig_changes.iter().map(|c| SignatureEvent {
            bar: c.bar - 1,
            num: c.num,
            den: c.den,
        }))
        .collect();
        prowave_engine::TempoMap::new(tempos, sigs)
    }
}
