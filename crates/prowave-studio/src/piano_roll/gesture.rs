//! The pointer in the note grid and on the keys: what a press, a drag and a click do with each
//! tool. The interface says where the pointer is; this changes the notes and says what sounds.
use crate::model::Note;
use crate::note_edit;
use crate::piano_ops;
use crate::tracks_area::snap_to;

use super::{audition, Audition, Drag, Geo, PianoView, Tool};

/// The shortest note the editor makes, in beats.
pub const SHORTEST: f32 = 0.0625;
/// How long a note made or picked by a click sounds, in seconds.
const CLICK_SOUND: f64 = 0.25;
/// The velocity of the note heard while notes are dragged to another pitch.
const DRAG_VEL: u8 = 100;

/// The notes of the region shown, for one event of the pointer.
pub struct Hand<'a> {
    pub notes: &'a mut Vec<Note>,
    pub v: &'a mut PianoView,
    pub out: &'a mut Vec<Audition>,
    /// The region's track, as the engine numbers it.
    pub track: u16,
    pub geo: Geo,
}

impl Hand<'_> {
    fn sound(&mut self, pitch: u8, vel: u8) {
        audition(self.out, &mut self.v.held, Some(pitch), vel, self.track);
    }

    /// Sounds `pitch` until the button is let go.
    fn hold(&mut self, pitch: u8, vel: u8) {
        self.sound(pitch, vel);
        self.v.release_at = None;
    }

    /// The pointer is down on the keys: a press plays one, a drag is a glissando.
    pub fn key(&mut self, y: f32) {
        self.hold(self.geo.pitch_at(y) as u8, DRAG_VEL);
    }

    /// The note under a point: its index, and whether the point is on the end that resizes.
    pub fn hit(&self, (x, y): (f32, f32), edge: f32) -> Option<(usize, bool)> {
        let (beat, pitch) = (self.geo.beat_at(x), self.geo.pitch_at(y));
        note_edit::hit_note(self.notes, beat, pitch as u8, edge)
    }

    /// Whether the pointer resizes here, for its shape.
    pub fn resizes(&self, at: (f32, f32)) -> bool {
        matches!(self.v.drag, Drag::Resize { .. })
            || self
                .hit(at, self.geo.edge_beats())
                .is_some_and(|(_, on_edge)| on_edge)
    }

    /// The right button deletes the note under the pointer.
    pub fn delete_at(&mut self, at: (f32, f32)) {
        if let Some((i, _)) = self.hit(at, self.geo.edge_beats()) {
            self.notes.remove(i);
            self.v.selected.clear();
            self.v.dirty = true;
        }
    }

    /// A new note on the grid cell under a point, selected.
    fn add(&mut self, (x, y): (f32, f32)) -> Option<usize> {
        let (beat, pitch) = (self.geo.beat_at(x), self.geo.pitch_at(y) as u8);
        (beat >= 0.0).then(|| {
            let step = self.geo.step;
            self.notes.push(Note {
                start: (beat / step).floor() * step,
                len: step.max(SHORTEST),
                pitch,
                vel: self.v.new_velocity,
                ..Default::default()
            });
            let index = self.notes.len() - 1;
            self.v.selected = vec![index];
            self.v.dirty = true;
            index
        })
    }

    fn set_length(&mut self, index: usize, x: f32) {
        let (beat, step) = (self.geo.beat_at(x), self.geo.step);
        if let Some(n) = self.notes.get_mut(index) {
            let len = snap_to((beat - n.start) as f64, step as f64) as f32;
            n.len = len.max(step.max(SHORTEST));
        }
    }

    /// While the Pencil's new note is held, the pointer sets its length.
    pub fn create_follow(&mut self, at: Option<(f32, f32)>, down: bool) {
        if let Drag::Create { index } = self.v.drag {
            if down {
                if let Some((x, _)) = at {
                    self.set_length(index, x);
                }
            } else {
                self.v.drag = Drag::None;
                self.v.dirty = true;
            }
        }
    }

    /// The pointer left the press behind: what the drag does is decided by what was at
    /// `origin`, with the tool in hand.
    pub fn drag_start(&mut self, origin: (f32, f32), shift: bool) {
        if matches!(self.v.drag, Drag::Create { .. }) {
            return;
        }
        let (x, y) = origin;
        let (beat, pitch) = (self.geo.beat_at(x), self.geo.pitch_at(y));
        let step = self.geo.step;
        match self.hit(origin, self.geo.edge_beats()) {
            _ if self.v.tool == Tool::Brush => {
                let vel = self.v.new_velocity;
                self.v.dirty |=
                    piano_ops::brush(self.notes, pitch as u8, beat, beat, step, vel) > 0;
                self.v.selected.clear();
                self.v.drag = Drag::Brush { beat };
            }
            Some((i, _)) if self.v.tool == Tool::Velocity => {
                if !self.v.selected.contains(&i) {
                    self.v.selected = vec![i];
                }
                let orig = self.v.selected.iter();
                let orig = orig
                    .filter_map(|&k| Some((k, self.notes.get(k)?.vel)))
                    .collect();
                self.v.drag = Drag::Velocity { anchor_y: y, orig };
            }
            Some((i, on_edge)) => {
                self.hold(self.notes[i].pitch, self.notes[i].vel);
                if !self.v.selected.contains(&i) {
                    if shift {
                        self.v.selected.push(i);
                    } else {
                        self.v.selected = vec![i];
                    }
                }
                let chosen = self.v.selected.iter();
                self.v.drag = if on_edge {
                    Drag::Resize {
                        anchor_beat: beat,
                        orig: chosen
                            .filter_map(|&k| Some((k, self.notes.get(k)?.len)))
                            .collect(),
                    }
                } else {
                    Drag::Move {
                        anchor_beat: beat,
                        anchor_pitch: pitch,
                        orig: chosen
                            .filter_map(|&k| {
                                let n = self.notes.get(k)?;
                                Some((k, n.start, n.pitch))
                            })
                            .collect(),
                    }
                };
            }
            None if self.v.tool == Tool::Pencil && beat >= 0.0 => {
                if let Some(index) = self.add(origin) {
                    self.v.drag = Drag::Create { index };
                    self.hold(pitch as u8, self.v.new_velocity);
                }
            }
            None => {
                if !shift {
                    self.v.selected.clear();
                }
                self.v.drag = Drag::Marquee {
                    from: [origin.0, origin.1],
                };
            }
        }
    }

    /// The pointer moved while dragging. A Velocity drag returns the value to show.
    pub fn drag_to(&mut self, at: (f32, f32)) -> Option<u8> {
        let (x, y) = at;
        let (beat, pitch) = (self.geo.beat_at(x), self.geo.pitch_at(y));
        let step = self.geo.step;
        let snapped = |from: f32| snap_to((beat - from) as f64, step as f64) as f32;
        let mut shown = None;
        match &self.v.drag {
            Drag::Move {
                anchor_beat,
                anchor_pitch,
                orig,
            } => {
                let delta = snapped(*anchor_beat);
                let by = pitch - anchor_pitch;
                // A key pressed during the drag may have deleted notes.
                for &(i, start, pc) in orig {
                    if let Some(n) = self.notes.get_mut(i) {
                        n.start = (start + delta).max(0.0);
                        n.pitch = (pc as i32 + by).clamp(0, 127) as u8;
                    }
                }
            }
            Drag::Resize { anchor_beat, orig } => {
                let delta = snapped(*anchor_beat);
                for &(i, len) in orig {
                    if let Some(n) = self.notes.get_mut(i) {
                        n.len = (len + delta).max(SHORTEST);
                    }
                }
            }
            Drag::Brush { beat: last } => {
                let (pitch, last, vel) = (pitch as u8, *last, self.v.new_velocity);
                self.v.dirty |= piano_ops::brush(self.notes, pitch, last, beat, step, vel) > 0;
                self.sound(pitch, vel);
                self.v.drag = Drag::Brush { beat };
            }
            Drag::Velocity { anchor_y, orig } => {
                let delta = (anchor_y - y).round() as i32;
                for &(i, vel) in orig {
                    if let Some(n) = self.notes.get_mut(i) {
                        n.vel = (i32::from(vel) + delta).clamp(1, 127) as u8;
                    }
                }
                shown = orig
                    .first()
                    .and_then(|&(i, _)| Some(self.notes.get(i)?.vel));
                self.v.dirty = true;
            }
            Drag::Marquee { from } => {
                let (x0, y0) = (from[0], from[1]);
                let (b0, p0) = (self.geo.beat_at(x0), self.geo.pitch_at(y0));
                self.v.selected = note_edit::marquee(self.notes, b0, beat, p0 as u8, pitch as u8);
            }
            Drag::Create { index } => {
                let index = *index;
                self.set_length(index, x);
            }
            Drag::None => {}
        }
        if let Drag::Move {
            orig, anchor_pitch, ..
        } = &self.v.drag
        {
            let first = orig.first().map(|o| o.2 as i32).unwrap_or(0);
            let now = (first + pitch - anchor_pitch).clamp(0, 127) as u8;
            self.sound(now, DRAG_VEL);
        }
        shown
    }

    /// The button was let go after a drag.
    pub fn drag_stop(&mut self) {
        if matches!(
            self.v.drag,
            Drag::Move { .. } | Drag::Resize { .. } | Drag::Create { .. }
        ) {
            self.v.dirty = true;
        }
        self.v.drag = Drag::None;
    }

    /// A press let go without a drag, at `now` seconds: selects a note, or on empty space makes
    /// one.
    pub fn click(&mut self, at: (f32, f32), shift: bool, now: f64) {
        match self.hit(at, 0.0) {
            Some((i, _)) if shift => {
                if let Some(k) = self.v.selected.iter().position(|x| *x == i) {
                    self.v.selected.remove(k);
                } else {
                    self.v.selected.push(i);
                }
            }
            Some((i, _)) => {
                self.v.selected = vec![i];
                self.sound(self.notes[i].pitch, self.notes[i].vel);
                self.v.release_at = Some(now + CLICK_SOUND);
            }
            // A click (press and release without dragging) on empty space creates a note.
            None if !shift && self.v.tool != Tool::Velocity => {
                if let Some(i) = self.add(at) {
                    self.sound(self.notes[i].pitch, self.v.new_velocity);
                    self.v.release_at = Some(now + CLICK_SOUND);
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piano_roll::Area;

    #[test]
    fn a_note_deleted_during_its_drag_does_not_stop_the_drag() {
        let mut notes = vec![Note {
            len: 1.0,
            pitch: 60,
            vel: 80,
            ..Note::default()
        }];
        let (mut v, mut out) = (PianoView::default(), Vec::new());
        let geo = Geo::new(Area::new(0.0, 0.0, 400.0, 2000.0), &v, 1.0);
        let at = (geo.x_of(0.5), geo.y_of(60) + 1.0);
        for tool in [Tool::Pointer, Tool::Velocity] {
            v.tool = tool;
            let mut hand = Hand {
                notes: &mut notes,
                v: &mut v,
                out: &mut out,
                track: 0,
                geo,
            };
            hand.drag_start(at, false);
            hand.notes.clear();
            assert_eq!(hand.drag_to((at.0 + 50.0, at.1 - 20.0)), None);
            hand.drag_stop();
            hand.notes.push(Note {
                len: 1.0,
                pitch: 60,
                ..Note::default()
            });
        }
    }
}
