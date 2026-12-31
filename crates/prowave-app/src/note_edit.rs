//! Pure note-editing operations for the Piano Roll (no UI): quantize, scale quantize,
//! marquee selection and hit testing. Kept separate so they can be unit tested.
use crate::model::Note;

/// Scale modes for Scale Quantize: name and semitone offsets from the root.
pub const MODES: [(&str, &[u8]); 7] = [
    ("Major", &[0, 2, 4, 5, 7, 9, 11]),
    ("Minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("Mixolydian", &[0, 2, 4, 5, 7, 9, 10]),
    ("Major Pentatonic", &[0, 2, 4, 7, 9]),
    ("Minor Pentatonic", &[0, 3, 5, 7, 10]),
    ("Chromatic", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
];

pub const ROOTS: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Time Quantize grid choices: label and length in beats.
pub const GRIDS: [(&str, f32); 8] = [
    ("1/4 Note", 1.0),
    ("1/8 Note", 0.5),
    ("1/8 Triplet", 1.0 / 3.0),
    ("1/16 Note", 0.25),
    ("1/16 Triplet", 1.0 / 6.0),
    ("1/32 Note", 0.125),
    ("1/32 Triplet", 1.0 / 12.0),
    ("1/64 Note", 0.0625),
];

/// Moves the start of every selected note towards the grid.
/// `strength` 0..=1 (1 = exactly on the grid). `swing` 0..=1 delays every second grid step by
/// up to a third of the step (ProWave's mapping of Logic's Swing percentage).
pub fn quantize(notes: &mut [Note], sel: &[usize], grid: f32, strength: f32, swing: f32) {
    if grid <= 0.0 {
        return;
    }
    let strength = strength.clamp(0.0, 1.0);
    let delay = swing.clamp(0.0, 1.0) * grid / 3.0;
    for &i in sel {
        let Some(n) = notes.get_mut(i) else { continue };
        let step = (n.start / grid).round();
        let mut target = step * grid;
        if (step as i64).rem_euclid(2) == 1 {
            target += delay;
        }
        n.start = (n.start + (target - n.start) * strength).max(0.0);
    }
}

/// Maximum region size produced by the repeat editor. Refuse an oversized expansion
/// atomically instead of hanging the UI or truncating selected notes.
const MAX_REPEAT_NOTES: usize = 250_000;

/// Split selected notes into repeated steps, preserving the original span, pitch and velocity.
/// The final repeat is shortened to end exactly at the original note's end. Duplicate or stale
/// selection indices are harmless; an empty selection or a no-op yields `Ok(None)`.
/// Returns the new selection if changed. A limit or invalid note leaves all original data intact.
pub fn repeat_notes(
    notes: &mut Vec<Note>,
    selected: &[usize],
    step: f32,
) -> Result<Option<Vec<usize>>, ()> {
    if !(step.is_finite() && step >= 1.0 / 64.0) {
        return Err(());
    }
    let mut selected = selected.to_vec();
    selected.sort_unstable();
    selected.dedup();
    selected.retain(|&i| i < notes.len());
    let mut counts = Vec::with_capacity(selected.len());
    let mut total = notes.len();
    for &i in &selected {
        let note = notes[i];
        if !(note.start.is_finite() && note.len.is_finite() && note.len > 0.0) {
            return Err(());
        }
        // Round near an exact multiple to avoid microscopic extra notes with triplet rates.
        let ratio = f64::from(note.len) / f64::from(step);
        let count = if (ratio - ratio.round()).abs() < 1e-5 {
            ratio.round()
        } else {
            ratio.ceil()
        }
        .max(1.0);
        if count > MAX_REPEAT_NOTES as f64 {
            return Err(());
        }
        let count = count as usize;
        total = total.checked_add(count - 1).ok_or(())?;
        counts.push(count);
    }
    if total == notes.len() {
        return Ok(None);
    }
    if total > MAX_REPEAT_NOTES {
        return Err(());
    }
    let mut output = Vec::with_capacity(total);
    let mut new_selection = Vec::new();
    let mut selected = selected.into_iter().zip(counts).peekable();
    for (i, &note) in notes.iter().enumerate() {
        let Some((_, count)) = selected.next_if(|(index, _)| *index == i) else {
            output.push(note);
            continue;
        };
        if count == 1 {
            new_selection.push(output.len());
            output.push(note);
            continue;
        }
        // Compute boundaries in f64; use the actual stored f32 positions to compute each
        // length, and refuse if the requested subdivision is no longer representable.
        let start = f64::from(note.start);
        let end = (start + f64::from(note.len)) as f32;
        for k in 0..count {
            let at = (start + f64::from(step) * k as f64) as f32;
            let next = if k + 1 == count {
                end
            } else {
                (start + f64::from(step) * (k + 1) as f64) as f32
            };
            let len = next - at;
            if !(len.is_finite() && len > 0.0) {
                return Err(());
            }
            new_selection.push(output.len());
            output.push(Note {
                start: at,
                len,
                ..note
            });
        }
    }
    *notes = output;
    Ok(Some(new_selection))
}

/// A painted MIDI cell uses the chosen time-quantize division and a pitch. A stroke visits
/// each crossed cell (including between mouse events), remembers visited cells and avoids
/// overlapping any note that was already present when the stroke began.
const MAX_BRUSH_CELLS: usize = 16_384;

pub(crate) struct BrushStroke {
    step: f64,
    region_len: f64,
    max_cell: i64,
    last: (i64, u8),
    visited: std::collections::HashSet<(i64, u8)>,
    occupied: Vec<Vec<(f64, f64)>>,
    limited: bool,
}

#[derive(Default)]
pub(crate) struct BrushResult {
    pub added: usize,
    pub pitch: Option<u8>,
    pub limited: bool,
}

impl BrushStroke {
    pub fn new(notes: &[Note], step: f32, region_len: f32, beat: f32, pitch: u8) -> Option<Self> {
        if !(step.is_finite()
            && (0.0625..=1.0).contains(&step)
            && region_len.is_finite()
            && (1.0 / 960.0..=1_000_000.0).contains(&region_len)
            && beat.is_finite()
            && beat >= 0.0
            && beat < region_len
            && pitch <= 127)
        {
            return None;
        }
        let step = f64::from(step);
        let region_len = f64::from(region_len);
        let max_cell = ((region_len / step).ceil() as i64 - 1).max(0);
        let last = (
            ((f64::from(beat) / step).floor() as i64).clamp(0, max_cell),
            pitch,
        );
        // Precompute merged intervals per pitch once. A large existing MIDI region is never
        // scanned again for every painted cell.
        let mut occupied = vec![Vec::<(f64, f64)>::new(); 128];
        for n in notes.iter().take(MAX_REPEAT_NOTES) {
            if n.pitch <= 127 && n.start.is_finite() && n.len.is_finite() && n.len > 0.0 {
                let a = f64::from(n.start);
                occupied[usize::from(n.pitch)].push((a, a + f64::from(n.len)));
            }
        }
        for intervals in &mut occupied {
            intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut merged: Vec<(f64, f64)> = Vec::with_capacity(intervals.len());
            for &(a, b) in intervals.iter() {
                if let Some(last) = merged.last_mut() {
                    if a <= last.1 {
                        last.1 = last.1.max(b);
                        continue;
                    }
                }
                merged.push((a, b));
            }
            *intervals = merged;
        }
        Some(Self {
            step,
            region_len,
            max_cell,
            last,
            visited: std::collections::HashSet::new(),
            occupied,
            limited: notes.len() >= MAX_REPEAT_NOTES,
        })
    }

    /// Paint to the next pointer cell; an event may skip many grid cells, so interpolate the
    /// whole segment, retaining a visited set across the stroke even when it doubles back.
    pub fn paint_to(
        &mut self,
        notes: &mut Vec<Note>,
        beat: f32,
        pitch: u8,
        velocity: u8,
    ) -> BrushResult {
        let mut result = BrushResult {
            limited: self.limited,
            ..BrushResult::default()
        };
        if self.limited || !beat.is_finite() || pitch > 127 {
            return result;
        }
        let target = (
            ((f64::from(beat) / self.step).floor() as i64).clamp(0, self.max_cell),
            pitch,
        );
        let (x0, y0) = self.last;
        let (dx, dy) = (target.0 - x0, i64::from(target.1) - i64::from(y0));
        let distance = dx.abs().max(dy.abs());
        // Bounded even when a malicious region or sudden pointer jump spans millions of cells.
        // Never skip cells to fake a complete stroke: stop and explicitly report the limit.
        let traversed = distance.min(MAX_BRUSH_CELLS as i64);
        for i in 0..=traversed {
            let t = if distance == 0 {
                0.0
            } else {
                i as f64 / distance as f64
            };
            let cell = (
                x0 + (dx as f64 * t).round() as i64,
                (i64::from(y0) + (dy as f64 * t).round() as i64) as u8,
            );
            if self.visited.contains(&cell) {
                continue;
            }
            if self.visited.len() >= MAX_BRUSH_CELLS || notes.len() >= MAX_REPEAT_NOTES {
                self.limited = true;
                break;
            }
            self.visited.insert(cell);
            let start = (cell.0 as f64 * self.step) as f32;
            let end = ((cell.0 + 1) as f64 * self.step).min(self.region_len) as f32;
            let len = end - start;
            if len < 1.0 / 960.0 {
                continue;
            }
            let intervals = &self.occupied[usize::from(cell.1)];
            let before_end = intervals.partition_point(|(a, _)| *a < f64::from(end) - 1e-6);
            if before_end > 0 && intervals[before_end - 1].1 > f64::from(start) + 1e-6 {
                continue;
            }
            notes.push(Note {
                start,
                len,
                pitch: cell.1,
                vel: velocity.clamp(1, 127),
            });
            result.added += 1;
            result.pitch = Some(cell.1);
        }
        if traversed < distance {
            self.limited = true;
        }
        self.last = target;
        result.limited = self.limited;
        result
    }
}

/// Chord groups used by Flam. Notes closer than a tenth of a millibeat count as simultaneous.
const FLAM_EPS: f32 = 1e-4;
fn flam_groups(notes: &[Note], selection: &[usize]) -> Vec<Vec<usize>> {
    let mut selected = selection.to_vec();
    selected.sort_unstable();
    selected.dedup();
    selected.retain(|&i| {
        notes.get(i).is_some_and(|n| {
            n.start.is_finite()
                && n.start >= 0.0
                && n.len.is_finite()
                && n.len > 0.0
                && n.pitch <= 127
        })
    });
    selected.sort_by(|&a, &b| notes[a].start.total_cmp(&notes[b].start));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in selected {
        if let Some(last) = groups.last_mut() {
            if (notes[i].start - notes[last[0]].start).abs() <= FLAM_EPS {
                last.push(i);
                continue;
            }
        }
        groups.push(vec![i]);
    }
    groups.retain(|g| {
        let mut pitches = [false; 128];
        g.len() >= 2
            && g.iter().all(|&i| {
                let pitch = usize::from(notes[i].pitch);
                let unique = !pitches[pitch];
                pitches[pitch] = true;
                unique
            })
    });
    groups
}

pub(crate) fn has_flam_chord(notes: &[Note], selected: &[usize]) -> bool {
    // Menu enablement is evaluated while drawing, so do not sort and allocate one vector per
    // note in a large selection just to determine whether there is a simultaneous chord.
    let mut by_time = std::collections::HashMap::<i64, (f32, u8)>::new();
    for &i in selected {
        let Some(n) = notes.get(i).filter(|n| {
            n.start.is_finite()
                && n.start >= 0.0
                && n.len.is_finite()
                && n.len > 0.0
                && n.pitch <= 127
        }) else {
            continue;
        };
        let bucket = (f64::from(n.start) / f64::from(FLAM_EPS)).floor() as i64;
        for k in [bucket.saturating_sub(1), bucket, bucket.saturating_add(1)] {
            if by_time.get(&k).is_some_and(|(start, pitch)| {
                *pitch != n.pitch && (*start - n.start).abs() <= FLAM_EPS
            }) {
                return true;
            }
        }
        by_time.entry(bucket).or_insert((n.start, n.pitch));
    }
    false
}

/// Stagger selected simultaneous notes in either pitch order. Preserve their lengths and
/// velocities. Reduce a chord's common spacing only when necessary to stay inside the region
/// or avoid hitting a later note of the same pitch; if there is no room, leave that chord alone.
pub(crate) fn flam_notes(
    notes: &mut [Note],
    selected: &[usize],
    spacing: f32,
    descending: bool,
    region_len: f32,
) -> usize {
    if !(spacing.is_finite()
        && (1.0 / 960.0..=0.25).contains(&spacing)
        && region_len.is_finite()
        && region_len > 0.0)
    {
        return 0;
    }
    let mut starts = vec![Vec::<f32>::new(); 128];
    for n in notes.iter() {
        if n.pitch <= 127 && n.start.is_finite() {
            starts[usize::from(n.pitch)].push(n.start);
        }
    }
    for v in &mut starts {
        v.sort_by(f32::total_cmp);
    }
    let mut changed = 0;
    for mut group in flam_groups(notes, selected) {
        group.sort_by_key(|&i| {
            if descending {
                127 - notes[i].pitch
            } else {
                notes[i].pitch
            }
        });
        let mut step = spacing;
        for (rank, &i) in group.iter().enumerate().skip(1) {
            let n = notes[i];
            let same = &starts[usize::from(n.pitch)];
            let after = same.partition_point(|b| *b <= n.start + FLAM_EPS);
            let bound = same
                .get(after)
                .copied()
                .unwrap_or(region_len)
                .min(region_len);
            step = step.min((bound - n.start - n.len).max(0.0) / rank as f32);
        }
        if step < 1.0 / 960.0 {
            continue;
        }
        for (rank, &i) in group.iter().enumerate().skip(1) {
            let n = &mut notes[i];
            let at = n.start + rank as f32 * step;
            if at != n.start {
                n.start = at;
                changed += 1;
            }
        }
    }
    changed
}

/// Nearest pitch inside the scale (ties resolve downwards).
pub fn scale_snap(pitch: u8, root: u8, offsets: &[u8]) -> u8 {
    if offsets.is_empty() {
        return pitch;
    }
    let in_scale = |p: i32| {
        let pc = (p - root as i32).rem_euclid(12) as u8;
        offsets.contains(&pc)
    };
    for d in 0..12i32 {
        for p in [pitch as i32 - d, pitch as i32 + d] {
            if (0..=127).contains(&p) && in_scale(p) {
                return p as u8;
            }
        }
    }
    pitch
}

pub fn scale_quantize(notes: &mut [Note], sel: &[usize], root: u8, offsets: &[u8]) {
    for &i in sel {
        if let Some(n) = notes.get_mut(i) {
            n.pitch = scale_snap(n.pitch, root, offsets);
        }
    }
}

/// Indices of notes that intersect the beat/pitch rectangle.
pub fn marquee(notes: &[Note], beat0: f32, beat1: f32, pitch0: u8, pitch1: u8) -> Vec<usize> {
    let (b0, b1) = (beat0.min(beat1), beat0.max(beat1));
    let (p0, p1) = (pitch0.min(pitch1), pitch0.max(pitch1));
    notes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.pitch >= p0 && n.pitch <= p1 && n.start < b1 && n.start + n.len > b0)
        .map(|(i, _)| i)
        .collect()
}

/// Move an entire selection by the same bounded displacement, preserving note spacing and
/// relative pitches even at the beginning of a region or the edges of MIDI's pitch range.
pub fn move_selection(
    notes: &mut [Note],
    original: &[(usize, f32, u8)],
    delta: f32,
    dp: i32,
) -> (i32, bool) {
    if original.is_empty() {
        return (0, false);
    }
    let first = original.iter().map(|n| n.1).fold(f32::INFINITY, f32::min);
    let low = original.iter().map(|n| i32::from(n.2)).min().unwrap_or(0);
    let high = original.iter().map(|n| i32::from(n.2)).max().unwrap_or(127);
    let delta = delta.max(-first);
    let dp = dp.clamp(-low, 127 - high);
    let mut changed = false;
    for &(i, start, pitch) in original {
        if let Some(note) = notes.get_mut(i) {
            let start = (start + delta).max(0.0);
            let pitch = (i32::from(pitch) + dp) as u8;
            changed |= note.start != start || note.pitch != pitch;
            note.start = start;
            note.pitch = pitch;
        }
    }
    (dp, changed)
}

/// Resize selected notes by one displacement. At the minimum note length the entire selection
/// stops shrinking, so relative lengths survive dragging away from the limit.
pub fn resize_selection(notes: &mut [Note], original: &[(usize, f32)], delta: f32) -> bool {
    if original.is_empty() {
        return false;
    }
    let shortest = original.iter().map(|n| n.1).fold(f32::INFINITY, f32::min);
    let delta = delta.max(0.0625 - shortest);
    let mut changed = false;
    for &(i, len) in original {
        if let Some(note) = notes.get_mut(i) {
            let len = (len + delta).max(0.0625);
            changed |= note.len != len;
            note.len = len;
        }
    }
    changed
}

/// Add the current marquee to the selection at the start of the drag; shrinking the
/// rectangle removes only its provisional additions, never the pre-existing selection.
pub fn additive_selection(base: &[usize], inside: Vec<usize>) -> Vec<usize> {
    let mut selected = base.to_vec();
    selected.extend(inside);
    selected.sort_unstable();
    selected.dedup();
    selected
}

/// Topmost note under (beat, pitch). The bool is true when the point is on the note's right
/// edge (within `edge` beats), which starts a resize instead of a move.
pub fn hit_note(notes: &[Note], beat: f32, pitch: u8, edge: f32) -> Option<(usize, bool)> {
    notes
        .iter()
        .enumerate()
        .rev()
        .find(|(_, n)| n.pitch == pitch && beat >= n.start && beat <= n.start + n.len)
        .map(|(i, n)| (i, beat >= n.start + n.len - edge.min(n.len * 0.5)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f32, pitch: u8) -> Note {
        Note {
            start,
            len: 0.5,
            pitch,
            vel: 90,
        }
    }

    #[test]
    fn brush_interpolates_missing_cells_avoids_existing_note_and_preserves_partial_end() {
        let mut notes = vec![Note {
            start: 0.5,
            len: 0.75,
            pitch: 60,
            vel: 77,
        }];
        let original = notes[0];
        let mut stroke = BrushStroke::new(&notes, 0.25, 2.1, 0.1, 60).unwrap();
        let outcome = stroke.paint_to(&mut notes, 2.09, 60, 90);
        assert_eq!(outcome.added, 6);
        assert!(!outcome.limited);
        assert_eq!(notes[0], original);
        assert_eq!(
            notes[1..].iter().map(|n| n.start).collect::<Vec<_>>(),
            vec![0.0, 0.25, 1.25, 1.5, 1.75, 2.0]
        );
        assert!((notes.last().unwrap().len - 0.1).abs() < 1e-6);
        assert!(notes[1..]
            .iter()
            .all(|n| n.vel == 90 && n.pitch == 60 && n.start + n.len <= 2.1 + 1e-6));
        assert_eq!(
            stroke.paint_to(&mut notes, 0.1, 60, 90).added,
            0,
            "backtracking a stroke does not duplicate cells"
        );
        let more = stroke.paint_to(&mut notes, 0.1, 63, 90);
        assert_eq!(more.added, 3, "vertical stroke paints intervening pitches");
        assert!(notes.iter().any(|n| n.pitch == 62));
        assert!(BrushStroke::new(&notes, 0.25, 2.1, -0.1, 60).is_none());
        let mut another = BrushStroke::new(&notes, 0.25, 2.1, 0.1, 60).unwrap();
        assert_eq!(
            another.paint_to(&mut notes, 2.09, 60, 90).added,
            0,
            "a new stroke still respects old note intervals"
        );
    }

    #[test]
    fn brush_hostile_jump_is_bounded_and_reports_limit() {
        let mut notes = Vec::new();
        let mut stroke = BrushStroke::new(&notes, 0.0625, 1_000_000.0, 0.0, 60).unwrap();
        let outcome = stroke.paint_to(&mut notes, 999_999.0, 60, 100);
        assert!(outcome.limited);
        assert!(notes.len() <= MAX_BRUSH_CELLS);
        assert_eq!(stroke.paint_to(&mut notes, 0.0, 60, 100).added, 0);
        assert!(brush_invalid_step(&notes));
    }

    fn brush_invalid_step(notes: &[Note]) -> bool {
        BrushStroke::new(notes, f32::NAN, 4.0, 0.0, 60).is_none()
    }

    #[test]
    fn flam_staggers_chord_in_pitch_order_and_preserves_unselected_notes() {
        let mut notes = vec![note(0.5, 67), note(0.5, 60), note(0.5, 64), note(1.5, 72)];
        notes[0].vel = 40;
        notes[1].vel = 100;
        notes[2].vel = 55;
        let before = notes.clone();
        assert!(has_flam_chord(&notes, &[2, 0, 1]));
        assert!(!has_flam_chord(&notes, &[0, 3]));
        assert_eq!(
            flam_notes(&mut notes, &[2, 0, 1, 1, 999], 0.125, false, 4.0),
            2
        );
        assert_eq!(
            notes.iter().map(|n| n.start).collect::<Vec<_>>(),
            vec![0.75, 0.5, 0.625, 1.5]
        );
        for (n, b) in notes.iter().zip(&before) {
            assert_eq!((n.pitch, n.vel, n.len), (b.pitch, b.vel, b.len));
        }
        assert_eq!(notes[3], before[3]);
        let mut notes = before.clone();
        assert_eq!(flam_notes(&mut notes, &[0, 1, 2], 0.125, true, 4.0), 2);
        assert_eq!(
            notes.iter().map(|n| n.start).collect::<Vec<_>>(),
            vec![0.5, 0.75, 0.625, 1.5]
        );
    }

    #[test]
    fn flam_compresses_spacing_to_avoid_crossing_region_or_same_pitch_note() {
        let mut notes = vec![
            Note {
                start: 1.0,
                len: 0.5,
                pitch: 60,
                vel: 90,
            },
            Note {
                start: 1.0,
                len: 0.5,
                pitch: 64,
                vel: 90,
            },
            note(1.55, 64),
        ];
        assert_eq!(flam_notes(&mut notes, &[0, 1], 0.25, false, 2.0), 1);
        assert!(notes[1].start + notes[1].len <= notes[2].start + 1e-6);
        assert!((notes[1].start - 1.05).abs() < 1e-6);
        let mut notes = vec![note(3.5, 60), note(3.5, 65)];
        let before = notes.clone();
        assert_eq!(flam_notes(&mut notes, &[0, 1], 0.125, false, 4.0), 0);
        assert_eq!(notes, before);
    }

    #[test]
    fn note_repeat_preserves_span_velocity_pitch_and_unselected_notes() {
        let mut notes = vec![note(1.0, 60), note(2.0, 64), note(3.0, 67)];
        notes[0].len = 0.625;
        notes[0].vel = 42;
        notes[2].len = 0.125;
        let original = notes.clone();
        let selection = repeat_notes(&mut notes, &[2, 0, 2, 500], 0.25)
            .unwrap()
            .unwrap();
        assert_eq!(selection, vec![0, 1, 2, 4]);
        assert_eq!(
            notes[0..3]
                .iter()
                .map(|n| (n.start, n.len))
                .collect::<Vec<_>>(),
            vec![(1.0, 0.25), (1.25, 0.25), (1.5, 0.125)]
        );
        assert!(notes[0..3].iter().all(|n| n.pitch == 60 && n.vel == 42));
        assert_eq!(notes[3], original[1]);
        assert_eq!(notes[4], original[2]);
    }

    #[test]
    fn repeat_triplets_does_not_create_spurious_extra_note() {
        let mut notes = vec![Note {
            len: 1.0,
            ..note(1.0, 64)
        }];
        assert_eq!(
            repeat_notes(&mut notes, &[0], 1.0 / 3.0).unwrap().unwrap(),
            vec![0, 1, 2]
        );
        assert_eq!(notes.len(), 3);
        assert!((notes[2].start + notes[2].len - 2.0).abs() < 1e-6);
    }

    #[test]
    fn excess_or_invalid_repeat_is_atomic_and_short_notes_are_noop() {
        let mut notes = vec![note(1.0, 60)];
        let before = notes.clone();
        assert_eq!(repeat_notes(&mut notes, &[0], 1.0), Ok(None));
        assert_eq!(repeat_notes(&mut notes, &[], 0.125), Ok(None));
        assert_eq!(repeat_notes(&mut notes, &[0], 0.0), Err(()));
        assert_eq!(notes, before);
        notes[0].len = 100000.0;
        let before = notes.clone();
        assert_eq!(repeat_notes(&mut notes, &[0], 0.0625), Err(()));
        assert_eq!(notes, before);
    }

    #[test]
    fn quantize_full_strength_snaps_to_grid() {
        let mut notes = vec![note(0.9, 60), note(1.3, 62)];
        quantize(&mut notes, &[0, 1], 0.5, 1.0, 0.0);
        assert!((notes[0].start - 1.0).abs() < 1e-6);
        assert!((notes[1].start - 1.5).abs() < 1e-6);
    }

    #[test]
    fn quantize_half_strength_moves_halfway_and_only_selected() {
        let mut notes = vec![note(0.9, 60), note(0.9, 62)];
        quantize(&mut notes, &[0], 1.0, 0.5, 0.0);
        assert!((notes[0].start - 0.95).abs() < 1e-6);
        assert!((notes[1].start - 0.9).abs() < 1e-6);
    }

    #[test]
    fn swing_delays_odd_steps_only() {
        let mut notes = vec![note(0.0, 60), note(0.5, 60), note(1.0, 60), note(1.5, 60)];
        quantize(&mut notes, &[0, 1, 2, 3], 0.5, 1.0, 1.0);
        let d = 0.5 / 3.0;
        let want = [0.0, 0.5 + d, 1.0, 1.5 + d];
        for (n, w) in notes.iter().zip(want) {
            assert!((n.start - w).abs() < 1e-5, "{} vs {w}", n.start);
        }
    }

    #[test]
    fn scale_snap_c_major() {
        let major = MODES[0].1;
        assert_eq!(scale_snap(61, 0, major), 60); // C# -> C (tie goes down)
        assert_eq!(scale_snap(63, 0, major), 62); // D# -> D
        assert_eq!(scale_snap(64, 0, major), 64); // E stays
        assert_eq!(scale_snap(70, 0, major), 69); // A# -> A
                                                  // Other roots: D major contains F# but not F.
        assert_eq!(scale_snap(65, 2, major), 64); // F -> E
        assert_eq!(scale_snap(66, 2, major), 66);
    }

    #[test]
    fn scale_quantize_changes_only_selected() {
        let mut notes = vec![note(0.0, 61), note(1.0, 61)];
        scale_quantize(&mut notes, &[1], 0, MODES[0].1);
        assert_eq!((notes[0].pitch, notes[1].pitch), (61, 60));
    }

    #[test]
    fn marquee_picks_intersecting_notes() {
        let notes = vec![note(0.0, 60), note(2.0, 64), note(2.0, 72)];
        assert_eq!(marquee(&notes, 1.9, 3.0, 62, 66), vec![1]);
        assert_eq!(marquee(&notes, 3.0, 1.9, 66, 62), vec![1]);
        assert!(marquee(&notes, 5.0, 6.0, 0, 127).is_empty());
    }

    #[test]
    fn move_preserves_chord_and_rhythm_at_both_boundaries() {
        let mut notes = vec![note(0.25, 2), note(1.0, 7)];
        let orig = vec![(0, 0.25, 2), (1, 1.0, 7)];
        let (dp, changed) = move_selection(&mut notes, &orig, -3.0, -12);
        assert!(changed);
        assert_eq!(dp, -2);
        assert_eq!((notes[0].start, notes[1].start), (0.0, 0.75));
        assert_eq!((notes[0].pitch, notes[1].pitch), (0, 5));
        move_selection(&mut notes, &orig, 0.0, 127);
        assert_eq!((notes[0].pitch, notes[1].pitch), (122, 127));
        // A stale gesture index can occur if a note is deleted while the mouse is held.
        notes.pop();
        assert_eq!(move_selection(&mut notes, &orig, 0.0, 0).0, 0);
    }

    #[test]
    fn resizing_group_reaches_minimum_without_flattening_lengths() {
        let mut notes = vec![note(0.0, 60), note(0.0, 64)];
        notes[1].len = 1.5;
        let orig = vec![(0, 0.5), (1, 1.5)];
        assert!(resize_selection(&mut notes, &orig, -2.0));
        assert_eq!((notes[0].len, notes[1].len), (0.0625, 1.0625));
        assert!(resize_selection(&mut notes, &orig, 0.0));
        assert_eq!((notes[0].len, notes[1].len), (0.5, 1.5));
    }

    #[test]
    fn additive_marquee_keeps_original_selection_and_recomputes_new_notes() {
        let base = vec![1, 3];
        assert_eq!(additive_selection(&base, vec![2, 3, 4]), vec![1, 2, 3, 4]);
        assert_eq!(additive_selection(&base, vec![2]), vec![1, 2, 3]);
        assert_eq!(additive_selection(&base, vec![]), base);
    }

    #[test]
    fn hit_note_detects_body_and_right_edge() {
        let notes = vec![Note {
            start: 1.0,
            len: 2.0,
            pitch: 60,
            vel: 100,
        }];
        assert_eq!(hit_note(&notes, 1.5, 60, 0.2), Some((0, false)));
        assert_eq!(hit_note(&notes, 2.9, 60, 0.2), Some((0, true)));
        assert_eq!(hit_note(&notes, 1.5, 61, 0.2), None);
        assert_eq!(hit_note(&notes, 3.5, 60, 0.2), None);
    }
}
