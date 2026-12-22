//! The signs written over a region: dynamics, hairpins, slurs, articulations and text, and
//! the fingering of notes.
use super::draw::curve;
use super::layout::{Item, NoteItem};
use super::view::Staves;
use super::{INK, SPACE};
use crate::model::{Articulation, ScoreSign, SignKind, DYNAMICS};
use egui::{pos2, vec2, Align2, FontId, Painter, Pos2, Rect, Stroke};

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
        .max_by_key(|n| (n.staff == super::Staff::Treble, n.step))
}

/// Draws one sign and returns the rectangle a right-click removes it in. `x_of` places a beat
/// of the region.
fn draw(
    g: &Painter,
    lay: &Staves,
    items: &[Item],
    sign: &ScoreSign,
    x_of: &impl Fn(f32) -> f32,
) -> Rect {
    let x = x_of(sign.beat);
    let end = x_of(sign.beat + sign.len.max(0.0));
    let top = lay.treble_bottom - 4.0 * SPACE;
    let note = note_at(items, sign.beat);
    let head = note.map_or(top, |n| lay.y(n.staff, n.step));
    let above = head.min(top) - 8.0;
    let below = lay.treble_bottom + 24.0;
    let stroke = Stroke::new(1.3, INK);
    let line = |a: Pos2, b: Pos2| {
        g.line_segment([a, b], stroke);
    };
    let text = |at: Pos2, size: f32, text: &str| {
        g.text(
            at,
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(size),
            INK,
        )
    };
    match &sign.kind {
        SignKind::Dynamic(d) => {
            let mark = DYNAMICS.get(usize::from(*d)).copied().unwrap_or("mf");
            text(pos2(x, below), 15.0, mark)
        }
        SignKind::Crescendo | SignKind::Decrescendo => {
            let open = sign.kind == SignKind::Crescendo;
            let (narrow, wide) = if open { (x, end) } else { (end, x) };
            line(pos2(narrow, below), pos2(wide, below - 5.0));
            line(pos2(narrow, below), pos2(wide, below + 5.0));
            Rect::from_min_max(pos2(x, below - 6.0), pos2(end, below + 6.0))
        }
        SignKind::Slur => {
            let last = note_at(items, sign.beat + sign.len).map_or(top, |n| lay.y(n.staff, n.step));
            let (a, b) = (pos2(x, head - 9.0), pos2(end, last - 9.0));
            let lift = a.y.min(b.y).min(top) - 10.0;
            let third = (b.x - a.x) / 4.0;
            curve(
                g,
                [a, pos2(a.x + third, lift), pos2(b.x - third, lift), b],
                stroke,
            );
            Rect::from_min_max(pos2(a.x, lift), pos2(b.x, lift + 12.0))
        }
        SignKind::Articulation(mark) => {
            let at = pos2(x, above);
            match mark {
                Articulation::Staccato => {
                    g.circle_filled(at, 2.0, INK);
                }
                Articulation::Accent => {
                    line(at + vec2(-5.0, -3.5), at + vec2(5.0, 0.0));
                    line(at + vec2(5.0, 0.0), at + vec2(-5.0, 3.5));
                }
                Articulation::Tenuto => line(at + vec2(-5.0, 0.0), at + vec2(5.0, 0.0)),
                Articulation::Marcato => {
                    line(at + vec2(-4.0, 3.0), at + vec2(0.0, -5.0));
                    line(at + vec2(0.0, -5.0), at + vec2(4.0, 3.0));
                }
                Articulation::Fermata => {
                    let r = SPACE;
                    curve(
                        g,
                        [
                            at + vec2(-r, 3.0),
                            at + vec2(-r, -r),
                            at + vec2(r, -r),
                            at + vec2(r, 3.0),
                        ],
                        stroke,
                    );
                    g.circle_filled(at + vec2(0.0, 1.0), 1.8, INK);
                }
            }
            Rect::from_center_size(at, vec2(12.0, 12.0))
        }
        SignKind::Text(t) => g.text(
            pos2(x, above - 14.0),
            Align2::LEFT_CENTER,
            t,
            FontId::proportional(13.0),
            INK,
        ),
    }
}

/// Draws the region's signs and the fingering; returns where each sign can be clicked.
pub(super) fn show(
    g: &Painter,
    lay: &Staves,
    items: &[Item],
    signs: &[ScoreSign],
    x_of: &impl Fn(f32) -> f32,
) -> Vec<Rect> {
    for item in items {
        let Item::Note(n) = item else { continue };
        let first = note_at(items, n.at).is_some_and(|top| top == *n);
        if n.score.finger == 0 {
            continue;
        }
        let y = lay.y(n.staff, n.step);
        // Above the top note of a chord, beside the others.
        let at = if first {
            pos2(x_of(n.at), y - 13.0)
        } else {
            pos2(x_of(n.at) - 14.0, y)
        };
        g.text(
            at,
            Align2::CENTER_CENTER,
            n.score.finger.to_string(),
            FontId::proportional(10.0),
            INK,
        );
    }
    signs.iter().map(|s| draw(g, lay, items, s, x_of)).collect()
}
