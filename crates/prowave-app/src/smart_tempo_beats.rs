//! The beats of the Smart Tempo Editor: as the analysis found them, and as they were fixed by
//! hand.

/// Two beats are never nearer than this, in seconds.
const MIN_GAP: f64 = 0.05;
/// Most beats the editor holds.
const MAX_BEATS: usize = 20_000;

/// Beats as the analysis found them and as they were fixed by hand.
#[derive(Default, Clone)]
pub struct Beats {
    /// The beats, in seconds.
    pub(crate) beats: Vec<f64>,
    /// 1: the beats as found; 2: twice as many (the tempo was read as half); -2: every other.
    pub(crate) scale: i8,
    /// Which beat is the first downbeat (the beats before it are a pickup).
    pub(crate) downbeat: usize,
}

impl Beats {
    pub(crate) fn new(beats: Vec<f64>) -> Self {
        Self {
            beats,
            scale: 1,
            downbeat: 0,
        }
    }

    /// Every beat, doubled or halved.
    pub(crate) fn scaled(&self) -> Vec<f64> {
        match self.scale {
            2 => {
                let mut v = Vec::with_capacity(self.beats.len() * 2);
                for w in self.beats.windows(2) {
                    v.push(w[0]);
                    v.push((w[0] + w[1]) / 2.0);
                }
                v.extend(self.beats.last());
                v
            }
            -2 => self.beats.iter().step_by(2).copied().collect(),
            _ => self.beats.clone(),
        }
    }

    /// Reads the tempo as twice as fast.
    pub(crate) fn double(&mut self) {
        self.scale = if self.scale == -2 { 1 } else { 2 };
        self.downbeat = 0;
    }

    /// Reads the tempo as half as fast.
    pub(crate) fn halve(&mut self) {
        self.scale = if self.scale == 2 { 1 } else { -2 };
        self.downbeat = 0;
    }

    /// The beats as edited: doubled or halved, from the downbeat on.
    pub fn edited(&self) -> Vec<f64> {
        self.scaled().into_iter().skip(self.downbeat).collect()
    }

    /// The tempo of the edited beats (from their median spacing).
    pub fn tempo(&self) -> Option<f64> {
        let beats = self.edited();
        let mut gaps: Vec<f64> = beats.windows(2).map(|w| w[1] - w[0]).collect();
        gaps.sort_by(f64::total_cmp);
        gaps.get(gaps.len() / 2)
            .filter(|g| **g > 0.0)
            .map(|g| 60.0 / g)
    }

    /// The tempo from each beat to the next.
    pub fn curve(&self) -> Vec<(f64, f64)> {
        self.edited()
            .windows(2)
            .filter(|w| w[1] > w[0])
            .map(|w| (w[0], 60.0 / (w[1] - w[0])))
            .collect()
    }

    /// Makes the doubling or halving part of the list, so single beats can be edited.
    pub(crate) fn bake(&mut self) {
        self.beats = self.scaled();
        self.scale = 1;
    }

    /// Adds a beat at `at`, unless one is already there.
    pub fn add(&mut self, at: f64) -> Option<usize> {
        self.bake();
        if !(at.is_finite() && at >= 0.0) || self.beats.len() >= MAX_BEATS {
            return None;
        }
        let i = self.beats.partition_point(|b| *b < at);
        let near = |k: usize| self.beats.get(k).is_some_and(|b| (b - at).abs() < MIN_GAP);
        if near(i) || i.checked_sub(1).is_some_and(near) {
            return None;
        }
        self.beats.insert(i, at);
        Some(i)
    }

    /// Moves beat `i` (of the list after doubling or halving), keeping it between its
    /// neighbours.
    pub fn move_to(&mut self, i: usize, at: f64) {
        self.bake();
        if !at.is_finite() || i >= self.beats.len() {
            return;
        }
        let low = i.checked_sub(1).map_or(0.0, |k| self.beats[k] + MIN_GAP);
        let high = self.beats.get(i + 1).map_or(f64::MAX, |b| b - MIN_GAP);
        if low <= high {
            self.beats[i] = at.clamp(low, high);
        }
    }

    pub fn remove(&mut self, i: usize) {
        self.bake();
        if i < self.beats.len() {
            self.beats.remove(i);
        }
    }

    /// Makes beat `i` the first of a bar of `num` beats.
    pub fn set_downbeat(&mut self, i: usize, num: usize) {
        self.downbeat = i % num.max(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub(crate) fn beats_are_added_moved_and_deleted_by_hand() {
        let mut b = Beats::new(vec![0.0, 0.5, 1.5, 2.0]);
        assert_eq!(b.add(1.0), Some(2));
        assert_eq!(b.add(1.02), None, "one is there");
        assert_eq!(b.add(f64::NAN), None);
        assert_eq!(b.beats, [0.0, 0.5, 1.0, 1.5, 2.0]);
        b.move_to(2, 9.0);
        assert!((b.beats[2] - 1.45).abs() < 1e-9, "stays before the next");
        b.remove(2);
        assert_eq!(b.beats, [0.0, 0.5, 1.5, 2.0]);
        // The fourth beat of the second bar of four is made a downbeat.
        b.set_downbeat(7, 4);
        assert_eq!(b.downbeat, 3);
        // Doubling becomes part of the list once a beat is edited.
        let mut b = Beats::new(vec![0.0, 1.0, 2.0]);
        b.scale = 2;
        b.remove(1);
        assert_eq!((b.scale, b.beats.clone()), (1, vec![0.0, 1.0, 1.5, 2.0]));
    }

    #[test]
    pub(crate) fn the_curve_shows_a_tempo_change() {
        let mut beats = vec![0.0];
        for k in 1..9 {
            beats.push(beats[k - 1] + if k <= 4 { 0.5 } else { 0.6 });
        }
        let curve = Beats::new(beats).curve();
        assert_eq!(curve.len(), 8);
        assert!((curve[0].1 - 120.0).abs() < 1e-6 && (curve[7].1 - 100.0).abs() < 1e-6);
    }
}
