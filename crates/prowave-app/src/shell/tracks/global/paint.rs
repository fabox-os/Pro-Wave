//! The lanes of the global tracks: their blocks, the tempo line and the playhead. Only what is
//! in view is painted.

use gpui::Rgba;
use prowave_document::waker::Waker;
use prowave_studio::arrangement_track::Drop;
use prowave_studio::tempo_track;
use prowave_ui_kit::{Metrics, Theme};

use super::pointer::{self, Hit};
use super::{movie, rows, Across, Lane};
use crate::shell::canvas::{alpha, colour, Area, Canvas, WHITE};
use crate::shell::Shell;

const YELLOW: Rgba = Rgba {
    r: 1.0,
    g: 1.0,
    b: 0.0,
    a: 1.0,
};
/// Size of the names written in blocks.
const BLOCK_TEXT: f32 = 12.0;

pub(super) fn lanes(shell: &mut Shell, c: &mut Canvas, theme: Theme, m: &Metrics, waker: &Waker) {
    let all = rows(&shell.session.ui, m);
    let seen = c.seen();
    let width = seen.right();
    let a = Across::of(shell, width);
    let playhead = a.x_of(shell.session.project.position_beats);
    for (lane, top, height) in all {
        let area = Area::new(0.0, top, width, height);
        c.layer(|c| {
            c.clip(area.intersect(&seen), |c| {
                c.rect(area, theme.grid);
                match lane {
                    Lane::Arrangement => arrangement(shell, c, theme, a, area),
                    Lane::Marker => markers(shell, c, a, area),
                    Lane::Movie => movie::paint(shell, c, theme, a, area, waker),
                    Lane::Chord => chords(shell, c, theme, a, area),
                    Lane::Signature => signatures(shell, c, theme, a, area),
                    Lane::Tempo => tempo(shell, c, theme, a, area),
                }
            });
        });
        c.layer(|c| {
            if (0.0..=width).contains(&playhead) {
                c.rect(Area::new(playhead - 0.5, top, 1.0, height), theme.playhead);
            }
            c.rect(
                Area::new(0.0, top + height - 1.0, width, 1.0),
                theme.header_line,
            );
        });
    }
}

/// The text of a block, kept inside it and the view.
fn label(c: &mut Canvas, block: Area, view: f32, x0: f32, inset: f32, text: &str) {
    let inner = Area::new(block.x + 1.0, block.y + 1.0, block.w - 2.0, block.h - 2.0)
        .intersect(&Area::new(0.0, block.y, view, block.h));
    let x = x0.max(0.0) + inset;
    if !inner.empty() && x + 10.0 < block.right() {
        c.clip(inner.intersect(&c.seen()), |c| {
            c.text(x, block.y + block.h / 2.0, BLOCK_TEXT, WHITE, text);
        });
    }
}

/// The block between `x0` and `x1` in the lane, or `None` when none of it shows.
fn block(area: Area, x0: f32, x1: f32) -> Option<Area> {
    (x1 >= 0.0 && x0 <= area.w).then(|| Area::new(x0, area.y + 2.0, x1 - x0, area.h - 4.0))
}

fn arrangement(shell: &Shell, c: &mut Canvas, theme: Theme, a: Across, area: Area) {
    let p = &shell.session.project;
    let selected = shell.session.ui.arrangement.selected;
    for (i, x0, x1) in pointer::sections(p, a) {
        let Some(face) = block(area, x0 + 0.5, x1 - 0.5) else {
            continue;
        };
        let s = &p.arrangement[i];
        let lit = selected == Some(i);
        c.round(
            face,
            3.0,
            alpha(colour(s.color), if lit { 1.0 } else { 0.7 }),
        );
        if lit {
            c.outline(face, 3.0, 1.5, WHITE);
        }
        label(c, face, area.w, x0, 6.0, &s.name);
    }
    // Where a dragged section would land.
    let gesture = shell.tracks.global.gesture.as_ref();
    match gesture.and_then(|g| g.drop) {
        Some(Drop::Swap(j)) => {
            if let Some((_, x0, x1)) = pointer::sections(p, a).nth(j) {
                let over = Area::new(x0, area.y + 1.0, x1 - x0, area.h - 2.0);
                c.outline(over, 3.0, 2.0, YELLOW);
            }
        }
        Some(Drop::Move(to) | Drop::Copy(to)) => {
            let x = a.x_of(p.bar_to_beats(f64::from(to)));
            c.rect(Area::new(x - 1.0, area.y, 2.0, area.h), YELLOW);
        }
        None => {}
    }
    let _ = theme;
}

fn markers(shell: &Shell, c: &mut Canvas, a: Across, area: Area) {
    let p = &shell.session.project;
    let current = p.marker_at(p.position_beats);
    for (i, x0, x1) in pointer::markers(p, a) {
        let Some(face) = block(area, x0, x1) else {
            continue;
        };
        let m = &p.markers[i];
        let full = colour(m.color);
        let fill = if current == Some(i) {
            full
        } else {
            alpha(full, 0.7)
        };
        c.round(face, 3.0, fill);
        c.rect(Area::new(x0 - 0.75, area.y, 1.5, area.h), full);
        label(c, face, area.w, x0, 5.0, &m.name);
    }
}

fn chords(shell: &Shell, c: &mut Canvas, theme: Theme, a: Across, area: Area) {
    let p = &shell.session.project;
    let selected = shell.session.ui.chords.selected;
    let flats = p.spells_flats();
    for (i, x0, x1) in pointer::chords_across(p, a) {
        let Some(face) = block(area, x0, x1) else {
            continue;
        };
        let fill = if selected == Some(i) {
            theme.chord_block_selected
        } else {
            theme.chord_block
        };
        c.round(face, 3.0, fill);
        c.rect(Area::new(x0, face.y, 1.5, face.h), theme.text);
        label(c, face, area.w, x0, 5.0, &p.chords[i].name(flats));
    }
}

fn signatures(shell: &Shell, c: &mut Canvas, theme: Theme, a: Across, area: Area) {
    let p = &shell.session.project;
    for (b, x0, x1) in pointer::signatures(p, a) {
        let Some(face) = block(area, x0, x1) else {
            continue;
        };
        c.round(face, 3.0, theme.signature_block);
        c.rect(
            Area::new(x0 - 0.75, area.y, 1.5, area.h),
            theme.signature_edge,
        );
        label(c, face, area.w, x0, 5.0, &format!("{}/{}", b.num, b.den));
    }
}

/// Each tempo holds until the next change, or on a tempo curve moves in a straight line to it.
fn tempo(shell: &mut Shell, c: &mut Canvas, theme: Theme, a: Across, area: Area) {
    let scale = pointer::tempo_scale(shell, area.y, area.h);
    let p = &shell.session.project;
    let points = p.tempo_points();
    let seen = tempo_track::in_view(&points, a.beat_of(0.0), a.beat_of(a.width));
    let at = |i: usize| (a.x_of(points[i].beat), scale.y_of(points[i].bpm));
    let fill = alpha(theme.tempo_line, 0.2);
    let mut line = Vec::with_capacity(seen.len() * 2 + 1);
    for i in seen.clone() {
        let from = at(i);
        line.push(from);
        let to = match points.get(i + 1) {
            Some(_) if points[i].ramp => at(i + 1),
            Some(_) => (at(i + 1).0, from.1),
            None => (a.width + 1.0, from.1),
        };
        // A curve goes straight on to the next point, which starts the next stretch.
        if to.1 == from.1 || i + 1 == seen.end {
            line.push(to);
        }
        c.polygon(
            &[from, to, (to.0, area.bottom()), (from.0, area.bottom())],
            fill,
        );
    }
    c.line(&line, 1.5, theme.tempo_line);
    let global = &shell.tracks.global;
    let dragged = shell.session.ui.tracks.global.tempo_drag;
    c.layer(|c| {
        for i in seen {
            let (x, y) = at(i);
            if x < -POINT || x > a.width + POINT {
                continue;
            }
            let hot = dragged == Some(i) || global.hot == Some((Lane::Tempo, Hit::Tempo(i)));
            let r = if hot { 4.5 } else { 3.5 };
            c.round(
                Area::new(x - r, y - r, 2.0 * r, 2.0 * r),
                r,
                theme.tempo_line,
            );
            if hot {
                // Above the point, or below it when that would leave the lane.
                let above = y - 11.0;
                let ty = if above - 7.0 < area.y { y + 9.0 } else { above };
                c.text(x + 6.0, ty, 11.0, WHITE, &format!("{:.0}", points[i].bpm));
            }
        }
    });
}

const POINT: f32 = 6.0;
