//! How the Score's written notes are engraved: the notes of a chord on one stem, two voices on
//! a staff where notes overlap, and beams over the eighths and sixteenths of a beat. The result
//! is a list of simple shapes that the editor and File > Print draw.
use crate::model::Beaming;
use crate::model::Forced;
pub use crate::score::Item;
use crate::score::NoteItem;
use crate::score::Staff;

const EPS: f32 = 1e-3;

/// Notes that start together and last as long, sharing a stem.
#[derive(Clone, Debug, PartialEq)]
pub struct Chord {
    pub staff: Staff,
    pub at: f32,
    /// The note value, in quarter notes.
    pub value: f32,
    /// 1 or 2.
    pub voice: u8,
    pub stem_up: bool,
    /// The written notes, lowest first.
    pub notes: Vec<NoteItem>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Engraving {
    /// Sorted by position.
    pub chords: Vec<Chord>,
    /// Indices into `chords` of the chords under each beam.
    pub beams: Vec<Vec<usize>>,
}

/// The diatonic step of the bottom line of a staff.
pub fn bottom_step(staff: Staff) -> i32 {
    match staff {
        Staff::Treble => 37, // E4
        Staff::Bass => 25,   // G2
    }
}

/// Where beams may start anew: every beat of each bar (a dotted quarter in compound meters).
/// `bars` holds the bar lines and `signature(i)` the time signature of bar `i`.
pub fn beat_groups(bars: &[f32], signature: impl Fn(usize) -> (u8, u8)) -> Vec<f32> {
    let mut out = Vec::new();
    for (i, pair) in bars.windows(2).enumerate() {
        let (num, den) = signature(i);
        let group = if den == 8 && num % 3 == 0 { 1.5 } else { 1.0 };
        let mut at = pair[0];
        while at < pair[1] - EPS && out.len() < 100_000 {
            out.push(at);
            at += group;
        }
    }
    out
}

fn flags(value: f32) -> u8 {
    if value <= 0.375 {
        2
    } else {
        u8::from(value <= 0.75 + EPS)
    }
}

/// Which of the sorted stretches starting at `starts` holds `at`.
fn holding(starts: &[f32], at: f32) -> usize {
    starts.partition_point(|s| *s <= at + EPS).saturating_sub(1)
}

/// The stem direction the user forced on one of the chord's notes.
fn forced_stem(c: &Chord) -> Option<bool> {
    c.notes.iter().find_map(|n| match n.score.stem {
        Forced::Up => Some(true),
        Forced::Down => Some(false),
        Forced::Auto => None,
    })
}

fn beaming(c: &Chord, wanted: Beaming) -> bool {
    c.notes.iter().any(|n| n.score.beam == wanted)
}

/// Groups the written notes into chords, voices and beams. `bars` are the bar lines and
/// `groups` the beat starts (see [`beat_groups`]).
pub fn engrave(items: &[Item], bars: &[f32], groups: &[f32]) -> Engraving {
    let mut notes: Vec<NoteItem> = items
        .iter()
        .filter_map(|i| match i {
            Item::Note(n) => Some(*n),
            Item::Rest(_) => None,
        })
        .collect();
    let staff_no = |s: Staff| u8::from(s == Staff::Bass);
    notes.sort_by(|a, b| {
        a.at.total_cmp(&b.at)
            .then(staff_no(a.staff).cmp(&staff_no(b.staff)))
            .then(a.value.total_cmp(&b.value))
            .then(a.step.cmp(&b.step))
    });
    let mut chords: Vec<Chord> = Vec::new();
    for n in notes {
        match chords.last_mut() {
            Some(c)
                if c.staff == n.staff
                    && (c.at - n.at).abs() < EPS
                    && (c.value - n.value).abs() < EPS =>
            {
                c.notes.push(n);
            }
            _ => chords.push(Chord {
                staff: n.staff,
                at: n.at,
                value: n.value,
                voice: 1,
                stem_up: true,
                notes: vec![n],
            }),
        }
    }
    // Of the chords that start together, the highest takes the first voice.
    let top = |c: &Chord| c.notes.last().map_or(0, |n| n.step);
    chords.sort_by(|a, b| {
        a.at.total_cmp(&b.at)
            .then(staff_no(a.staff).cmp(&staff_no(b.staff)))
            .then(top(b).cmp(&top(a)))
    });
    let mut busy = [[0.0f32; 2]; 2];
    let mut two_voices = std::collections::HashSet::new();
    for c in &mut chords {
        let until = &mut busy[usize::from(staff_no(c.staff))];
        c.voice = if until[0] <= c.at + EPS { 1 } else { 2 };
        until[usize::from(c.voice - 1)] = c.at + c.value;
        if c.voice == 2 {
            two_voices.insert((staff_no(c.staff), holding(bars, c.at)));
        }
    }
    for c in &mut chords {
        let middle = bottom_step(c.staff) + 4;
        let low = c.notes.first().map_or(middle, |n| n.step);
        let high = c.notes.last().map_or(middle, |n| n.step);
        c.stem_up = if two_voices.contains(&(staff_no(c.staff), holding(bars, c.at))) {
            c.voice == 1
        } else {
            // The note farthest from the middle line decides.
            middle - low > high - middle
        };
    }

    let mut beams: Vec<Vec<usize>> = Vec::new();
    for staff in [Staff::Treble, Staff::Bass] {
        for voice in [1, 2] {
            let mut run: Vec<usize> = Vec::new();
            for (i, c) in chords.iter().enumerate() {
                if c.staff != staff || c.voice != voice {
                    continue;
                }
                let unbeamed = beaming(c, Beaming::Unbeamed);
                let joins = run.last().is_some_and(|&last: &usize| {
                    let p: &Chord = &chords[last];
                    (p.at + p.value - c.at).abs() < EPS
                        && (beaming(c, Beaming::Beamed)
                            || holding(groups, p.at) == holding(groups, c.at))
                });
                if !joins || unbeamed || flags(c.value) == 0 {
                    if run.len() > 1 {
                        beams.push(std::mem::take(&mut run));
                    }
                    run.clear();
                }
                if flags(c.value) > 0 && !unbeamed {
                    run.push(i);
                }
            }
            if run.len() > 1 {
                beams.push(run);
            }
        }
    }
    // The chords under a beam point the same way.
    for beam in &beams {
        let middle = bottom_step(chords[beam[0]].staff) + 4;
        let sum: i32 = beam
            .iter()
            .flat_map(|&i| chords[i].notes.iter())
            .map(|n| n.step - middle)
            .sum();
        let up = if beam.iter().any(|&i| {
            let c = &chords[i];
            two_voices.contains(&(staff_no(c.staff), holding(bars, c.at)))
        }) {
            chords[beam[0]].voice == 1
        } else {
            sum < 0
        };
        let up = beam
            .iter()
            .find_map(|&i| forced_stem(&chords[i]))
            .unwrap_or(up);
        for &i in beam {
            chords[i].stem_up = up;
        }
    }
    for (i, c) in chords.iter_mut().enumerate() {
        if let Some(up) = forced_stem(c).filter(|_| !beams.iter().any(|b| b.contains(&i))) {
            c.stem_up = up;
        }
    }
    Engraving { chords, beams }
}

/// A shape of the engraving, in the caller's coordinates (y downwards).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prim {
    /// A note head; a half or longer note's is open.
    Head {
        at: (f32, f32),
        filled: bool,
    },
    Ledger {
        from: (f32, f32),
        to: (f32, f32),
    },
    Stem {
        from: (f32, f32),
        to: (f32, f32),
    },
    Flag {
        from: (f32, f32),
        to: (f32, f32),
    },
    /// A beam: a thick line.
    Beam {
        from: (f32, f32),
        to: (f32, f32),
        thickness: f32,
    },
    /// The dot of a dotted note.
    Dot {
        at: (f32, f32),
    },
}

struct Stem {
    x: f32,
    /// Where it leaves the head farthest from its end.
    from: f32,
    end: f32,
}

/// The shapes of the chords of `engraving` that start in `[range.0, range.1)`. `x_of` places a
/// beat, `y_of` a step of a staff, and `space` is the distance between two staff lines.
pub fn shapes(
    engraving: &Engraving,
    range: (f32, f32),
    x_of: impl Fn(f32) -> f32,
    y_of: impl Fn(Staff, i32) -> f32,
    space: f32,
) -> Vec<Prim> {
    let chords = &engraving.chords;
    // The chords are sorted by position: only those of the range are looked at.
    let first = chords.partition_point(|c| c.at < range.0 - EPS);
    let end = chords.partition_point(|c| c.at < range.1 - EPS).max(first);
    let mut out = Vec::new();
    let stem_dx = 0.58 * space;
    // One entry for each chord of the range.
    let mut stems: Vec<Option<Stem>> = Vec::with_capacity(end - first);
    for (ci, c) in chords.iter().enumerate().take(end).skip(first) {
        if c.notes.is_empty() {
            stems.push(None);
            continue;
        }
        let mut x = x_of(c.at);
        // A second voice whose head would sit on the first's moves aside.
        let collides = c.voice == 2
            && chords[..ci].iter().rev().take(4).any(|o| {
                o.voice == 1
                    && o.staff == c.staff
                    && (o.at - c.at).abs() < EPS
                    && o.notes
                        .iter()
                        .any(|a| c.notes.iter().any(|b| (a.step - b.step).abs() <= 1))
            });
        if collides {
            x += 1.35 * space;
        }
        let bottom = bottom_step(c.staff);
        // Of two heads a step apart, one goes to the other side of the stem.
        let mut order: Vec<&NoteItem> = c.notes.iter().collect();
        if !c.stem_up {
            order.reverse();
        }
        let mut previous: Option<(i32, bool)> = None;
        for n in order {
            let aside = previous.is_some_and(|(step, aside)| (n.step - step).abs() == 1 && !aside);
            previous = Some((n.step, aside));
            let shift = if aside { 2.0 * stem_dx } else { 0.0 };
            let hx = if c.stem_up { x + shift } else { x - shift } + f32::from(n.score.dx);
            let below = (n.step..bottom).filter(|s| (bottom - s) % 2 == 0);
            let above = (bottom + 9..=n.step).filter(|s| (s - bottom - 8) % 2 == 0);
            for step in below.chain(above) {
                let y = y_of(c.staff, step);
                out.push(Prim::Ledger {
                    from: (hx - space, y),
                    to: (hx + space, y),
                });
            }
            let y = y_of(c.staff, n.step) - f32::from(n.score.dy);
            out.push(Prim::Head {
                at: (hx, y),
                filled: c.value < 2.0,
            });
            if [0.75, 1.5, 3.0].iter().any(|d| (c.value - d).abs() < EPS) {
                out.push(Prim::Dot {
                    at: (hx + space, y - 0.22 * space),
                });
            }
        }
        if c.value >= 4.0 - EPS {
            stems.push(None);
            continue;
        }
        let ys = c
            .notes
            .iter()
            .map(|n| y_of(c.staff, n.step) - f32::from(n.score.dy));
        let x = x + c.notes.first().map_or(0.0, |n| f32::from(n.score.dx));
        let longer = c
            .notes
            .iter()
            .map(|n| n.score.stem_len)
            .max_by_key(|l| l.unsigned_abs())
            .map_or(0.0, f32::from);
        let (highest, lowest) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
        let middle = y_of(c.staff, bottom + 4);
        stems.push(Some(if c.stem_up {
            Stem {
                x: x + stem_dx,
                from: lowest,
                // Long enough to reach the middle line from notes far below it.
                end: ((highest - 3.4 * space).min(middle) - longer).min(lowest - space),
            }
        } else {
            Stem {
                x: x - stem_dx,
                from: highest,
                end: ((lowest + 3.4 * space).max(middle) + longer).max(highest + space),
            }
        }));
    }

    let mut beamed = vec![false; stems.len()];
    let has = |stems: &[Option<Stem>], i: usize| {
        i >= first && stems.get(i - first).is_some_and(Option::is_some)
    };
    for beam in &engraving.beams {
        // A beam's chords are in order: one that ends before the range or starts after it is
        // not in it.
        if beam.first().is_none_or(|&i| i >= end) || beam.last().is_none_or(|&i| i < first) {
            continue;
        }
        let ends: Vec<usize> = beam.iter().copied().filter(|&i| has(&stems, i)).collect();
        let (Some(&head), Some(&tail)) = (ends.first(), ends.last()) else {
            continue;
        };
        if ends.len() < 2 {
            continue;
        }
        let up = chords[head].stem_up;
        let (Some(a), Some(b)) = (&stems[head - first], &stems[tail - first]) else {
            continue;
        };
        let (x0, x1, y0) = (a.x, b.x, a.end);
        // A gentle slope, moved out until no stem is shorter than it would be alone.
        let rise = (b.end - a.end).clamp(-space, space);
        let slope = rise / (x1 - x0).max(1.0);
        let line = |x: f32| y0 + slope * (x - x0);
        let shift = ends
            .iter()
            .filter_map(|&i| stems[i - first].as_ref())
            .map(|s| s.end - line(s.x))
            .fold(0.0f32, |acc, d| if up { acc.min(d) } else { acc.max(d) });
        let line = |x: f32| line(x) + shift;
        for &i in &ends {
            beamed[i - first] = true;
            if let Some(s) = stems[i - first].as_mut() {
                s.end = line(s.x);
            }
        }
        let thickness = 0.5 * space;
        out.push(Prim::Beam {
            from: (x0, line(x0)),
            to: (x1, line(x1)),
            thickness,
        });
        // The second beam of the sixteenths, towards the heads.
        let inward = if up { 0.8 * space } else { -0.8 * space };
        for (k, &i) in ends.iter().enumerate() {
            if flags(chords[i].value) < 2 {
                continue;
            }
            let Some(x) = stems[i - first].as_ref().map(|s| s.x) else {
                continue;
            };
            let two = |j: Option<&usize>| j.is_some_and(|&j| flags(chords[j].value) >= 2);
            let previous = k.checked_sub(1).and_then(|k| ends.get(k));
            let next = ends.get(k + 1);
            let to = if two(next) {
                next.and_then(|&j| stems[j - first].as_ref()).map(|s| s.x)
            } else if two(previous) {
                None
            } else {
                // A lone sixteenth gets a stub towards its neighbour.
                Some(if next.is_some() {
                    x + 1.1 * space
                } else {
                    x - 1.1 * space
                })
            };
            if let Some(to) = to {
                out.push(Prim::Beam {
                    from: (x, line(x) + inward),
                    to: (to, line(to) + inward),
                    thickness,
                });
            }
        }
    }

    for (i, stem) in stems.iter().enumerate() {
        let Some(s) = stem else { continue };
        out.push(Prim::Stem {
            from: (s.x, s.from),
            to: (s.x, s.end),
        });
        if beamed[i] {
            continue;
        }
        let chord = &chords[first + i];
        let way = if chord.stem_up { 1.0 } else { -1.0 };
        for f in 0..flags(chord.value) {
            let y = s.end + way * f32::from(f) * 0.6 * space;
            out.push(Prim::Flag {
                from: (s.x, y),
                to: (s.x + 0.9 * space, y + way * 1.35 * space),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Note;

    fn n(start: f32, len: f32, pitch: u8) -> Note {
        Note {
            start,
            len,
            pitch,
            vel: 90,
            ..Note::default()
        }
    }

    fn engraved(notes: &[Note]) -> Engraving {
        let bars = [0.0, 4.0, 8.0];
        let items = crate::score::layout(notes, &bars, 0);
        engrave(&items, &bars, &beat_groups(&bars, |_| (4, 4)))
    }

    fn count(prims: &[Prim], want: fn(&Prim) -> bool) -> usize {
        prims.iter().filter(|p| want(p)).count()
    }

    fn drawn(e: &Engraving) -> Vec<Prim> {
        shapes(e, (0.0, 8.0), |b| b * 40.0, |_, s| -(s as f32) * 4.0, 8.0)
    }

    #[test]
    fn a_chord_shares_one_stem() {
        let e = engraved(&[n(0.0, 1.0, 64), n(0.0, 1.0, 67), n(0.0, 1.0, 72)]);
        assert_eq!(e.chords.len(), 1);
        let p = drawn(&e);
        assert_eq!(count(&p, |p| matches!(p, Prim::Head { .. })), 3);
        assert_eq!(count(&p, |p| matches!(p, Prim::Stem { .. })), 1);
    }

    #[test]
    fn eighths_are_beamed_beat_by_beat_without_flags() {
        let notes: Vec<Note> = (0..4).map(|k| n(k as f32 * 0.5, 0.5, 67 + k)).collect();
        let e = engraved(&notes);
        assert_eq!(e.beams, [vec![0, 1], vec![2, 3]]);
        let p = drawn(&e);
        assert_eq!(count(&p, |p| matches!(p, Prim::Beam { .. })), 2);
        assert_eq!(count(&p, |p| matches!(p, Prim::Flag { .. })), 0);
        // Every stem ends on its beam.
        for prim in &p {
            if let Prim::Stem { from, to } = prim {
                assert!((from.1 - to.1).abs() >= 3.0 * 8.0, "{from:?} {to:?}");
            }
        }
    }

    #[test]
    fn sixteenths_get_two_beams_and_a_lone_eighth_a_flag() {
        let notes: Vec<Note> = (0..4).map(|k| n(k as f32 * 0.25, 0.25, 72)).collect();
        let p = drawn(&engraved(&notes));
        // One primary beam and three pieces of the second.
        assert_eq!(count(&p, |p| matches!(p, Prim::Beam { .. })), 4);
        let p = drawn(&engraved(&[n(0.0, 0.5, 72)]));
        assert_eq!(count(&p, |p| matches!(p, Prim::Flag { .. })), 1);
        assert_eq!(count(&p, |p| matches!(p, Prim::Beam { .. })), 0);
    }

    #[test]
    fn overlapping_notes_take_two_voices_with_opposite_stems() {
        // A half note held under two quarters.
        let e = engraved(&[n(0.0, 2.0, 64), n(0.0, 1.0, 76), n(1.0, 1.0, 77)]);
        let voices: Vec<(u8, bool)> = e.chords.iter().map(|c| (c.voice, c.stem_up)).collect();
        assert_eq!(voices, [(1, true), (2, false), (1, true)]);
        // Without the overlap the high note points down on its own.
        let e = engraved(&[n(0.0, 1.0, 76)]);
        assert!(!e.chords[0].stem_up);
    }

    #[test]
    fn compound_meters_beam_in_threes() {
        let bars = [0.0, 3.0];
        let notes: Vec<Note> = (0..6).map(|k| n(k as f32 * 0.5, 0.5, 67)).collect();
        let items = crate::score::layout(&notes, &bars, 0);
        let e = engrave(&items, &bars, &beat_groups(&bars, |_| (6, 8)));
        assert_eq!(e.beams, [vec![0, 1, 2], vec![3, 4, 5]]);
    }
}

#[cfg(test)]
mod forced_tests {
    use super::*;
    use crate::model::Note;

    fn engraved(notes: &[Note]) -> Engraving {
        let bars = [0.0, 4.0];
        let items = crate::score::layout(notes, &bars, 0);
        engrave(&items, &bars, &beat_groups(&bars, |_| (4, 4)))
    }

    #[test]
    fn forced_stems_and_beams_are_drawn_as_asked() {
        let mut notes: Vec<Note> = (0..4)
            .map(|i| Note {
                start: i as f32 * 0.5,
                len: 0.5,
                pitch: 72,
                vel: 90,
                ..Default::default()
            })
            .collect();
        let auto = engraved(&notes);
        assert_eq!(auto.beams.len(), 2);
        assert!(!auto.chords[0].stem_up);
        notes[0].score.stem = Forced::Up;
        let forced = engraved(&notes);
        assert!(forced.chords[0].stem_up && forced.chords[1].stem_up);
        // Beamed joins the third eighth to the second, across the beat.
        notes[2].score.beam = Beaming::Beamed;
        assert_eq!(engraved(&notes).beams, [vec![0, 1, 2, 3]]);
        notes[2].score.beam = Beaming::Unbeamed;
        assert_eq!(engraved(&notes).beams, [vec![0, 1]]);
    }
}
