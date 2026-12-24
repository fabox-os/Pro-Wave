//! The signs written over a region: dynamics, hairpins, slurs, articulations and text, and
//! the fingering of notes.
use super::layout::{Item, NoteItem};
use super::marks::{Align, Ink, Marks, Shape};
use super::view::Staves;
use super::{Staff, SPACE};
use crate::model::{Articulation, ScoreSign, SignKind, DYNAMICS};
use crate::piano_roll::Area;

/// How wide and tall a text of a size is, in points.
pub type Measure<'a> = dyn FnMut(&str, f32) -> (f32, f32) + 'a;

/// The highest written note starting at `beat`.
fn note_at(items: &[Item], beat: f32) -> Option<NoteItem> {
    let at = items.partition_point(|i| i.at() < beat - 0.01);
    items[at..]
        .iter()
        .take_while(|i| i.at() <= beat + 0.01)
        .filter_map(|i| match i {
            Item::Note(n) => Some(*n),
            Item::Rest(_) => None,
        })
        .max_by_key(|n| (n.staff == Staff::Treble, n.step))
}

/// Draws one sign and returns the rectangle a right-click removes it in. `x_of` places a beat
/// of the region.
fn draw(
    m: &mut Marks,
    measure: &mut Measure<'_>,
    lay: &Staves,
    items: &[Item],
    sign: &ScoreSign,
    x_of: &impl Fn(f32) -> f32,
) -> Area {
    let x = x_of(sign.beat);
    let end = x_of(sign.beat + sign.len.max(0.0));
    let top = lay.treble_bottom - 4.0 * SPACE;
    let note = note_at(items, sign.beat);
    let head = note.map_or(top, |n| lay.y(n.staff, n.step));
    let above = head.min(top) - 8.0;
    let below = lay.treble_bottom + 24.0;
    let mut text = |m: &mut Marks, at: (f32, f32), align: Align, size: f32, text: &str| {
        let (w, h) = measure(text, size);
        m.text(at, align, size, text.to_string(), Ink::Note);
        let left = match align {
            Align::LeftCenter => at.0,
            _ => at.0 - w / 2.0,
        };
        Area::new(left, at.1 - h / 2.0, w, h)
    };
    match &sign.kind {
        SignKind::Dynamic(d) => {
            let mark = DYNAMICS.get(usize::from(*d)).copied().unwrap_or("mf");
            text(m, (x, below), Align::Center, 15.0, mark)
        }
        SignKind::Crescendo | SignKind::Decrescendo => {
            let open = sign.kind == SignKind::Crescendo;
            let (narrow, wide) = if open { (x, end) } else { (end, x) };
            m.line((narrow, below), (wide, below - 5.0), 1.3, Ink::Note);
            m.line((narrow, below), (wide, below + 5.0), 1.3, Ink::Note);
            Area::new(x, below - 6.0, end - x, 12.0)
        }
        SignKind::Slur => {
            let last = note_at(items, sign.beat + sign.len).map_or(top, |n| lay.y(n.staff, n.step));
            let (a, b) = ((x, head - 9.0), (end, last - 9.0));
            let lift = a.1.min(b.1).min(top) - 10.0;
            let third = (b.0 - a.0) / 4.0;
            m.curve([a, (a.0 + third, lift), (b.0 - third, lift), b], 1.3);
            Area::new(a.0, lift, b.0 - a.0, 12.0)
        }
        SignKind::Articulation(mark) => {
            let at = (x, above);
            articulation(m, at, *mark);
            Area::new(at.0 - 6.0, at.1 - 6.0, 12.0, 12.0)
        }
        SignKind::Text(t) => text(m, (x, above - 14.0), Align::LeftCenter, 13.0, t),
    }
}

fn articulation(m: &mut Marks, (x, y): (f32, f32), mark: Articulation) {
    let mut line = |a: (f32, f32), b: (f32, f32)| {
        m.line((x + a.0, y + a.1), (x + b.0, y + b.1), 1.3, Ink::Note);
    };
    match mark {
        Articulation::Staccato => m.dot((x, y), 2.0),
        Articulation::Accent => {
            line((-5.0, -3.5), (5.0, 0.0));
            line((5.0, 0.0), (-5.0, 3.5));
        }
        Articulation::Tenuto => line((-5.0, 0.0), (5.0, 0.0)),
        Articulation::Marcato => {
            line((-4.0, 3.0), (0.0, -5.0));
            line((0.0, -5.0), (4.0, 3.0));
        }
        Articulation::Fermata => {
            let r = SPACE;
            m.curve(
                [
                    (x - r, y + 3.0),
                    (x - r, y - r),
                    (x + r, y - r),
                    (x + r, y + 3.0),
                ],
                1.3,
            );
            m.add(
                Shape::Circle {
                    at: (x, y + 1.0),
                    radius: 1.8,
                },
                Ink::Note,
            );
        }
    }
}

/// Draws the region's signs and the fingering; returns where each sign can be clicked.
pub fn show(
    m: &mut Marks,
    measure: &mut Measure<'_>,
    lay: &Staves,
    items: &[Item],
    signs: &[&ScoreSign],
    x_of: &impl Fn(f32) -> f32,
) -> Vec<Area> {
    for item in items {
        let Item::Note(n) = item else { continue };
        if n.score.finger == 0 {
            continue;
        }
        let first = note_at(items, n.at).is_some_and(|top| top == *n);
        let y = lay.y(n.staff, n.step);
        // Above the top note of a chord, beside the others.
        let at = if first {
            (x_of(n.at), y - 13.0)
        } else {
            (x_of(n.at) - 14.0, y)
        };
        m.text(
            at,
            Align::Center,
            10.0,
            n.score.finger.to_string(),
            Ink::Note,
        );
    }
    signs
        .iter()
        .map(|s| draw(m, measure, lay, items, s, x_of))
        .collect()
}
