//! The light panel of Space Designer's controls: the Input fader with its meter, Predelay,
//! Length, Size, X-Over, Lo and Hi Spread, and the Dry and Wet faders.

use gpui::{
    canvas, div, Bounds, Div, InteractiveElement, IntoElement, ParentElement, Pixels,
    StatefulInteractiveElement, Styled,
};
use prowave_document::i18n::tr;
use prowave_engine::{sd, ParamInfo};
use prowave_studio::space_designer_ui::{db_to_pos, pos_to_db, readout_text};
use prowave_ui_kit::{dp, hex, tooltip, Edit, Knob, Pad, PadEvent, Painter, Taper};

use super::{at, label, Face, INK, ORANGE, PANEL, TEXT_DIM};
use crate::shell::canvas::alpha;
use crate::shell::Param;

pub(super) const HEIGHT: f32 = 190.0;
/// Around a fader, where it takes the pointer.
const REACH: f32 = 16.0;
const SLACK: f32 = 6.0;

/// A text centred on `x`, `y`.
fn centred(k: f32, x: f32, y: f32, size: f32, colour: u32, text: impl IntoElement) -> Div {
    let width = 110.0;
    div()
        .absolute()
        .left(dp((x - width / 2.0) * k))
        .top(dp((y - size * 0.65) * k))
        .w(dp(width * k))
        .flex()
        .justify_center()
        .text_size(dp(size * k))
        .line_height(dp(size * 1.3 * k))
        .text_color(hex(colour))
        .whitespace_nowrap()
        .child(text)
}

/// The name and the value of `param` over its control.
fn heading(face: &Face, k: f32, row: Div, param: usize, x: f32, name: &'static str) -> Div {
    let value = readout_text(param, face.values.value(param));
    let dot = face.values.automated(param).then(|| {
        let id = face.id(format!("auto{param}"));
        div()
            .id(id.clone())
            .debug_selector(move || id.to_string())
            .absolute()
            .left(dp((x - 36.0) * k))
            .top(dp(16.0 * k))
            .size(dp(5.0 * k))
            .rounded(dp(2.5 * k))
            .bg(hex(ORANGE))
            .tooltip(tooltip(tr("Automated")))
    });
    row.child(centred(k, x, 18.0, 12.0, INK, tr(name)))
        .child(centred(k, x, 36.0, 12.0, ORANGE, value))
        .children(dot)
}

/// A knob of `param` centred on `x`.
fn knob(face: &Face, k: f32, param: usize, x: f32, grey: bool) -> Div {
    let info = face.info(param);
    let taper = Taper::mapped(|v| info.to_norm(v), |n| info.from_norm(n));
    let lit = hex(if grey { 0xa0a0a0 } else { ORANGE });
    let knob = Knob::new(
        face.id(format!("knob{param}")),
        face.values.value(param),
        taper,
    )
    .arc(lit)
    .cap(hex(0xfafafa), hex(0xdedede))
    .pointer(lit)
    .size(50.0 * k)
    .default_value(info.default)
    .disabled(!face.values.free(param))
    .label(info.name)
    .format(move |v| readout_text(param, v))
    .on_edit(face.edit(param));
    at(k, x - 25.0, 53.0, knob)
}

/// Where a fader's value stands on its travel.
fn position(info: &ParamInfo, value: f32) -> f32 {
    // dB faders: the lower part of the travel is the quiet part.
    if info.min < -90.0 {
        db_to_pos(value, info)
    } else {
        info.to_norm(value)
    }
}

fn value_at(info: &ParamInfo, position: f32) -> f32 {
    if info.min < -90.0 {
        pos_to_db(position, info)
    } else {
        info.from_norm(position)
    }
}

/// An upright fader of `param` whose travel starts at `x`, `top` and is `height` long; `rail`
/// draws a thin slider (X-Over). It goes where it is pressed and follows; double click for the
/// default.
fn fader(face: &Face, k: f32, param: usize, (x, top, height): (f32, f32, f32), rail: bool) -> Div {
    let info = face.info(param);
    let free = face.values.free(param);
    let at_n = position(info, face.values.value(param));
    let handle_w = if rail { 22.0 } else { 26.0 };
    let paint = move |bounds: Bounds<Pixels>, window: &mut gpui::Window| {
        let mut p = Painter::new(window, bounds);
        let middle = REACH * k;
        let y = |n: f32| (SLACK + height * (1.0 - n)) * k;
        p.round(
            middle - 3.0 * k,
            y(1.0),
            6.0 * k,
            height * k,
            3.0 * k,
            hex(0x8a8a8a),
        );
        p.round(
            middle - 3.0 * k,
            y(at_n),
            6.0 * k,
            height * at_n * k,
            3.0 * k,
            hex(ORANGE),
        );
        let (w, h) = (handle_w * k, 11.0 * k);
        let (left, up) = (middle - w / 2.0, y(at_n) - h / 2.0);
        p.round(
            left,
            up + 1.5,
            w,
            h,
            3.0 * k,
            alpha(crate::shell::canvas::BLACK, 0.25),
        );
        p.round(left, up, w, h, 3.0 * k, hex(0x808080));
        p.round(
            left + 1.0,
            up + 1.0,
            w - 2.0,
            h - 2.0,
            2.5 * k,
            hex(0xf8f8f8),
        );
        p.rect(left + 3.0 * k, y(at_n), w - 6.0 * k, 1.0, hex(0x909090));
    };
    let picture = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| paint(bounds, window),
    )
    .absolute()
    .size_full();
    let (shell, key) = (face.shell.clone(), face.key);
    let pad = Pad::new(face.id(format!("fader{param}")))
        .cursor(gpui::CursorStyle::ResizeUpDown)
        .disabled(!free)
        .on_event(move |&event, window, cx| {
            let edit = |edit: Edit, window: &mut gpui::Window, cx: &mut gpui::App| {
                shell.update(cx, |shell, cx| {
                    shell.edit(Param::Effect(key, param), edit, window, cx);
                });
            };
            let value = |y: f32| value_at(info, (1.0 - (y / k - SLACK) / height).clamp(0.0, 1.0));
            match event {
                PadEvent::Down { at, clicks } => {
                    edit(Edit::Begin, window, cx);
                    let to = if clicks == 2 {
                        info.default
                    } else {
                        value(at.1)
                    };
                    edit(Edit::Change(to), window, cx);
                }
                PadEvent::Drag { at, .. } => edit(Edit::Change(value(at.1)), window, cx),
                PadEvent::Up { .. } => edit(Edit::End, window, cx),
                PadEvent::Secondary { .. } => {}
            }
        });
    at(
        k,
        x - REACH,
        top - SLACK,
        div()
            .relative()
            .w(dp(2.0 * REACH * k))
            .h(dp((height + 2.0 * SLACK) * k))
            .opacity(if free { 1.0 } else { 0.4 })
            .child(picture)
            .child(pad),
    )
}

/// The level going into the convolver, beside the Input fader.
fn meter(face: &Face, k: f32) -> Div {
    let level = face.input;
    let db = 20.0 * level.max(1e-6).log10();
    let part = ((db + 60.0) / 66.0).clamp(0.0, 1.0);
    let colour = if db > -1.0 {
        0xe03030
    } else if db > -12.0 {
        0xe6c22e
    } else {
        0x4cc04c
    };
    let id = face.id("input-meter");
    at(
        k,
        66.0,
        34.0,
        div()
            .id(id.clone())
            .debug_selector(move || id.to_string())
            .flex()
            .flex_col()
            .justify_end()
            .w(dp(6.0 * k))
            .h(dp(130.0 * k))
            .rounded(dp(2.0 * k))
            .bg(hex(0xb8b8b8))
            .child(
                div()
                    .w_full()
                    .h(dp(130.0 * part * k))
                    .rounded(dp(2.0 * k))
                    .bg(hex(colour)),
            ),
    )
}

/// The routing marks at the right of the Input fader, and the tempo sync note over Predelay.
/// Neither does anything, as in the egui app.
fn marks(k: f32) -> Div {
    let paint = move |bounds: Bounds<Pixels>, window: &mut gpui::Window| {
        let mut p = Painter::new(window, bounds);
        let ink = hex(TEXT_DIM);
        let w = 1.4 * k;
        let (x, l, r) = (82.0 * k, 76.0 * k, 88.0 * k);
        // Two lines, a fork and a cross, for stereo, mono and crossed channels.
        for y in [51.0, 57.0] {
            p.line((l, y * k), (r, y * k), w, ink);
        }
        p.polyline(&[(l, 88.0 * k), (x, 94.0 * k), (l, 100.0 * k)], w, ink);
        p.line((x, 94.0 * k), (r, 94.0 * k), w, ink);
        p.line((l, 128.0 * k), (r, 140.0 * k), w, ink);
        p.line((l, 140.0 * k), (r, 128.0 * k), w, ink);
        // The sync button with a note on it.
        let (sx, sy) = (146.0 * k, 22.0 * k);
        p.round(
            sx - 14.0 * k,
            sy - 11.0 * k,
            28.0 * k,
            22.0 * k,
            4.0 * k,
            hex(0xaaaaaa),
        );
        p.round(
            sx - 13.0 * k,
            sy - 10.0 * k,
            26.0 * k,
            20.0 * k,
            3.5 * k,
            hex(0xf6f6f6),
        );
        p.disc(sx - 2.5 * k, sy + 4.0 * k, 3.0 * k, hex(INK));
        p.line(
            (sx + 0.2 * k, sy + 4.0 * k),
            (sx + 0.2 * k, sy - 6.0 * k),
            w,
            hex(INK),
        );
        p.line(
            (sx + 0.2 * k, sy - 6.0 * k),
            (sx + 4.5 * k, sy - 2.0 * k),
            w,
            hex(INK),
        );
    };
    div().absolute().size_full().child(
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| paint(bounds, window),
        )
        .absolute()
        .size_full(),
    )
}

pub(super) fn panel(face: &Face, k: f32) -> impl IntoElement {
    let mut row = div()
        .relative()
        .h(dp(HEIGHT * k))
        .w_full()
        .bg(hex(PANEL))
        .child(marks(k))
        .child(centred(k, 52.0, 18.0, 12.0, INK, tr("Input")))
        .child(fader(face, k, sd::INPUT, (44.0, 34.0, 130.0), false))
        .child(meter(face, k));
    for (param, name, x, grey) in [
        (sd::PREDELAY, "Predelay", 224.0, true),
        (sd::LENGTH, "Length", 308.0, false),
        (sd::SIZE, "Size", 392.0, false),
        (sd::LO_SPREAD, "Lo Spread", 540.0, false),
        (sd::HI_SPREAD, "Hi Spread", 620.0, false),
    ] {
        row = heading(face, k, row, param, x, name).child(knob(face, k, param, x, grey));
    }
    row = row
        .child(centred(k, 372.0, 124.0, 9.5, TEXT_DIM, "10"))
        .child(centred(k, 412.0, 124.0, 9.5, TEXT_DIM, "1000"));
    for x in [540.0, 620.0] {
        row = row
            .child(centred(k, x - 22.0, 124.0, 9.5, TEXT_DIM, "0"))
            .child(centred(k, x + 22.0, 124.0, 9.5, TEXT_DIM, "100"));
    }
    row = heading(face, k, row, sd::XOVER, 468.0, "X-Over")
        .child(label(k, 494.0, 46.0, 9.5, TEXT_DIM, "16k"))
        .child(label(k, 494.0, 154.0, 9.5, TEXT_DIM, "200"))
        .child(fader(face, k, sd::XOVER, (468.0, 48.0, 112.0), true));
    for (param, name, x) in [(sd::DRY, "Dry", 686.0), (sd::WET, "Wet", 736.0)] {
        row = heading(face, k, row, param, x, name).child(fader(
            face,
            k,
            param,
            (x, 48.0, 124.0),
            false,
        ));
    }
    row
}
