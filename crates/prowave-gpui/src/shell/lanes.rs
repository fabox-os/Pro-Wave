//! What is painted along the song: the empty lanes with their grid, and the ruler's numbers,
//! markers, cycle range and playhead.

use gpui::{
    canvas, div, AnyElement, Div, InteractiveElement, IntoElement, ParentElement, Styled, Window,
};
use prowave_ui_kit::{dp, Painter};

use super::{tracks, Look};

pub(super) fn lanes(look: &Look) -> Div {
    let t = look.theme;
    let p = look.project();
    let ppb = tracks::beat_width(look.session);
    let rows = tracks::rows(look.session);
    let height = rows.last().map_or(0.0, |&(_, top, h)| top + h);
    let length = tracks::song_beats(look.session);
    let grid = look.view().view.grid;
    let playhead = p.position_beats as f32 * ppb;
    let bars = p.bars_in(0.0, length);
    let paint = canvas(
        |_, _, _| (),
        move |bounds, (), window: &mut Window, _| {
            // Only what shows: the song is far wider than the area.
            let seen = window.content_mask().bounds;
            let point = f32::from(window.rem_size()) / 16.0;
            let from = f32::from(seen.origin.x - bounds.origin.x).max(0.0) / point;
            let to = from + f32::from(seen.size.width) / point;
            let mut painter = Painter::new(window, bounds);
            let (_, h) = painter.size();
            for bar in bars.iter().filter(|_| grid) {
                let start = bar.start as f32 * ppb;
                if start > to {
                    break;
                }
                let beat = bar.unit as f32 * ppb;
                // Beat lines where they are far enough apart to tell.
                let beats = if beat >= 8.0 { bar.num } else { 1 };
                for i in 0..beats {
                    let x = start + f32::from(i) * beat;
                    if x >= from - 1.0 && x <= to {
                        let color = if i == 0 { t.grid_line } else { t.grid_beat };
                        painter.rect(x, 0.0, 1.0, h, color);
                    }
                }
            }
            for &(_, top, height) in &rows {
                painter.rect(from, top + height - 1.0, to - from, 1.0, t.split);
            }
            painter.rect(playhead, 0.0, 1.0, h, t.playhead);
        },
    )
    .size_full();
    div()
        .debug_selector(|| "lanes".to_string())
        .h_full()
        .w(dp(length as f32 * ppb))
        .min_h(dp(height))
        .child(paint)
}

/// A line of text on the ruler, `x` points from its left edge.
fn label(x: f32, y: f32, color: gpui::Rgba, text: impl Into<gpui::SharedString>) -> Div {
    div()
        .absolute()
        .left(dp(x))
        .top(dp(y))
        .whitespace_nowrap()
        .text_size(dp(10.0))
        .text_color(color)
        .child(text.into())
}

/// The ruler's contents: the ticks and cycle range painted, the numbers and markers as text.
pub(super) fn ruler_marks(look: &Look) -> Vec<AnyElement> {
    let (t, m) = (look.theme, look.m);
    let p = look.project();
    let ppb = tracks::beat_width(look.session);
    let along = tracks::scrolled_along(look);
    let width = look.layout.main_w.max(1.0);
    let bars = p.bars_in(
        f64::from(along / ppb),
        f64::from((along + width.max(2000.0)) / ppb),
    );
    let bar_w = look.view().tracks.bar_w;
    // Numbers thin out when the song is zoomed out.
    let mut step = 1u32;
    while step as f32 * bar_w < 40.0 && step < 4096 {
        step *= 2;
    }
    let mut marks: Vec<AnyElement> = Vec::new();
    let cycle = p
        .cycle
        .then_some((p.cycle_start as f32 * ppb, p.cycle_end as f32 * ppb));
    let playhead = p.position_beats as f32 * ppb;
    let ticks: Vec<(f32, bool)> = bars
        .iter()
        .map(|b| (b.start as f32 * ppb - along, b.bar0 % step == 0))
        .collect();
    let paint = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let mut painter = Painter::new(window, bounds);
            let (w, _) = painter.size();
            painter.rect(0.0, 0.0, w, m.ruler_h, t.ruler);
            painter.rect(0.0, m.ruler_h, w, m.marker_h, t.marker_lane);
            if let Some((from, to)) = cycle {
                painter.round(
                    from - along,
                    2.0,
                    to - from,
                    m.ruler_h - 4.0,
                    2.0,
                    t.solo_on,
                );
            }
            for &(x, numbered) in &ticks {
                let top = if numbered { 0.0 } else { m.ruler_h - 4.0 };
                painter.rect(x, top, 1.0, m.ruler_h - top, t.ruler_tick);
            }
            painter.round(playhead - along - 4.0, m.ruler_h, 9.0, 8.0, 2.0, t.playhead);
        },
    )
    .absolute()
    .size_full();
    marks.push(paint.into_any_element());
    marks.extend(bars.iter().filter(|b| b.bar0 % step == 0).map(|b| {
        let x = b.start as f32 * ppb - along + 4.0;
        let ink = if cycle.is_some_and(|(from, to)| {
            let at = b.start as f32 * ppb;
            at >= from && at < to
        }) {
            t.solo_ink
        } else {
            t.ruler_text
        };
        label(x, 2.0, ink, format!("{}", b.bar0 + 1)).into_any_element()
    }));
    if look.view().view.markers {
        marks.extend(p.markers.iter().map(|marker| {
            let [r, g, b] = [marker.color.0, marker.color.1, marker.color.2].map(u32::from);
            label(
                marker.beat as f32 * ppb - along,
                m.ruler_h,
                t.text,
                marker.name.clone(),
            )
            .px(dp(3.0))
            .rounded(dp(2.0))
            .bg(gpui::rgb((r << 16) | (g << 8) | b))
            .into_any_element()
        }));
    }
    marks
}
