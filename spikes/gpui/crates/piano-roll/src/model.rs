//! Note data and editing rules. Ticks are 480 per quarter note, pitches are MIDI 0..=127.

pub const PPQ: u32 = 480;
pub const BEATS_PER_BAR: u32 = 4;
pub const BAR_TICKS: u32 = PPQ * BEATS_PER_BAR;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Note {
    pub id: u32,
    pub pitch: u8,
    pub start: u32,
    pub len: u32,
    pub vel: u8,
}

impl Note {
    pub fn end(&self) -> u32 {
        self.start + self.len
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    Body,
    RightEdge,
}

#[derive(Default)]
pub struct Roll {
    pub notes: Vec<Note>,
    pub selected: Vec<u32>,
    pub snap: u32,
    pub length_ticks: u32,
    next_id: u32,
}

pub fn is_black(pitch: u8) -> bool {
    matches!(pitch % 12, 1 | 3 | 6 | 8 | 10)
}

/// Logic numbers middle C as C3 (MIDI 60).
pub fn note_name(pitch: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", NAMES[(pitch % 12) as usize], pitch as i32 / 12 - 2)
}

impl Roll {
    pub fn new(snap: u32, length_ticks: u32) -> Self {
        Self {
            snap,
            length_ticks,
            ..Self::default()
        }
    }

    pub fn snap_down(&self, tick: u32) -> u32 {
        tick / self.snap * self.snap
    }

    pub fn get(&self, id: u32) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    fn get_mut(&mut self, id: u32) -> Option<&mut Note> {
        self.notes.iter_mut().find(|n| n.id == id)
    }

    pub fn insert(&mut self, pitch: u8, start: u32, len: u32, vel: u8) -> u32 {
        self.next_id += 1;
        let note = Note {
            id: self.next_id,
            pitch: pitch.min(127),
            start,
            len: len.max(1),
            vel: vel.clamp(1, 127),
        };
        self.notes.push(note);
        note.id
    }

    /// Pencil click: a one-grid-step note on the snapped position, selected alone.
    pub fn add_at(&mut self, pitch: u8, tick: u32) -> u32 {
        let start = self
            .snap_down(tick)
            .min(self.length_ticks.saturating_sub(self.snap));
        let id = self.insert(pitch, start, self.snap, 100);
        self.selected = vec![id];
        id
    }

    /// Topmost note under the point. `edge` is the width of the resize handle in ticks.
    pub fn hit(&self, pitch: u8, tick: u32, edge: u32) -> Option<(u32, Zone)> {
        self.notes
            .iter()
            .rev()
            .find(|n| n.pitch == pitch && tick >= n.start && tick < n.end())
            .map(|n| {
                let zone = if n.end() - tick <= edge.min(n.len / 2).max(1) {
                    Zone::RightEdge
                } else {
                    Zone::Body
                };
                (n.id, zone)
            })
    }

    pub fn select_only(&mut self, id: u32) {
        self.selected = vec![id];
    }

    pub fn toggle_select(&mut self, id: u32) {
        match self.selected.iter().position(|s| *s == id) {
            Some(i) => {
                self.selected.remove(i);
            }
            None => self.selected.push(id),
        }
    }

    pub fn select_all(&mut self) {
        self.selected = self.notes.iter().map(|n| n.id).collect();
    }

    pub fn is_selected(&self, id: u32) -> bool {
        self.selected.contains(&id)
    }

    /// Moves `originals` (their positions at drag start) by `dt` ticks and `dp` semitones,
    /// snapped, without letting any note leave the clip or the MIDI range.
    pub fn move_from(&mut self, originals: &[Note], dt: i64, dp: i32) {
        let snap = self.snap as i64;
        let dt = (dt as f64 / snap as f64).round() as i64 * snap;
        let min_start = originals.iter().map(|n| n.start as i64).min().unwrap_or(0);
        let max_end = originals.iter().map(|n| n.end() as i64).max().unwrap_or(0);
        let dt = dt.clamp(-min_start, self.length_ticks as i64 - max_end);
        let lo = originals.iter().map(|n| n.pitch as i32).min().unwrap_or(0);
        let hi = originals.iter().map(|n| n.pitch as i32).max().unwrap_or(0);
        let dp = dp.clamp(-lo, 127 - hi);
        for o in originals {
            if let Some(n) = self.get_mut(o.id) {
                n.start = (o.start as i64 + dt) as u32;
                n.pitch = (o.pitch as i32 + dp) as u8;
            }
        }
    }

    /// Sets the length so the note ends on the grid at or after `end_tick` (one step minimum).
    pub fn resize_to(&mut self, id: u32, end_tick: u32) {
        let (snap, limit) = (self.snap, self.length_ticks);
        if let Some(n) = self.get_mut(id) {
            let end =
                (end_tick.div_ceil(snap) * snap).clamp(n.start + snap, limit.max(n.start + snap));
            n.len = end - n.start;
        }
    }

    pub fn set_velocity(&mut self, id: u32, vel: u8) {
        if let Some(n) = self.get_mut(id) {
            n.vel = vel.clamp(1, 127);
        }
    }

    pub fn delete(&mut self, id: u32) {
        self.notes.retain(|n| n.id != id);
        self.selected.retain(|s| *s != id);
    }

    pub fn delete_selected(&mut self) {
        let gone = std::mem::take(&mut self.selected);
        self.notes.retain(|n| !gone.contains(&n.id));
    }

    pub fn sounding_at(&self, tick: u32) -> impl Iterator<Item = &Note> {
        self.notes
            .iter()
            .filter(move |n| tick >= n.start && tick < n.end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roll() -> Roll {
        Roll::new(PPQ / 4, BAR_TICKS * 2)
    }

    #[test]
    fn middle_c_is_c3_like_logic() {
        assert_eq!(note_name(60), "C3");
        assert_eq!(note_name(61), "C#3");
        assert_eq!(note_name(21), "A-1");
        assert!(is_black(61) && !is_black(60));
    }

    #[test]
    fn pencil_snaps_and_stays_inside_the_clip() {
        let mut r = roll();
        let id = r.add_at(60, 130);
        assert_eq!(r.get(id).map(|n| (n.start, n.len)), Some((120, 120)));
        let last = r.add_at(60, 10_000);
        assert_eq!(r.get(last).map(|n| n.end()), Some(r.length_ticks));
        assert_eq!(r.selected, vec![last]);
    }

    #[test]
    fn hit_finds_body_and_right_edge() {
        let mut r = roll();
        let id = r.insert(64, 480, 480, 90);
        assert_eq!(r.hit(64, 600, 40), Some((id, Zone::Body)));
        assert_eq!(r.hit(64, 950, 40), Some((id, Zone::RightEdge)));
        assert_eq!(r.hit(64, 960, 40), None);
        assert_eq!(r.hit(65, 600, 40), None);
    }

    #[test]
    fn move_is_snapped_and_clamped_as_a_group() {
        let mut r = roll();
        let a = r.insert(60, 0, 240, 100);
        let b = r.insert(67, 960, 240, 100);
        let orig: Vec<Note> = r.notes.clone();
        r.move_from(&orig, -500, 100);
        assert_eq!(r.get(a).map(|n| (n.start, n.pitch)), Some((0, 120)));
        assert_eq!(r.get(b).map(|n| (n.start, n.pitch)), Some((960, 127)));
        r.move_from(&orig, 125, -3);
        assert_eq!(r.get(a).map(|n| (n.start, n.pitch)), Some((120, 57)));
        r.move_from(&orig, 100_000, 0);
        assert_eq!(r.get(b).map(|n| n.end()), Some(r.length_ticks));
    }

    #[test]
    fn resize_keeps_one_step_minimum_and_snaps_up() {
        let mut r = roll();
        let id = r.insert(60, 480, 480, 100);
        r.resize_to(id, 100);
        assert_eq!(r.get(id).map(|n| n.len), Some(120));
        r.resize_to(id, 1000);
        assert_eq!(r.get(id).map(|n| n.end()), Some(1080));
    }

    #[test]
    fn delete_and_selection_stay_consistent() {
        let mut r = roll();
        let a = r.insert(60, 0, 120, 100);
        let b = r.insert(62, 0, 120, 100);
        r.select_all();
        r.toggle_select(a);
        assert!(!r.is_selected(a) && r.is_selected(b));
        r.delete_selected();
        assert_eq!(r.notes.len(), 1);
        assert_eq!(r.notes[0].id, a);
        r.delete(a);
        assert!(r.notes.is_empty());
    }

    #[test]
    fn velocity_is_clamped_to_midi_range() {
        let mut r = roll();
        let id = r.insert(60, 0, 120, 100);
        r.set_velocity(id, 0);
        assert_eq!(r.get(id).map(|n| n.vel), Some(1));
        r.set_velocity(id, 255);
        assert_eq!(r.get(id).map(|n| n.vel), Some(127));
    }
}
