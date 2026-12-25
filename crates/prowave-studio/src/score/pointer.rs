//! The pointer in the Score: selecting, adding and deleting notes and signs, dragging the
//! selected note's duration bar, and the wheel. Both interfaces hand their events to these.
use super::view::{Project, ScoreView, Staves, BEAT_PX};
use super::{fifths, pitch_in_key, staff_of, HALF};
use crate::model::Note;
use crate::piano_roll::{Area, Audition};
use crate::ViewState;

/// A note of a region: the region and the note's place in it.
pub type NoteAt = ((usize, usize), usize);

/// A note head in view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub region: (usize, usize),
    pub note: usize,
    pub at: (f32, f32),
    /// Where the region's beat `from` is.
    pub x0: f32,
    pub from: f32,
}

/// A grand staff in view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub rect: Area,
    pub region: (usize, usize),
    /// Where beat 0 of the region is.
    pub x0: f32,
    /// The last beat of the region on this row.
    pub to: f32,
    pub lay: Staves,
}

/// What the pointer can hit in a frame.
#[derive(Clone, Debug, Default)]
pub struct Targets {
    pub heads: Vec<Head>,
    pub rows: Vec<Row>,
    /// A sign's rectangle, region and place among the region's signs.
    pub signs: Vec<(Area, (usize, usize), usize)>,
    pub beat_px: f32,
}

/// Whether `(x, y)` is in `a`, edges included.
fn inside(a: &Area, (x, y): (f32, f32)) -> bool {
    x >= a.x && x <= a.right() && y >= a.y && y <= a.bottom()
}

/// The duration bar of the selected note: where it is and how to read a drag of its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DurationBar {
    pub at: NoteAt,
    /// The note head's place.
    pub x: f32,
    pub y: f32,
    /// Where the note ends.
    pub end: f32,
    x0: f32,
    from: f32,
    beat_px: f32,
}

impl DurationBar {
    pub fn beat_at(&self, x: f32) -> f32 {
        self.from + (x - self.x0) / self.beat_px
    }

    /// The bar and the handle at its end.
    pub fn areas(&self) -> (Area, Area) {
        bar_areas(self.x, self.end, self.y)
    }
}

/// The duration bar from `x` to `end` under the head at height `y`, and its handle.
pub fn bar_areas(x: f32, end: f32, y: f32) -> (Area, Area) {
    let right = end.max(x + 4.0);
    let bar = Area::new(x, y + 6.0, right - x, 3.0);
    let handle = Area::new(right - 4.0, y + 2.5, 8.0, 10.0);
    (bar, handle)
}

impl Targets {
    /// The note head under the pointer.
    pub fn head_at(&self, (x, y): (f32, f32)) -> Option<&Head> {
        self.heads
            .iter()
            .find(|h| (h.at.0 - x).abs() < 8.0 && (h.at.1 - y).abs() < HALF + 1.0)
    }

    /// The duration bar of `selected`, when its head is in view.
    pub fn duration_bar(&self, p: &Project, selected: Option<NoteAt>) -> Option<DurationBar> {
        let selected = selected?;
        let head = self.heads.iter().find(|h| (h.region, h.note) == selected)?;
        let (t, r) = head.region;
        let note = p.tracks.get(t)?.regions.get(r)?.notes.get(head.note)?;
        let end = head.x0 + (note.start + note.len - head.from) * self.beat_px;
        Some(DurationBar {
            at: selected,
            x: head.at.0,
            y: head.at.1,
            end,
            x0: head.x0,
            from: head.from,
            beat_px: self.beat_px,
        })
    }
}

/// The note values the Length popup offers, in quarter notes.
pub const LENGTHS: [(&str, f32); 8] = [
    ("1/1", 4.0),
    ("1/2.", 3.0),
    ("1/2", 2.0),
    ("1/4.", 1.5),
    ("1/4", 1.0),
    ("1/8.", 0.75),
    ("1/8", 0.5),
    ("1/16", 0.25),
];

/// What the Length popup shows for a note of `len` quarter notes.
pub fn length_text(len: f32) -> String {
    LENGTHS
        .iter()
        .find(|(_, v)| (len - v).abs() < 1e-3)
        .map_or_else(|| format!("{len:.2}"), |(l, _)| (*l).to_string())
}

/// A length dragged to beat `to` for a note starting at `start`: whole sixteenths, at least one.
pub fn length_to(start: f32, to: f32) -> f32 {
    ((to - start) * 4.0).round().max(1.0) / 4.0
}

fn note_mut(p: &mut Project, ((t, r), i): NoteAt) -> Option<&mut Note> {
    p.tracks.get_mut(t)?.regions.get_mut(r)?.notes.get_mut(i)
}

/// Drags the end of the duration bar to `x`. Returns true when the length changed.
pub fn drag_length(p: &mut Project, at: NoteAt, to_beat: f32) -> bool {
    let Some(note) = note_mut(p, at) else {
        return false;
    };
    let len = length_to(note.start, to_beat);
    if (len - note.len).abs() <= 1e-4 {
        return false;
    }
    note.len = len;
    p.song_rev += 1;
    true
}

/// Gives the note the length the popup chose.
pub fn set_length(p: &mut Project, at: NoteAt, len: f32) {
    if let Some(note) = note_mut(p, at) {
        note.len = len;
        p.song_rev += 1;
    }
}

/// Sets the project's key.
pub fn set_key(p: &mut Project, key: &'static str) {
    if p.key != key {
        p.key = key;
        p.song_rev += 1;
    }
}

/// The selected note, when it is a note of one of the regions `regions` shows.
pub fn selected_in(p: &Project, s: &ViewState, regions: &[(usize, usize)]) -> Option<NoteAt> {
    s.score
        .selected
        .filter(|&(at, i)| regions.contains(&at) && i < p.tracks[at.0].regions[at.1].notes.len())
}

fn remove_note(p: &mut Project, (t, r): (usize, usize), i: usize) -> bool {
    let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) else {
        return false;
    };
    let there = i < region.notes.len();
    if there {
        region.notes.remove(i);
        p.song_rev += 1;
    }
    there
}

/// Delete or Backspace over the score. Returns false when nothing is selected.
pub fn delete_selected(p: &mut Project, s: &mut ViewState) -> bool {
    let Some((at, i)) = s.score.selected else {
        return false;
    };
    if remove_note(p, at, i) {
        s.score.selected = None;
    }
    true
}

/// A right click: deletes the note under it, else the sign under it.
pub fn secondary_click(p: &mut Project, s: &mut ViewState, t: &Targets, pt: (f32, f32)) {
    if let Some(h) = t.head_at(pt) {
        if remove_note(p, h.region, h.note) {
            s.score.selected = None;
        }
    } else if let Some(&(_, (rt, rr), i)) = t.signs.iter().find(|x| inside(&x.0, pt)) {
        let Some(region) = p.tracks.get_mut(rt).and_then(|t| t.regions.get_mut(rr)) else {
            return;
        };
        if i < region.extra.signs.len() {
            region.extra.signs.remove(i);
        }
    }
}

/// How long a note just added sounds, in seconds.
const HEARD: f64 = 0.3;

/// A click: selects the note under it, or adds one on the staff clicked and sounds it until
/// [`release_heard`] lets go. `now` is the interface's clock, in seconds.
pub fn click(p: &mut Project, s: &mut ViewState, t: &Targets, pt: (f32, f32), now: f64) {
    if let Some(h) = t.head_at(pt) {
        s.score.selected = Some((h.region, h.note));
        return;
    }
    let Some(row) = t.rows.iter().find(|r| inside(&r.rect, pt)) else {
        s.score.selected = None;
        return;
    };
    let beat = (pt.0 - row.x0) / t.beat_px;
    let (rt, rr) = row.region;
    let Some(region) = p.tracks.get(rt).and_then(|t| t.regions.get(rr)) else {
        return;
    };
    let len = p.region_len_beats(region);
    if beat < 0.0 || f64::from(beat) >= len || beat >= row.to {
        s.score.selected = None;
        return;
    }
    let (staff, step) = row.lay.step_at(pt.1);
    let pitch = pitch_in_key(step, fifths(p.key));
    // On the staff it was clicked on, not past the other one's middle C.
    if staff_of(pitch) == staff || pitch == 60 {
        let start = (beat * 2.0).round() / 2.0;
        p.tracks[rt].regions[rr].notes.push(Note {
            start,
            len: 1.0,
            pitch,
            vel: 100,
            ..Default::default()
        });
        let added = p.tracks[rt].regions[rr].notes.len() - 1;
        s.score.selected = Some(((rt, rr), added));
        p.song_rev += 1;
        s.audition.push(Audition::On {
            pitch,
            vel: 100,
            track: rt.min(usize::from(u16::MAX)) as u16,
        });
        s.score_heard = Some((pitch, now + HEARD));
    }
}

/// Lets go of the note a click sounded once its time is over. Returns true while it still
/// sounds.
pub fn release_heard(s: &mut ViewState, now: f64) -> bool {
    let Some((pitch, until)) = s.score_heard else {
        return false;
    };
    if now >= until {
        s.audition.push(Audition::Off { pitch });
        s.score_heard = None;
        return false;
    }
    true
}

/// The wheel over the score: with Command it zooms; otherwise it scrolls the pages, the lanes
/// under each other, or along the one line.
pub fn wheel(v: &mut ScoreView, page_view: bool, lanes: usize, (dx, dy): (f32, f32), zoom: bool) {
    if zoom && dy != 0.0 {
        v.beat_px = (v.beat_px * (1.0 + dy * 0.003)).clamp(BEAT_PX.0, BEAT_PX.1);
    } else if page_view {
        v.scroll_y -= dx + dy;
    } else if lanes > 1 {
        v.scroll_y -= dy;
        v.scroll_x -= dx;
    } else {
        v.scroll_x -= dx + dy;
    }
}

/// The place of a zoom slider from 0 to 1, and back.
pub fn zoom_at(beat_px: f32) -> f32 {
    ((beat_px / BEAT_PX.0).ln() / (BEAT_PX.1 / BEAT_PX.0).ln()).clamp(0.0, 1.0)
}

pub fn zoom_to(at: f32) -> f32 {
    BEAT_PX.0 * (BEAT_PX.1 / BEAT_PX.0).powf(at.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_length_is_whole_sixteenths() {
        assert_eq!(length_to(1.0, 2.1), 1.0);
        assert_eq!(length_to(1.0, 2.2), 1.25);
        assert_eq!(length_to(1.0, 0.0), 0.25);
        assert_eq!(length_text(0.75), "1/8.");
        assert_eq!(length_text(1.3), "1.30");
    }

    #[test]
    fn the_zoom_slider_covers_the_zoom_range() {
        assert_eq!(zoom_to(0.0), BEAT_PX.0);
        assert!((zoom_to(1.0) - BEAT_PX.1).abs() < 1e-3);
        for px in [20.0, 56.0, 200.0] {
            assert!((zoom_to(zoom_at(px)) - px).abs() < 1e-2, "{px}");
        }
    }

    #[test]
    fn the_wheel_scrolls_what_there_is_to_scroll() {
        let mut v = ScoreView::default();
        wheel(&mut v, false, 1, (-10.0, -20.0), false);
        assert_eq!((v.scroll_x, v.scroll_y), (30.0, 0.0));
        wheel(&mut v, false, 3, (-10.0, -20.0), false);
        assert_eq!((v.scroll_x, v.scroll_y), (40.0, 20.0));
        wheel(&mut v, true, 1, (0.0, -5.0), false);
        assert_eq!(v.scroll_y, 25.0);
        wheel(&mut v, true, 1, (0.0, 10_000.0), true);
        assert_eq!(v.beat_px, BEAT_PX.1);
    }

    #[test]
    fn a_click_adds_a_note_that_sounds_for_a_moment() {
        let mut p = Project::demo();
        let mut s = ViewState::new();
        let t = Targets {
            rows: vec![Row {
                rect: Area::new(0.0, 0.0, 500.0, 200.0),
                region: (0, 0),
                x0: 0.0,
                to: 4.0,
                lay: Staves::at(0.0),
            }],
            beat_px: 50.0,
            ..Targets::default()
        };
        let before = p.tracks[0].regions[0].notes.len();
        click(&mut p, &mut s, &t, (50.0, 40.0), 1.0);
        assert_eq!(p.tracks[0].regions[0].notes.len(), before + 1);
        assert_eq!(s.score.selected, Some(((0, 0), before)));
        assert!(release_heard(&mut s, 1.1));
        assert!(!release_heard(&mut s, 1.4));
        assert!(matches!(s.audition.last(), Some(Audition::Off { .. })));
        assert!(delete_selected(&mut p, &mut s));
        assert_eq!(p.tracks[0].regions[0].notes.len(), before);
        assert!(!delete_selected(&mut p, &mut s));
    }
}
