//! Space Designer's display: the response, the Volume Envelope over it with its three handles or
//! the Filter Envelope with its two, and the figures under it.

use gpui::{div, AnyElement, Div, InteractiveElement, IntoElement, ParentElement, Styled};
use prowave_document::i18n::tr;
use prowave_engine::{sd, volume_env};
use prowave_studio::space_designer_ui::{cutoff_height, mark_step, Handle};
use prowave_ui_kit::{dp, hex, Button, ButtonLook, DragValue, Node, NodeEdit, Taper, Theme};

use super::{figure, label, Face, CURVE, DARK, WIDTH};
use crate::shell::canvas::{alpha, Area, Canvas, WHITE};
use crate::shell::plugins::graph;

pub(super) const HEIGHT: f32 = 230.0;
pub(super) const READOUT_H: f32 = 30.0;
/// From the display's edges to the response.
const INSET_X: f32 = 30.0;
const INSET_TOP: f32 = 24.0;
const INSET_BOTTOM: f32 = 28.0;
/// How wide the response is drawn, at 100 %.
pub(crate) const PLOT_W: f32 = WIDTH - 2.0 * INSET_X;
const PLOT_H: f32 = HEIGHT - INSET_TOP - INSET_BOTTOM;
const WAVE: u32 = 0x4a6a8a;

/// The seconds the response lasts, as it was last drawn.
fn seconds(face: &Face) -> f32 {
    face.memory.preview.as_ref().map_or(1.0, |p| p.seconds)
}

pub(super) fn display(face: &Face, k: f32) -> impl IntoElement {
    let params = face.values.insert.params;
    let filter = face.memory.filter_view;
    let preview = face.memory.preview.clone();
    let secs = seconds(face);
    let env_on = params[sd::VOLUME_ENV] >= 0.5;
    let filter_on = params[sd::FILTER_ENV] >= 0.5;
    let paint = move |c: &mut Canvas, a: Area, _: Theme| {
        c.shaded(
            &[
                (a.x, a.y),
                (a.right(), a.y),
                (a.right(), a.bottom()),
                (a.x, a.bottom()),
            ],
            hex(0x1a2a3a),
            hex(0x2a3a4a),
        );
        let plot = Area::new(
            a.x + INSET_X * k,
            a.y + INSET_TOP * k,
            PLOT_W * k,
            PLOT_H * k,
        );
        let mid = plot.y + plot.h / 2.0;
        if let Some(preview) = &preview {
            let n = preview.peaks.len().max(1) as f32;
            for (i, (lo, hi)) in preview.peaks.iter().enumerate() {
                let x = plot.x + plot.w * i as f32 / n;
                let top = mid - hi.min(1.0) * plot.h * 0.45;
                let bottom = mid - lo.max(-1.0) * plot.h * 0.45;
                c.rect(Area::new(x, top, 1.0, (bottom - top).max(1.0)), hex(WAVE));
            }
        }
        let x_of = |t: f32| plot.x + (t / secs).clamp(0.0, 1.0) * plot.w;
        let y_of = |level: f32| plot.bottom() - level.clamp(0.0, 1.0) * plot.h;
        if !filter {
            let steps = 240;
            let points: Vec<(f32, f32)> = (0..=steps)
                .map(|i| {
                    let t = secs * i as f32 / steps as f32;
                    let level = if env_on { volume_env(&params, t) } else { 1.0 };
                    (x_of(t), y_of(level))
                })
                .collect();
            graph::area_under(c, &points, plot.bottom(), alpha(hex(0x4a7aa8), 0.25));
            c.line(&points, 1.8 * k, hex(CURVE));
        }
        // The seconds along the bottom.
        let mut t = 0.0;
        while t <= secs + 1e-3 {
            let x = x_of(t);
            if t > 0.0 {
                c.rect(Area::new(x, plot.y, 1.0, plot.h), alpha(WHITE, 0.06));
            }
            let text = format!("{t:.1}");
            let width = c.width_of(&text, 9.5 * k);
            let left = if t == 0.0 { x } else { x - width / 2.0 };
            c.text(left, plot.bottom() + 9.0 * k, 9.5 * k, hex(0x808080), &text);
            t += mark_step(secs);
        }
        if filter {
            let y_hz = |hz: f32| plot.bottom() - cutoff_height(hz) * plot.h;
            for (hz, text) in [(100.0, "100"), (1000.0, "1k"), (10_000.0, "10k")] {
                c.rect(Area::new(plot.x, y_hz(hz), plot.w, 1.0), alpha(WHITE, 0.06));
                c.text_right(plot.x - 6.0, y_hz(hz), 9.5 * k, hex(0x808080), text);
            }
            let (start, end) = (params[sd::FILTER_START], params[sd::FILTER_END]);
            let steps = 240;
            let points: Vec<(f32, f32)> = (0..=steps)
                .map(|i| {
                    let part = i as f32 / steps as f32;
                    let hz = start * (end / start).powf(part);
                    (plot.x + plot.w * part, y_hz(hz))
                })
                .collect();
            let colour = if filter_on { 1.0 } else { 0.4 };
            c.line(&points, 1.8 * k, alpha(hex(CURVE), colour));
        }
    };
    let handles: &[Handle] = if filter {
        &Handle::FILTER
    } else if env_on {
        &Handle::VOLUME
    } else {
        &[]
    };
    let plot = div()
        .id(face.id("plot"))
        .debug_selector({
            let name = face.id("plot");
            move || name.to_string()
        })
        .absolute()
        .left(dp(INSET_X * k))
        .top(dp(INSET_TOP * k))
        .w(dp(PLOT_W * k))
        .h(dp(PLOT_H * k))
        .children(handles.iter().map(|&h| handle(face, k, h, secs)));
    graph::graph(
        face.id("response"),
        (WIDTH * k, HEIGHT * k),
        paint,
        [plot.into_any_element()],
    )
}

/// A handle of an envelope.
fn handle(face: &Face, k: f32, handle: Handle, secs: f32) -> AnyElement {
    let params = face.values.insert.params;
    let (x, y) = handle.place(&params, secs);
    let free = handle.params().iter().any(|&p| face.values.free(p));
    let (shell, key) = (face.shell.clone(), face.key);
    Node::new(face.id(format!("handle-{handle:?}")), x, y, hex(CURVE))
        .radius(5.5 * k)
        .solid()
        .label(match handle {
            Handle::InitLevel => "Init Level",
            Handle::Attack => "Attack",
            Handle::EndLevel => "End Level",
            Handle::FilterStart => "Start",
            Handle::FilterEnd => "End",
        })
        .locked(!free)
        .on_edit(move |&edit: &NodeEdit, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.plugin_handle(key, handle, secs, edit, window, cx);
            });
        })
        .into_any_element()
}

/// The figures under the display.
pub(super) fn readouts(face: &Face, k: f32) -> Div {
    let row = div().relative().h(dp(READOUT_H * k)).bg(hex(DARK));
    if face.memory.filter_view {
        filter_readouts(face, k, row)
    } else {
        volume_readouts(face, k, row)
    }
}

const DIM: u32 = 0x7a9ab8;

/// A figure of the dark row under the display, `x` points from its left.
fn readout(
    face: &Face,
    k: f32,
    param: usize,
    x: f32,
    (lo, hi): (f32, f32),
    text: impl Fn(f32) -> String + 'static,
) -> Div {
    let value = figure(
        face,
        k,
        param,
        (lo, hi),
        (hi - lo) / 300.0,
        76.0,
        hex(CURVE),
        text,
    );
    div()
        .absolute()
        .left(dp(x * k))
        .top(dp(4.0 * k))
        .child(value)
}

fn volume_readouts(face: &Face, k: f32, row: Div) -> Div {
    let row = row
        .child(label(k, 10.0, 8.0, 11.5, DIM, "Init Level:"))
        .child(readout(face, k, sd::INIT_LEVEL, 66.0, (0.0, 100.0), |v| {
            format!("{v:.0}%")
        }))
        .child(label(k, 210.0, 8.0, 11.5, DIM, "Attack:"))
        .child(readout(face, k, sd::ATTACK, 250.0, (0.0, 2000.0), |v| {
            format!("{v:.0} ms")
        }))
        .child(label(k, 400.0, 8.0, 11.5, DIM, "Decay:"))
        .child(readout(face, k, sd::DECAY, 436.0, (0.01, 10.0), |v| {
            format!("{v:.2} s")
        }))
        .child(label(k, 610.0, 8.0, 11.5, DIM, "End Level:"))
        .child(readout(face, k, sd::END_LEVEL, 668.0, (0.0, 100.0), |v| {
            format!("{v:.0}%")
        }));
    let exp = face.values.value(sd::CURVE) >= 0.5;
    [(0u8, "LIN"), (1, "EXP")]
        .into_iter()
        .fold(row, |row, (n, name)| {
            let run = face.on_shell(move |shell, key, window, cx| {
                shell.plugin_set_many(key, &[(sd::CURVE, f32::from(n))], window, cx);
            });
            let button = Button::new(face.id(format!("curve{n}")))
                .look(ButtonLook::Plain)
                .text(name)
                .width(42.0 * k)
                .height(20.0 * k)
                .on(exp == (n == 1))
                .lit(hex(0xff8a50))
                .ink(hex(CURVE))
                .lit_ink(WHITE)
                .disabled(!face.values.free(sd::CURVE))
                .on_toggle(move |now, window, cx| {
                    if now {
                        run(window, cx);
                    }
                });
            row.child(
                div()
                    .absolute()
                    .left(dp((508.0 + f32::from(n) * 44.0) * k))
                    .top(dp(5.0 * k))
                    .text_size(dp(11.5 * k))
                    .child(button),
            )
        })
}

fn filter_readouts(face: &Face, k: f32, row: Div) -> Div {
    let hz = |v: f32| {
        if v >= 1000.0 {
            format!("{:.1} kHz", v / 1000.0)
        } else {
            format!("{v:.0} Hz")
        }
    };
    let slot = |param: usize, x: f32, resonance: bool| {
        let info = face.info(param);
        let value = DragValue::new(
            face.id(format!("box{param}")),
            face.values.value(param),
            info.min,
            info.max,
            1.0,
        )
        // 0.4 % of the travel per point.
        .taper(
            Taper::mapped(|v| info.to_norm(v), |n| info.from_norm(n)),
            250.0,
        )
        .bare()
        .ink(hex(CURVE))
        .default_value(info.default)
        .disabled(!face.values.free(param))
        .width(80.0 * k)
        .height(22.0 * k)
        .text_size(11.5 * k)
        .label(info.name)
        .format(move |v| {
            if resonance {
                format!("{:.0} %", v * 100.0)
            } else {
                hz(v)
            }
        })
        .on_edit(face.edit(param));
        div()
            .absolute()
            .left(dp(x * k))
            .top(dp(4.0 * k))
            .child(value)
    };
    row.child(label(k, 10.0, 8.0, 11.5, DIM, tr("Start:")))
        .child(slot(sd::FILTER_START, 46.0, false))
        .child(label(k, 210.0, 8.0, 11.5, DIM, tr("End:")))
        .child(slot(sd::FILTER_END, 240.0, false))
        .child(label(k, 400.0, 8.0, 11.5, DIM, tr("Resonance:")))
        .child(slot(sd::RESONANCE, 470.0, true))
        .child(label(k, 690.0, 8.0, 11.5, DIM, tr("Low Pass")))
}
