//! Paint Image to Audio (Inkwave): the dialog with the picture and how it is painted.

use std::sync::Arc;

use gpui::{div, img, Div, ImageSource, ParentElement, RenderImage, Styled};
use prowave_document::i18n::trf;
use prowave_engine::{InkSettings, PitchScale};
use prowave_studio::inkwave::{self as ink, Figure, PREVIEW};
use prowave_studio::picture::Picture;
use prowave_studio::ViewState;
use prowave_ui_kit::{dp, DragValue, Edit};

use super::{button, check, column, line, radio, rule, slider, State};
use crate::shell::choices::say;
use crate::shell::{Look, Shell};

const LABEL_W: f32 = 170.0;

/// The grey preview as the renderer takes it.
fn image(pic: &prowave_engine::Canvas) -> Option<Arc<RenderImage>> {
    let ([w, h], grey) = ink::preview_grey(pic, PREVIEW as usize * 2);
    let bgra = grey.iter().flat_map(|&g| [g, g, g, 255]).collect();
    let buffer = image::RgbaImage::from_raw(u32::try_from(w).ok()?, u32::try_from(h).ok()?, bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// Draws the preview of a new dialog, and puts what is no longer shown into `old`.
pub(super) fn follow(state: &mut State, s: &mut ViewState, old: &mut Vec<Arc<RenderImage>>) {
    let Some(d) = s.inkwave.dialog.as_mut() else {
        old.extend(state.inkwave.take());
        return;
    };
    if d.preview.is_some() {
        return;
    }
    if let Some(image) = image(&d.picture) {
        d.preview = Some(Picture::new(image.clone()));
        old.extend(state.inkwave.replace(image));
    }
}

fn set(shell: &mut Shell, change: impl FnOnce(&mut InkSettings)) {
    if let Some(d) = shell.session.ui.inkwave.dialog.as_mut() {
        change(&mut d.settings);
    }
}

fn row(text: &str) -> Div {
    line().child(div().w(dp(LABEL_W)).flex_shrink_0().child(say(text)))
}

fn figure(
    look: &Look,
    st: &InkSettings,
    id: &'static str,
    text: &str,
    which: Figure,
    format: fn(f32) -> String,
) -> Div {
    let (low, high) = which.range(st);
    let value = which.get(st);
    row(text).child(slider(
        look,
        id,
        text,
        (value, low, high),
        format(value),
        move |shell, value, _, _| set(shell, |st| which.set(st, value)),
    ))
}

/// A figure that is dragged or typed, as egui's: its range is too wide for a slider.
fn value(
    look: &Look,
    st: &InkSettings,
    id: &'static str,
    text: &str,
    (which, per_point): (Figure, f32),
    format: fn(f32) -> String,
) -> Div {
    let (low, high) = which.range(st);
    let shell = look.shell.clone();
    let drag = DragValue::new(id, which.get(st), low, high, per_point)
        .typed()
        .width(90.0)
        .label(say(text))
        .format(format)
        .on_edit(move |edit, _, cx| {
            if let &Edit::Change(value) = edit {
                shell.update(cx, |shell, cx| {
                    set(shell, |st| which.set(st, value));
                    cx.notify();
                });
            }
        });
    row(text).child(drag)
}

fn options(look: &Look, st: &InkSettings) -> Div {
    let scale = |id: &'static str, text: &str, scale: PitchScale| {
        radio(look, id, say(text), st.scale == scale, move |shell| {
            set(shell, |st| st.scale = scale);
        })
    };
    let hertz: fn(f32) -> String = |v| format!("{v:.0} Hz");
    div()
        .flex()
        .flex_col()
        .gap(dp(4.0))
        .child(value(
            look,
            st,
            "inkwave-length",
            "Length",
            (Figure::Seconds, 0.1),
            |v| format!("{v:.2} s"),
        ))
        .child(value(
            look,
            st,
            "inkwave-low",
            "Lowest frequency",
            (Figure::Low, 1.0),
            hertz,
        ))
        .child(value(
            look,
            st,
            "inkwave-high",
            "Highest frequency",
            (Figure::High, 10.0),
            hertz,
        ))
        .child(
            row("Frequency scale")
                .child(scale("inkwave-log", "Logarithmic", PitchScale::Log))
                .child(scale("inkwave-linear", "Linear", PitchScale::Linear)),
        )
        .child(figure(
            look,
            st,
            "inkwave-gamma",
            "Brightness curve (gamma)",
            Figure::Gamma,
            |v| format!("{v:.2}"),
        ))
        .child(figure(
            look,
            st,
            "inkwave-range",
            "Dynamic range",
            Figure::Range,
            |v| format!("{v:.0} dB"),
        ))
        .child(row("").child(check(
            look,
            "inkwave-invert",
            "Invert (dark is loud)",
            (st.invert, true),
            |shell, on| set(shell, |st| st.invert = on),
        )))
        .child(figure(
            look,
            st,
            "inkwave-level",
            "Output level",
            Figure::Level,
            |v| format!("{v:.1} dBFS"),
        ))
        .child(figure(
            look,
            st,
            "inkwave-rounds",
            "Phase rounds (cleaner picture, slower)",
            Figure::Rounds,
            |v| format!("{v:.0}"),
        ))
}

pub(super) fn content(look: &Look) -> Div {
    let Some(d) = look.view().inkwave.dialog.as_ref() else {
        return column();
    };
    let preview = d
        .preview
        .as_ref()
        .and_then(|p| p.get::<Arc<RenderImage>>())
        .map(|image| {
            let size = image.size(0);
            let (w, h) = (size.width.0 as f32, size.height.0 as f32);
            let fit = (PREVIEW / w.max(h).max(1.0)).min(1.0);
            img(ImageSource::Render(image.clone()))
                .flex_shrink_0()
                .w(dp(w * fit))
                .h(dp(h * fit))
        });
    let about = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .w(dp(PREVIEW))
        .children(preview)
        .child(div().truncate().child(d.name.clone()))
        .child(trf("{} × {} pixels", &[&d.size.0, &d.size.1]));
    let cancel = button(look, "inkwave-cancel", "Cancel", true, |shell| {
        shell.session.ui.inkwave.dialog = None;
    });
    let paint = button(look, "inkwave-paint", "Paint", true, |shell| {
        if let Some(d) = shell.session.ui.inkwave.dialog.take() {
            ink::start(&mut shell.session.ui, &d);
        }
    });
    column()
        .child(
            line()
                .items_start()
                .child(about)
                .child(options(look, &d.settings)),
        )
        .child(rule(look))
        .child(line().child(cancel).child(paint))
}
