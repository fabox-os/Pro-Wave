//! The effects of the effects crate: their controls gathered in named groups, ChromaVerb's
//! under a display of how long each part of the spectrum rings.

use gpui::{div, AnyElement, IntoElement, ParentElement, Styled};
use prowave_document::model::Insert;
use prowave_engine::FxKind;
use prowave_studio::fx_curves::{decay_at, hz_at};
use prowave_studio::fxp_common::{sections, side_chain_param};
use prowave_ui_kit::{dp, DpStyled};

use super::super::face::{Face, CELL_H};
use super::super::graph;
use crate::shell::canvas::{alpha, Area, Canvas, WHITE};

const WIDTH: f32 = 684.0;
const PAD: f32 = 12.0;
const GAP: f32 = 4.0;
/// The room inside a group's frame.
const INNER: f32 = WIDTH - 2.0 * PAD - 2.0 * 6.0 - 2.0;
const DISPLAY_H: f32 = 130.0;
/// The parameter that names ChromaVerb's room.
const ROOM: usize = 0;

/// The rows the controls of a group take.
fn rows(kind: FxKind, params: &[usize]) -> usize {
    let mut rows = 1;
    let mut used = 0.0;
    for &param in params {
        let w = Face::control_width(kind, param);
        if used > 0.0 && used + GAP + w > INNER {
            rows += 1;
            used = w;
        } else {
            used += if used > 0.0 { GAP + w } else { w };
        }
    }
    rows
}

pub(crate) fn size(insert: &Insert) -> (f32, f32) {
    let kind = insert.kind;
    let side = side_chain_param(kind);
    let groups: f32 = sections(kind)
        .iter()
        .map(|(_, params)| {
            let shown: Vec<usize> = params
                .iter()
                .copied()
                .filter(|&p| Some(p) != side)
                .collect();
            let rows = rows(kind, &shown) as f32;
            16.0 + rows * (CELL_H + GAP) + 10.0
        })
        .sum();
    let display = if kind == FxKind::ChromaVerb {
        DISPLAY_H + 8.0
    } else {
        0.0
    };
    (WIDTH, (groups + display + 2.0 * PAD).min(600.0))
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let kind = face.values.insert.kind;
    let side = side_chain_param(kind);
    let mut column = div().flex().flex_col().gap(dp(4.0)).p(dp(PAD));
    if kind == FxKind::ChromaVerb {
        column = column.child(display(face));
    }
    for (title, params) in sections(kind) {
        let mut row = div().flex().flex_wrap().gap(dp(GAP));
        for &param in params.iter().filter(|&&p| Some(p) != side) {
            row = row.child(face.control(param));
        }
        column = column.child(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .child(
                    div()
                        .h(dp(16.0))
                        .text_size(dp(10.5))
                        .text_color(face.accent)
                        .child(title),
                )
                .child(
                    div()
                        .px(dp(6.0))
                        .py(dp(3.0))
                        .rounded(dp(5.0))
                        .border_dp(1.0)
                        .border_color(face.theme.plugin_line)
                        .bg(face.theme.plugin_well)
                        .child(row),
                ),
        );
    }
    column.into_any_element()
}

/// ChromaVerb's display: the room's name and how long each part of the spectrum rings.
fn display(face: &Face) -> gpui::Stateful<gpui::Div> {
    let values = &face.values;
    let secs: Vec<f32> = (0..=60)
        .map(|i| decay_at(values, hz_at(i as f32 / 60.0)))
        .collect();
    let longest = secs.iter().copied().fold(0.5, f32::max);
    let room = face.text(ROOM, values.value(ROOM));
    let accent = face.accent;
    let paint = move |c: &mut Canvas, a: Area, theme: prowave_ui_kit::Theme| {
        graph::well(c, a, theme);
        let points: Vec<(f32, f32)> = secs
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let x = a.x + a.w * i as f32 / 60.0;
                (x, a.bottom() - 6.0 - (a.h - 34.0) * s / longest)
            })
            .collect();
        // Bars under the line, fading from low to high.
        for (i, &(x, y)) in points.iter().enumerate() {
            let fade = 0.55 - 0.35 * i as f32 / 60.0;
            c.rect(
                Area::new(x - 2.0, y, 4.0, a.bottom() - 4.0 - y),
                alpha(accent, fade),
            );
        }
        c.line(&points, 1.6, accent);
        c.text(a.x + 10.0, a.y + 16.0, 17.0, WHITE, &room);
        c.text_right(
            a.right() - 10.0,
            a.y + 14.0,
            11.0,
            theme.text_dim,
            &format!("{longest:.1} s"),
        );
    };
    graph::graph(
        face.id("display"),
        (WIDTH - 2.0 * PAD, DISPLAY_H),
        paint,
        [],
    )
}
