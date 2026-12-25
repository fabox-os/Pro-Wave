//! What the Event list's Edit and Functions menus do to events: delete, cut, copy and paste,
//! quantize, delete duplicates, remove overlaps and legato.
use crate::event_edit::{At, Source};
use crate::model::{Control, Note, Project, Region, SYSEX_BYTE};

/// Starts closer than this (beats) are the same place.
const SAME: f32 = 1e-4;
/// The most events a paste adds.
const MOST_PASTED: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Note(Note),
    /// The control of a row (the bytes of a SysEx message are several).
    Controls(Vec<Control>),
}

/// Copied events, each with its beats after the earliest one.
pub type Copied = Vec<(f64, Item)>;

fn region(p: &Project, (t, r): (usize, usize)) -> Option<&Region> {
    p.tracks.get(t)?.regions.get(r)
}

fn region_mut(p: &mut Project, (t, r): (usize, usize)) -> Option<&mut Region> {
    p.tracks.get_mut(t)?.regions.get_mut(r)
}

/// The regions that `selected` has events in.
fn regions_of(selected: &[At]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = selected.iter().map(|at| at.0).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Which notes and controls of region `of` are in `selected`.
fn indices(selected: &[At], of: (usize, usize)) -> (Vec<usize>, Vec<usize>) {
    let (mut notes, mut controls) = (Vec::new(), Vec::new());
    for (_, source) in selected.iter().filter(|at| at.0 == of) {
        match *source {
            Source::Note(i) => notes.push(i),
            Source::Control(first, count) => controls.extend(first..first.saturating_add(count)),
        }
    }
    for list in [&mut notes, &mut controls] {
        list.sort_unstable();
        list.dedup();
    }
    (notes, controls)
}

/// Removes `items` from the list, the indices sorted.
fn remove_all<T>(list: &mut Vec<T>, items: &[usize]) -> usize {
    let mut removed = 0;
    for &i in items.iter().rev() {
        if i < list.len() {
            list.remove(i);
            removed += 1;
        }
    }
    removed
}

/// Deletes the selected events. Returns how many notes and controls went.
pub fn delete(p: &mut Project, selected: &[At]) -> usize {
    let mut removed = 0;
    for of in regions_of(selected) {
        let (notes, controls) = indices(selected, of);
        if let Some(r) = region_mut(p, of) {
            removed += remove_all(&mut r.notes, &notes);
            removed += remove_all(&mut r.controls, &controls);
        }
    }
    removed
}

pub fn copy(p: &Project, selected: &[At]) -> Copied {
    let mut out = Copied::new();
    for &(of, source) in selected {
        let Some(r) = region(p, of) else { continue };
        let origin = p.region_start_beats(r);
        match source {
            Source::Note(i) => {
                if let Some(&n) = r.notes.get(i) {
                    out.push((origin + f64::from(n.start), Item::Note(n)));
                }
            }
            Source::Control(first, count) => {
                let end = first.saturating_add(count).min(r.controls.len());
                if let Some(c) = r.controls.get(first..end).filter(|c| !c.is_empty()) {
                    out.push((origin + f64::from(c[0].start), Item::Controls(c.to_vec())));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    if let Some(first) = out.first().map(|e| e.0) {
        out.iter_mut().for_each(|e| e.0 -= first);
    }
    out
}

/// Puts the copied events into region `into` from beat `at` of the song, and returns their rows.
pub fn paste(p: &mut Project, into: (usize, usize), at: f64, copied: &Copied) -> Vec<At> {
    let Some(origin) = region(p, into).map(|r| p.region_start_beats(r)) else {
        return Vec::new();
    };
    let Some(r) = region_mut(p, into) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (offset, item) in copied.iter().take(MOST_PASTED) {
        let start = (at + offset - origin).max(0.0) as f32;
        match item {
            Item::Note(n) => {
                rows.push((into, Source::Note(r.notes.len())));
                r.notes.push(Note { start, ..*n });
            }
            Item::Controls(c) => {
                rows.push((into, Source::Control(r.controls.len(), c.len())));
                r.controls.extend(c.iter().map(|c| Control { start, ..*c }));
            }
        }
    }
    rows
}

/// Moves the selected events to the nearest line of a grid of `grid` beats of their region.
pub fn quantize(p: &mut Project, selected: &[At], grid: f32) -> usize {
    if grid.is_nan() || grid <= SAME {
        return 0;
    }
    let snap = |start: f32| ((start / grid).round() * grid).max(0.0);
    let mut moved = 0;
    for of in regions_of(selected) {
        let (notes, controls) = indices(selected, of);
        let Some(r) = region_mut(p, of) else { continue };
        for &i in &notes {
            if let Some(n) = r.notes.get_mut(i) {
                moved += usize::from((snap(n.start) - n.start).abs() > SAME);
                n.start = snap(n.start);
            }
        }
        for &i in &controls {
            if let Some(c) = r.controls.get_mut(i) {
                moved += usize::from((snap(c.start) - c.start).abs() > SAME);
                c.start = snap(c.start);
            }
        }
    }
    moved
}

/// Removes events of region `of` that repeat another at the same place: notes of the same
/// pitch and channel, controllers of the same number, value and channel.
pub fn delete_duplicates(p: &mut Project, of: (usize, usize)) -> usize {
    let Some(r) = region_mut(p, of) else {
        return 0;
    };
    let before = r.notes.len() + r.controls.len();
    let mut seen = std::collections::HashSet::new();
    let place = |start: f32| (start / SAME).round() as i64;
    r.notes
        .retain(|n| seen.insert((place(n.start), n.pitch, n.chan)));
    let mut seen = std::collections::HashSet::new();
    r.controls.retain(|c| {
        // The bytes of a SysEx message repeat by nature.
        c.num == SYSEX_BYTE || seen.insert((place(c.start), c.num, c.val, c.chan))
    });
    before - r.notes.len() - r.controls.len()
}

/// Cuts each note of region `of` short of the next one of its pitch and channel.
pub fn remove_overlaps(p: &mut Project, of: (usize, usize)) -> usize {
    let Some(r) = region_mut(p, of) else {
        return 0;
    };
    let mut order: Vec<usize> = (0..r.notes.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&r.notes[a], &r.notes[b]);
        (a.pitch, a.chan)
            .cmp(&(b.pitch, b.chan))
            .then(a.start.total_cmp(&b.start))
    });
    let mut cut = 0;
    for pair in order.windows(2) {
        let next = r.notes[pair[1]];
        let n = &mut r.notes[pair[0]];
        let room = next.start - n.start;
        if (n.pitch, n.chan) == (next.pitch, next.chan) && room > SAME && n.len > room {
            n.len = room;
            cut += 1;
        }
    }
    cut
}

/// Holds each selected note until the next note of its region starts.
pub fn legato(p: &mut Project, selected: &[At]) -> usize {
    let mut changed = 0;
    for of in regions_of(selected) {
        let (notes, _) = indices(selected, of);
        let Some(r) = region_mut(p, of) else { continue };
        let mut starts: Vec<f32> = r.notes.iter().map(|n| n.start).collect();
        starts.sort_by(f32::total_cmp);
        for &i in &notes {
            let Some(n) = r.notes.get_mut(i) else {
                continue;
            };
            let next = starts.partition_point(|&s| s <= n.start + SAME);
            if let Some(&s) = starts.get(next) {
                changed += usize::from((n.len - (s - n.start)).abs() > SAME);
                n.len = s - n.start;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f32, len: f32, pitch: u8) -> Note {
        Note {
            start,
            len,
            pitch,
            vel: 90,
            ..Note::default()
        }
    }

    fn project(notes: Vec<Note>) -> Project {
        let mut p = Project::demo();
        let r = &mut p.tracks[0].regions[0];
        r.notes = notes;
        r.controls = vec![
            Control {
                start: 0.5,
                num: 1,
                val: 5,
                chan: 0,
            },
            Control {
                start: 0.5,
                num: 1,
                val: 5,
                chan: 0,
            },
        ];
        p
    }

    const OF: (usize, usize) = (0, 0);

    #[test]
    fn events_are_deleted_copied_and_pasted() {
        let mut p = project(vec![
            note(1.0, 0.5, 60),
            note(2.0, 0.5, 62),
            note(3.0, 0.5, 64),
        ]);
        let selected = [
            (OF, Source::Note(2)),
            (OF, Source::Note(0)),
            (OF, Source::Control(1, 1)),
        ];
        let copied = copy(&p, &selected);
        assert_eq!(copied.len(), 3);
        assert_eq!(copied[0].0, 0.0);
        assert_eq!(delete(&mut p, &selected), 3);
        let r = &p.tracks[0].regions[0];
        assert_eq!((r.notes.len(), r.controls.len()), (1, 1));
        assert_eq!(r.notes[0].pitch, 62);
        let origin = p.region_start_beats(r);
        let rows = paste(&mut p, OF, origin + 8.0, &copied);
        assert_eq!(rows.len(), 3);
        let r = &p.tracks[0].regions[0];
        // The control was first (0.5), then the notes at 1 and 3.
        assert_eq!(r.controls[1].start, 8.0);
        let starts: Vec<f32> = r.notes.iter().map(|n| n.start).collect();
        assert_eq!(starts, [2.0, 8.5, 10.5]);
    }

    #[test]
    fn events_are_quantized_tidied_and_held() {
        let mut p = project(vec![
            note(1.1, 2.0, 60),
            note(2.0, 0.5, 60),
            note(2.0, 0.5, 60),
            note(3.9, 0.5, 64),
        ]);
        assert_eq!(quantize(&mut p, &[(OF, Source::Note(0))], 1.0), 1);
        assert_eq!(p.tracks[0].regions[0].notes[0].start, 1.0);
        assert_eq!(quantize(&mut p, &[(OF, Source::Note(3))], 0.0), 0);
        assert_eq!(delete_duplicates(&mut p, OF), 2, "a note and a control");
        assert_eq!(remove_overlaps(&mut p, OF), 1);
        assert_eq!(p.tracks[0].regions[0].notes[0].len, 1.0);
        let all = [(OF, Source::Note(1)), (OF, Source::Note(2))];
        assert_eq!(legato(&mut p, &all), 1);
        let len = p.tracks[0].regions[0].notes[1].len;
        assert!((len - 1.9).abs() < 1e-6, "{len}");
    }
}
