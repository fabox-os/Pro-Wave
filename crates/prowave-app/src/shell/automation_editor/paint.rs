//! The drawing of the Automation editor's lane: bar and value lines, the curve with its
//! handles, diamonds and points, the playhead and the value under the pointer.

use prowave_document::i18n::tr;
use prowave_document::model::{AutoPoint, AutoTarget, Project};
use prowave_studio::automation::{value_text, Drag};
use prowave_studio::automation_bezier as bezier;
use prowave_studio::automation_editor::{self as editor, Plot};
use prowave_ui_kit::Theme;

use super::{plot, track, CANVAS_H};
use crate::shell::canvas::{alpha, Area, Canvas, BLACK, WHITE};
use crate::shell::Shell;

pub(super) fn lane(shell: &mut Shell, c: &mut Canvas, theme: Theme, width: f32) {
    let Some(ti) = track(shell) else {
        return;
    };
    let p = &shell.session.project;
    let t = &p.tracks[ti];
    let target = editor::shown_target(t);
    let ed = &shell.session.ui.mixer.auto_editor;
    let plot = plot(ed, target, width);
    let area = Area::new(0.0, 0.0, width, CANVAS_H);
    c.rect(area, theme.editor_bg);
    grid(c, p, ti, &plot, theme);
    let colour = match target {
        AutoTarget::Volume => theme.editor_volume,
        AutoTarget::Pan => theme.editor_pan,
        AutoTarget::Fx { .. } | AutoTarget::Send { .. } | AutoTarget::Instrument { .. } => {
            theme.editor_param
        }
        AutoTarget::Position { .. } => theme.editor_position,
    };
    let points = t.auto.lane(target);
    if points.is_empty() {
        let text = tr("Click to add a point");
        let w = c.width_of(text, 12.0);
        c.text((width - w) / 2.0, CANVAS_H / 2.0, 12.0, theme.label, text);
    } else {
        curve(c, &plot, points, ed.drag, colour, theme);
    }
    c.layer(|c| {
        let x = plot.pos(p.position_beats, 0.0).0;
        if (0.0..=width).contains(&x) {
            c.rect(Area::new(x - 0.5, 0.0, 1.0, CANVAS_H), theme.playhead);
        }
        c.outline(area, 3.0, 1.0, alpha(BLACK, 0.8));
    });
    // The value under the pointer, beside it.
    let hover = shell
        .editor
        .hover
        .filter(|_| ed.drag.is_none() || shell.editor.press.is_some());
    if let Some((at, text)) = hover.and_then(|at| Some((at, plot.hint(p, ti, at)?))) {
        c.layer(|c| {
            let w = c.width_of(&text, 11.0) + 10.0;
            let x = (at.0 + 10.0).min(width - w).max(0.0);
            let y = (at.1 - 22.0).max(0.0);
            c.round(Area::new(x, y, w, 17.0), 4.0, theme.drag_label);
            c.text(x + 5.0, y + 8.5, 11.0, theme.text, &text);
        });
    }
}

/// The bar lines with their numbers and the lines of the values.
fn grid(c: &mut Canvas, p: &Project, ti: usize, plot: &Plot, theme: Theme) {
    let (from, span, width) = (plot.from, plot.span, plot.width);
    for bar in p.bars_in(from, from + span) {
        let x = plot.pos(bar.start, 0.0).0;
        if x < 0.0 || x > width {
            continue;
        }
        c.rect(Area::new(x, 0.0, 1.0, CANVAS_H), theme.grid_line);
        if span <= 128.0 || bar.bar0 % 4 == 0 {
            let number = (bar.bar0 + 1).to_string();
            c.text(x + 3.0, 8.0, 10.0, theme.label, &number);
        }
    }
    let t = &p.tracks[ti];
    for &m in editor::marks(plot.target) {
        let y = plot.pos(from, m).1;
        let line = if m == 0.0 {
            theme.grid_line
        } else {
            theme.grid_beat
        };
        c.rect(Area::new(0.0, y, width, 1.0), line);
        c.text_right(
            width - 4.0,
            y - 7.0,
            9.0,
            theme.label,
            &value_text(t, plot.target, m),
        );
    }
}

/// The curve with its handles, diamonds and points: only what is in view.
fn curve(
    c: &mut Canvas,
    plot: &Plot,
    points: &[AutoPoint],
    drag: Option<Drag>,
    colour: gpui::Rgba,
    theme: Theme,
) {
    let first = points.partition_point(|p| p.beat < plot.from);
    let last = points.partition_point(|p| p.beat <= plot.from + plot.span);
    // A stretch on each side, so that the line enters and leaves the view.
    let (first, last) = (first.saturating_sub(1), (last + 1).min(points.len()));
    let seen = &points[first..last.max(first)];
    let line = if seen.len() == points.len() {
        plot.line(points)
    } else {
        let mut line = plot.line(seen);
        // The ends run level only past the first and the last point of the lane.
        if first > 0 && !line.is_empty() {
            line.remove(0);
        }
        if last < points.len() {
            line.pop();
        }
        line
    };
    c.line(&line, 1.6, colour);
    let shown = |(x, y): (f32, f32)| {
        (-4.0..=plot.width + 4.0).contains(&x) && (-4.0..=CANVAS_H + 4.0).contains(&y)
    };
    let dot = |c: &mut Canvas, (x, y): (f32, f32), r: f32, fill| {
        c.round(Area::new(x - r, y - r, 2.0 * r, 2.0 * r), r, fill);
    };
    let crowded = seen.len() as f32 > plot.width / 3.0;
    c.layer(|c| {
        for i in first..last.saturating_sub(1) {
            let (a, b) = (&points[i], &points[i + 1]);
            if a.value == b.value {
                continue;
            }
            if a.handles.is_some() {
                let held = match drag {
                    Some(Drag::Bezier(k, which)) if k == i => Some(which),
                    _ => None,
                };
                for which in 0..2u8 {
                    let Some((beat, value)) = bezier::handle_at(a, b, which) else {
                        break;
                    };
                    let at = plot.pos(beat, value);
                    let end = if which == 0 { a } else { b };
                    c.line(&[plot.pos(end.beat, end.value), at], 1.0, colour);
                    let fill = if held == Some(which) { WHITE } else { colour };
                    c.round(Area::new(at.0 - 3.0, at.1 - 3.0, 6.0, 6.0), 1.0, fill);
                }
                continue;
            }
            // Diamonds of stretches too short to take would only hide the points.
            let room = plot.pos(b.beat, 0.0).0 - plot.pos(a.beat, 0.0).0;
            let Some((x, y)) = plot.handle(points, i).filter(|&h| shown(h) && room >= 9.0) else {
                continue;
            };
            let r = 3.5;
            let diamond = [(x, y - r), (x + r, y), (x, y + r), (x - r, y)];
            let bent = a.curve != 0.0 || drag == Some(Drag::Curve(i));
            c.polygon(&diamond, if bent { colour } else { theme.editor_bg });
            let outline = [diamond[0], diamond[1], diamond[2], diamond[3], diamond[0]];
            c.line(&outline, 1.0, colour);
        }
    });
    c.layer(|c| {
        for (i, a) in points.iter().enumerate().take(last).skip(first) {
            let at = plot.pos(a.beat, a.value);
            let held = drag == Some(Drag::Point(i));
            if !shown(at) || (crowded && !held) {
                continue;
            }
            dot(c, at, 4.5, alpha(BLACK, 0.8));
            dot(c, at, 3.5, if held { WHITE } else { colour });
        }
    });
}
