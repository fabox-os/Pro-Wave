//! The order a pattern's rows play their steps in, and the notes that makes.
use super::{Direction, PatternParams, PatternRow, Rng, MAX_PATTERN_NOTES, MAX_REPEAT, MAX_STEPS};
use crate::model::Note;

/// Which of `n` steps plays at each of the first `len` times.
fn sequence(direction: Direction, n: usize, seed: u32, len: usize) -> Vec<usize> {
    let n = n.max(1);
    let random = |k: usize| Rng::new(seed ^ (k as u32).wrapping_mul(0x9e37_79b1)).next() as usize;
    match direction {
        Direction::Forward => (0..len).map(|k| k % n).collect(),
        Direction::Backward => (0..len).map(|k| n - 1 - k % n).collect(),
        Direction::PingPong => {
            let period = (2 * n).saturating_sub(2).max(1);
            (0..len)
                .map(|k| k % period)
                .map(|m| if m < n { m } else { period - m })
                .collect()
        }
        Direction::Pendulum => (0..len)
            .map(|k| k % (2 * n))
            .map(|m| if m < n { m } else { 2 * n - 1 - m })
            .collect(),
        Direction::Random => (0..len).map(|k| random(k) % n).collect(),
        Direction::Shuffle => {
            let mut out = Vec::with_capacity(len + n);
            let mut pass = 0usize;
            while out.len() < len {
                let mut steps: Vec<usize> = (0..n).collect();
                for i in (1..n).rev() {
                    steps.swap(i, random(pass * n + i) % (i + 1));
                }
                out.extend(steps);
                pass += 1;
            }
            out.truncate(len);
            out
        }
        Direction::Wander => {
            let mut at = 0usize;
            (0..len)
                .map(|k| {
                    if k > 0 && n > 1 {
                        let up = at == 0 || (at < n - 1 && random(k) & 1 == 1);
                        at = if up { at + 1 } else { at - 1 };
                    }
                    at
                })
                .collect()
        }
    }
}

impl PatternParams {
    /// The step that plays as the `k`-th one (counting from the start of the region) in a row
    /// with no settings of its own.
    pub fn index_at(&self, k: usize) -> usize {
        let steps = self.steps.clamp(1, MAX_STEPS);
        sequence(self.direction, steps, self.seed, k + 1)[k]
    }

    /// The step playing at `beat` (quarter notes from the region's start).
    pub fn step_at(&self, beat: f64) -> usize {
        self.index_at((beat.max(0.0) / self.rate.beats()) as usize)
    }

    /// The step of `row` playing at `beat`, or `None` when its loop holds only skipped steps.
    pub fn row_step_at(&self, row: &PatternRow, beat: f64) -> Option<usize> {
        let cycle = self.cycle(row);
        let rate = row.opts.rate.unwrap_or(self.rate);
        let k = (beat.max(0.0) / rate.beats()) as usize;
        (!cycle.is_empty()).then(|| {
            let direction = row.opts.direction.unwrap_or(self.direction);
            let at = sequence(direction, cycle.len(), self.seed, k + 1)[k];
            cycle[(at + row.opts.offset) % cycle.len()]
        })
    }

    /// The steps a row goes round: its loop without the skipped steps.
    fn cycle(&self, row: &PatternRow) -> Vec<usize> {
        row.opts
            .loop_range(self.steps)
            .filter(|&k| !row.opts.skipped(k))
            .collect()
    }

    /// Whether row `row` sounds: not muted, and soloed if any row is.
    pub fn row_sounds(&self, row: &PatternRow) -> bool {
        !row.opts.mute && (row.opts.solo || !self.rows.iter().any(|r| r.opts.solo))
    }

    /// The notes of the pattern looped over `len_beats` quarter notes.
    pub fn notes(&self, len_beats: f64) -> Vec<Note> {
        let mut out = Vec::new();
        for (ri, row) in self.rows.iter().enumerate() {
            if self.row_sounds(row) && row.steps.iter().any(|&v| v > 0) {
                self.row_notes(ri, row, len_beats, &mut out);
            }
        }
        out.sort_by(|a, b| a.start.total_cmp(&b.start));
        out.truncate(MAX_PATTERN_NOTES);
        out
    }

    fn row_notes(&self, ri: usize, row: &PatternRow, len_beats: f64, out: &mut Vec<Note>) {
        let cycle = self.cycle(row);
        if cycle.is_empty() {
            return;
        }
        let step_len = row.opts.rate.unwrap_or(self.rate).beats();
        let swing = self.swing.clamp(0.0, 0.5) as f64;
        let count = ((len_beats.max(0.0) / step_len).ceil() as usize).min(MAX_PATTERN_NOTES);
        let direction = row.opts.direction.unwrap_or(self.direction);
        // A held note may look a few steps past the end.
        let order = sequence(direction, cycle.len(), self.seed, count + 2 * MAX_STEPS);
        let index = |k: usize| cycle[(order[k] + row.opts.offset) % cycle.len()];
        let on = |i: usize| row.steps.get(i).copied().unwrap_or(0) > 0;
        let tied = |i: usize| row.tie.get(i).copied().unwrap_or(false);
        let mut made = 0usize;
        for k in 0..count {
            let delay = if k % 2 == 1 { swing * step_len } else { 0.0 };
            let start = k as f64 * step_len + delay;
            if start >= len_beats - 1e-9 || made >= MAX_PATTERN_NOTES {
                // Later steps start later still.
                break;
            }
            let at = index(k);
            let vel = row.steps.get(at).copied().unwrap_or(0);
            // A tied step carries on the note before it.
            if vel == 0 || (tied(at) && k > 0 && on(index(k - 1))) {
                continue;
            }
            let seed = self.seed
                ^ (k as u32).wrapping_mul(0x85eb_ca6b)
                ^ (ri as u32 + 1).wrapping_mul(0xc2b2_ae35);
            let chance = row.chance.get(at).copied().unwrap_or(100).min(100) as f32 / 100.0;
            if chance < 1.0 && Rng::new(seed).unit() >= chance {
                continue;
            }
            // The steps after it that are tied on make the note longer.
            let mut held = 1usize;
            while held < 2 * MAX_STEPS {
                let next = index(k + held);
                if on(next) && tied(next) && start + (held as f64) * step_len < len_beats {
                    held += 1;
                } else {
                    break;
                }
            }
            let repeats = if held > 1 {
                1
            } else {
                row.repeat
                    .get(at)
                    .copied()
                    .unwrap_or(1)
                    .clamp(1, MAX_REPEAT) as usize
            };
            let gate = match row.opts.gate_at(at) {
                0 => self.gate.clamp(0.05, 1.0),
                percent => f32::from(percent.clamp(5, 100)) / 100.0,
            };
            let gate = (f64::from(gate) * step_len).max(1.0 / 64.0);
            let pitch = i32::from(row.pitch)
                + i32::from(row.opts.note_at(at))
                + 12 * i32::from(row.opts.octave_at(at));
            let each = step_len / repeats as f64;
            for r in 0..repeats {
                let at_beat = start + r as f64 * each;
                if at_beat >= len_beats - 1e-9 {
                    break;
                }
                let len = if held > 1 {
                    (held as f64 - 1.0) * step_len + gate
                } else {
                    (gate / repeats as f64).max(1.0 / 64.0)
                };
                let fade = 1.0 - 0.08 * r as f32;
                out.push(Note {
                    start: at_beat as f32,
                    len: len.min(len_beats - at_beat) as f32,
                    pitch: pitch.clamp(0, 127) as u8,
                    vel: ((vel as f32 * fade).round() as u8).clamp(1, 127),
                    ..Default::default()
                });
                made += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_direction_stays_on_the_steps_and_shuffle_plays_each_once_a_pass() {
        for d in Direction::ALL {
            for n in [1, 2, 7] {
                let order = sequence(d, n, 3, 50);
                assert_eq!(order.len(), 50);
                assert!(order.iter().all(|&i| i < n), "{d:?} {n}: {order:?}");
            }
        }
        for pass in sequence(Direction::Shuffle, 8, 5, 80).chunks(8) {
            let mut sorted = pass.to_vec();
            sorted.sort_unstable();
            assert_eq!(sorted, (0..8).collect::<Vec<_>>());
        }
        assert_eq!(
            sequence(Direction::Pendulum, 3, 1, 7),
            [0, 1, 2, 2, 1, 0, 0]
        );
        assert_eq!(
            sequence(Direction::PingPong, 3, 1, 7),
            [0, 1, 2, 1, 0, 1, 2]
        );
        let walk = sequence(Direction::Wander, 6, 9, 60);
        assert!(
            walk.windows(2).all(|w| w[0].abs_diff(w[1]) == 1),
            "{walk:?}"
        );
    }

    #[test]
    fn a_rows_own_settings_shape_its_notes() {
        let mut p = PatternParams::melodic();
        p.rows.truncate(2);
        p.steps = 4;
        p.rows[0].steps[0] = 90;
        p.rows[0].steps[1] = 90;
        p.rows[1].steps[0] = 90;
        let base = p.notes(1.0);
        assert_eq!(base.len(), 3);

        p.rows[1].opts.mute = true;
        assert_eq!(p.notes(1.0).len(), 2);
        p.rows[1].opts = Default::default();
        p.rows[1].opts.solo = true;
        assert_eq!(p.notes(1.0).len(), 1);
        p.rows[1].opts = Default::default();

        p.rows[0].opts.set_note(0, 2);
        p.rows[0].opts.set_octave(1, -1);
        p.rows[0].opts.set_gate(1, 50);
        let notes = p.notes(1.0);
        let pitches: Vec<u8> = notes.iter().map(|n| n.pitch).collect();
        assert_eq!(pitches, [74, 70, 60]);
        assert!((notes[2].len - 0.125).abs() < 1e-5);
        p.rows[0].opts = Default::default();

        // Skipping the second step closes the gap: the loop is three steps long.
        p.rows[0].opts.set_skip(1, true);
        let starts: Vec<f32> = p.notes(1.0).iter().map(|n| n.start).collect();
        assert_eq!(starts, [0.0, 0.0, 0.75]);
        p.rows[0].opts = Default::default();

        // A loop of the first two steps repeats twice in a bar of four sixteenths.
        p.rows[0].opts.loop_end = 2;
        assert_eq!(p.notes(1.0).iter().filter(|n| n.pitch == 72).count(), 4);
        p.rows[0].opts = Default::default();

        p.rows[0].opts.offset = 1;
        assert_eq!(p.notes(1.0).iter().filter(|n| n.pitch == 72).count(), 2);
        assert_eq!(p.notes(1.0)[0].pitch, 72);
        p.rows[0].opts = Default::default();

        p.rows[0].opts.rate = Some(super::super::StepRate::Eighth);
        let starts: Vec<f32> = p
            .notes(1.0)
            .iter()
            .filter(|n| n.pitch == 72)
            .map(|n| n.start)
            .collect();
        assert_eq!(starts, [0.0, 0.5]);
    }
}
