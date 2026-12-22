//! Flex Pitch's settings for one note (Logic: Pitch Drift, Vibrato, Formant Shift and Gain on
//! top of the pitch move), made by pitch-synchronous overlap-add (TD-PSOLA): grains of two
//! periods of the voice are placed closer together or further apart, which moves the pitch
//! while the formants stay where they are, and reading each grain faster or slower moves the
//! formants alone. It is for one voice at a time, as Flex Pitch is.
use crate::flex::{self, PitchShift, MAX_POINTS};

/// What is done to the note from `start` to `end` (seconds of the sound the region plays).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteShape {
    pub start: f64,
    pub end: f64,
    /// How much of the note's slow drift is kept: 1 as sung, 0 held steady.
    pub drift: f32,
    /// Semitones added at the start of the note, fading out over its first third.
    pub drift_in: f32,
    /// Semitones added at the end of the note, fading in over its last third.
    pub drift_out: f32,
    /// The depth of the vibrato: 1 as sung, 0 none, 2 twice as deep.
    pub vibrato: f32,
    /// Semitones the formants are moved by.
    pub formant: f32,
    /// The note's level in dB.
    pub gain_db: f32,
}

impl NoteShape {
    /// A note left as it was sung.
    pub fn new(start: f64, end: f64) -> Self {
        Self {
            start,
            end,
            drift: 1.0,
            drift_in: 0.0,
            drift_out: 0.0,
            vibrato: 1.0,
            formant: 0.0,
            gain_db: 0.0,
        }
    }

    /// The settings inside their ranges (values from files are untrusted).
    pub fn clamped(self) -> Self {
        let c = |x: f32, lo: f32, hi: f32, or: f32| {
            if x.is_finite() {
                x.clamp(lo, hi)
            } else {
                or
            }
        };
        Self {
            start: self.start,
            end: self.end,
            drift: c(self.drift, 0.0, 2.0, 1.0),
            drift_in: c(self.drift_in, -6.0, 6.0, 0.0),
            drift_out: c(self.drift_out, -6.0, 6.0, 0.0),
            vibrato: c(self.vibrato, 0.0, 4.0, 1.0),
            formant: c(self.formant, -12.0, 12.0, 0.0),
            gain_db: c(self.gain_db, -60.0, 24.0, 0.0),
        }
    }

    /// Whether the pitch or the formants change over the note, which needs it made again.
    pub fn needs_resynthesis(&self) -> bool {
        (self.drift - 1.0).abs() > 0.001
            || self.drift_in.abs() > 0.001
            || self.drift_out.abs() > 0.001
            || (self.vibrato - 1.0).abs() > 0.001
            || self.formant.abs() > 0.001
    }

    /// Whether the note is left as it was.
    pub fn is_plain(&self) -> bool {
        !self.needs_resynthesis() && self.gain_db.abs() <= 0.001
    }

    /// Whether this is about the note from `start` to `end`.
    pub fn is_of(&self, start: f64, end: f64) -> bool {
        (self.start - start).abs() < 1e-6 && (self.end - end).abs() < 1e-6
    }
}

/// The recording with its notes moved and shaped: `moves` in pitch and `shapes` in everything
/// else, the same length as before. Moves of notes that have no shape are made by Tideway
/// (see [`crate::flex::shift_pitch_keeping`]).
pub fn render_pitch(
    input: &[f32],
    sample_rate: u32,
    moves: &[PitchShift],
    shapes: &[NoteShape],
    keep_formants: bool,
) -> Vec<f32> {
    let shapes: Vec<NoteShape> = shapes
        .iter()
        .take(MAX_POINTS)
        .filter(|s| s.start.is_finite() && s.end.is_finite() && s.end > s.start)
        .map(|s| s.clamped())
        .collect();
    let resynthesized = |m: &PitchShift| {
        shapes
            .iter()
            .any(|s| s.needs_resynthesis() && s.is_of(m.start, m.end))
    };
    let plain: Vec<PitchShift> = moves
        .iter()
        .copied()
        .filter(|m| !resynthesized(m))
        .collect();
    let mut out = flex::shift_pitch_keeping(input, sample_rate, &plain, keep_formants);
    let sr = f64::from(sample_rate.max(1));
    let frames = input.len() / 2;
    let span = |s: &NoteShape| {
        let a = ((s.start.max(0.0) * sr) as usize).min(frames);
        let b = ((s.end.max(0.0) * sr) as usize).min(frames);
        (a, b.max(a))
    };
    // However many notes a file claims, the work stays a few times the recording's length.
    let mut budget = 3 * frames + (30.0 * sr) as usize;
    for s in shapes.iter().filter(|s| s.needs_resynthesis()) {
        let (a, b) = span(s);
        if b - a > budget {
            break;
        }
        budget -= b - a;
        let semitones = moves
            .iter()
            .find(|m| s.is_of(m.start, m.end))
            .map_or(0.0, |m| m.semitones);
        if semitones.is_finite() {
            resynthesize(&mut out, input, sample_rate, (a, b), s, semitones);
        }
    }
    let fade = (0.005 * sr) as usize;
    for s in shapes.iter().filter(|s| s.gain_db.abs() > 0.001) {
        let (a, b) = span(s);
        if b - a > budget {
            break;
        }
        budget -= b - a;
        let gain = 10f32.powf(s.gain_db / 20.0);
        for j in 0..b - a {
            let g = 1.0 + (gain - 1.0) * edge(j, b - a, fade);
            if let Some(f) = out.get_mut(2 * (a + j)..2 * (a + j) + 2) {
                f[0] *= g;
                f[1] *= g;
            }
        }
    }
    out
}

/// 1 inside a stretch of `len` frames, fading over `fade` frames at each end.
fn edge(j: usize, len: usize, fade: usize) -> f32 {
    ((j + 1).min(len - j) as f32 / fade.max(1) as f32).min(1.0)
}

/// The pitch of a note over time and what is to be done to it.
struct Contour {
    /// MIDI note number every 10 ms from `from` frames of the piece.
    midi: Vec<f32>,
    /// Semitones to move by, at the same times.
    shift: Vec<f32>,
}

/// Where in the piece (frames) value `k` of a pitch track is about.
fn frame_of(k: usize, sr: f64) -> f64 {
    (k as f64 / flex::PITCH_RATE + 0.015) * sr
}

fn lerp_at(values: &[f32], pos: f64, sr: f64) -> f32 {
    let k = ((pos / sr - 0.015) * flex::PITCH_RATE).max(0.0);
    let i = (k.floor() as usize).min(values.len().saturating_sub(1));
    let f = (k - i as f64).clamp(0.0, 1.0) as f32;
    let a = values.get(i).copied().unwrap_or(0.0);
    let b = values.get(i + 1).copied().unwrap_or(a);
    a + (b - a) * f
}

/// The note from `note.0` to `note.1` (frames of the piece) as sung, and the moves that give
/// it the shape asked for. `None` when the piece has no clear pitch.
fn contour(
    mono: &[f32],
    sr: u32,
    note: (usize, usize),
    s: &NoteShape,
    move_by: f32,
) -> Option<Contour> {
    let rate = f64::from(sr.max(1));
    let found = flex::pitch_track(mono, sr);
    let mut last = found.iter().find_map(|x| *x).map(flex::hz_to_midi)?;
    let midi: Vec<f32> = found
        .iter()
        .map(|x| {
            if let Some(hz) = x {
                last = flex::hz_to_midi(*hz);
            }
            last
        })
        .collect();
    let inside: Vec<usize> = (0..midi.len())
        .filter(|k| {
            let at = frame_of(*k, rate);
            at >= note.0 as f64 && at < note.1 as f64
        })
        .collect();
    let (first, end) = (*inside.first()?, *inside.last()? + 1);
    let mut sorted = midi[first..end].to_vec();
    sorted.sort_by(f32::total_cmp);
    let centre = sorted[sorted.len() / 2];
    // The slow drift: the average over 200 ms, one cycle of a usual vibrato.
    let half = (0.1 * flex::PITCH_RATE) as usize;
    let drift: Vec<f32> = (first..end)
        .map(|k| {
            let reach = half.min(k - first).min(end - 1 - k).max(half / 3);
            let (a, b) = (k.saturating_sub(reach).max(first), (k + reach).min(end));
            midi[a..b.max(a + 1)].iter().sum::<f32>() / (b.max(a + 1) - a) as f32 - centre
        })
        .collect();
    let len = (end - first) as f32;
    let third = (len / 3.0).max(1.0);
    let shift = (0..midi.len())
        .map(|k| {
            let i = k.clamp(first, end - 1) - first;
            let vibrato = midi[first + i] - centre - drift[i];
            let in_ramp = (1.0 - i as f32 / third).max(0.0);
            let out_ramp = (1.0 - (len - 1.0 - i as f32) / third).max(0.0);
            move_by
                + drift[i] * (s.drift - 1.0)
                + vibrato * (s.vibrato - 1.0)
                + s.drift_in * in_ramp
                + s.drift_out * out_ramp
        })
        .collect();
    Some(Contour { midi, shift })
}

/// The pitch periods of the piece from `from` to `to`: one mark in each, at the same place of
/// the wave as the one before it.
fn pitch_marks(mono: &[f32], c: &Contour, sr: f64, from: usize, to: usize) -> Vec<usize> {
    let period = |at: usize| {
        let midi = lerp_at(&c.midi, at as f64, sr);
        let hz = 440.0 * 2f32.powf((midi - 69.0) / 12.0);
        ((sr / f64::from(hz.clamp(40.0, 2000.0))) as usize).max(8)
    };
    let get = |i: isize| {
        usize::try_from(i)
            .ok()
            .and_then(|i| mono.get(i))
            .copied()
            .unwrap_or(0.0)
    };
    let first = (from..(from + period(from)).min(mono.len()))
        .max_by(|a, b| mono[*a].total_cmp(&mono[*b]))
        .unwrap_or(from);
    let mut marks = vec![first];
    let mut at = first;
    while at < to && marks.len() < mono.len() {
        let p = period(at);
        let guess = at + p;
        let (reach, half) = ((p / 5) as isize, (p / 2) as isize);
        let mut best = (f32::NEG_INFINITY, 0isize);
        for d in -reach..=reach {
            let (mut dot, mut a, mut b) = (0.0f32, 0.0f32, 0.0f32);
            let mut i = -half;
            while i < half {
                let x = get(at as isize + i);
                let y = get(guess as isize + d + i);
                dot += x * y;
                a += x * x;
                b += y * y;
                i += 2;
            }
            let score = dot / (a * b).sqrt().max(1e-12);
            if score > best.0 {
                best = (score, d);
            }
        }
        at = (guess as isize + best.1).max(at as isize + 4) as usize;
        marks.push(at);
    }
    marks
}

/// Makes the note from frame `note.0` to `note.1` again into `out`.
fn resynthesize(
    out: &mut [f32],
    input: &[f32],
    sample_rate: u32,
    note: (usize, usize),
    shape: &NoteShape,
    move_by: f32,
) {
    let sr = f64::from(sample_rate.max(1));
    let frames = input.len() / 2;
    let (a, b) = note;
    if b <= a + 64 {
        return;
    }
    let pad = (0.05 * sr) as usize;
    let (pa, pb) = (a.saturating_sub(pad), (b + pad).min(frames));
    let mono: Vec<f32> = input[2 * pa..2 * pb]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[l, r]| {
            let m = (l + r) * 0.5;
            if m.is_finite() {
                m
            } else {
                0.0
            }
        })
        .collect();
    let (from, to) = (a - pa, b - pa);
    let Some(c) = contour(&mono, sample_rate, (from, to), shape, move_by) else {
        return;
    };
    let marks = pitch_marks(&mono, &c, sr, from, to);
    if marks.len() < 2 {
        return;
    }
    let len = b - a;
    let mut sum = vec![0.0f32; len * 2];
    let mut weight = vec![0.0f32; len];
    let read = 2f64.powf(f64::from(shape.formant) / 12.0);
    let period_of = |i: usize| {
        let j = i.min(marks.len() - 2);
        (marks[j + 1] - marks[j]).max(4) as f64
    };
    // One period early, so the start of the note has grains on both sides.
    let mut at = marks[0] as f64 - period_of(0);
    let mut i = 0usize;
    while at < (to + marks.len()) as f64 && at < to as f64 + period_of(marks.len()) {
        while i + 1 < marks.len()
            && (marks[i + 1] as f64 - at).abs() <= (marks[i] as f64 - at).abs()
        {
            i += 1;
        }
        let p = period_of(i);
        let ratio = 2f64
            .powf(f64::from(lerp_at(&c.shift, at, sr)) / 12.0)
            .clamp(0.25, 4.0);
        let half = p as isize;
        for n in -half..half {
            let dest = at.round() as isize + n - from as isize;
            let Some(dest) = usize::try_from(dest).ok().filter(|d| *d < len) else {
                continue;
            };
            let w = 0.5 + 0.5 * (std::f64::consts::PI * n as f64 / p).cos() as f32;
            let pos = (pa + marks[i]) as f64 + n as f64 * read;
            let (l, r) = flex::frame_lerp(input, pos);
            sum[2 * dest] += l * w;
            sum[2 * dest + 1] += r * w;
            weight[dest] += w;
        }
        at += (p / ratio).max(2.0);
    }
    let fade = (0.005 * sr) as usize;
    for j in 0..len {
        let g = edge(j, len, fade);
        let norm = weight[j].max(0.5);
        if let Some(f) = out.get_mut(2 * (a + j)..2 * (a + j) + 2) {
            f[0] = f[0] * (1.0 - g) + sum[2 * j] / norm * g;
            f[1] = f[1] * (1.0 - g) + sum[2 * j + 1] / norm * g;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "flex_shape_tests.rs"]
mod tests;
