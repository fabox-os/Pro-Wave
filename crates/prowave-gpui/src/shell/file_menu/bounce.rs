//! File > Bounce > Project or Section… and File > Export > Track as Audio File…: what to bounce
//! and how to write it, then where. The rows for a file's format are Export All Tracks' too.

use gpui::{Context, Div, ParentElement, Styled, Window};
use prowave_document::i18n::{tr, trf};
use prowave_studio::bounce_dialog::{self, Choices, Window as Bounce, IN_BROWSER, RATES};
use prowave_studio::bounce_encode::{self, BIT_RATES};
use prowave_studio::bounce_output::{
    dither_name, normalize_name, resolution_name, Dither, FileKind, Normalize, Output, Resolution,
};
use prowave_studio::native_popup::Item;
use prowave_studio::ViewState;
use prowave_ui_kit::{dp, DragValue, Edit};

use super::super::dialogs::widgets::{check, indented, line, pop_up, row, row_of};
use super::super::{Look, Shell};
use super::widgets::{button, buttons, cancel, choice, frame, heading, warning};

/// The width of the pop-ups.
const POP_UP_W: f32 = 220.0;

/// Which window's format is being chosen.
pub(super) type Pick = fn(&mut ViewState) -> Option<&mut Output>;

/// A change to the format of `pick`'s window.
fn set(pick: Pick, change: impl Fn(&mut Output) + 'static) -> impl Fn(&mut ViewState) + 'static {
    move |s| {
        if let Some(output) = pick(s) {
            change(output);
            output.settle();
        }
    }
}

/// File type, encoding, bit rate, resolution, dither and Normalize; `split` offers one file or
/// a split pair. `name` tells the pop-ups of the two windows apart.
pub(super) fn output_rows(
    look: &Look,
    body: Div,
    name: &'static str,
    output: Output,
    split: bool,
    pick: Pick,
) -> Div {
    let kinds = FileKind::ALL.into_iter().filter(|k| k.offered());
    let formats = kinds.map(|kind| {
        choice(
            look,
            format!("{name}-format-{}", kind.extension()),
            kind.name(),
            output.kind == kind,
            true,
            set(pick, move |o| o.kind = kind),
        )
    });
    let mut body = body.child(row("Format").gap(dp(4.0)).children(formats));
    let flac = output.kind == FileKind::Flac;
    let encoded = output.kind.is_encoded();
    let lossy = output.is_lossy();
    if output.kind == FileKind::M4a {
        let encoding = [(false, "AAC"), (true, "Apple Lossless")].map(|(lossless, text)| {
            choice(
                look,
                format!("{name}-lossless-{lossless}"),
                text,
                output.lossless == lossless,
                true,
                set(pick, move |o| o.lossless = lossless),
            )
        });
        body = body.child(row("Encoding").gap(dp(4.0)).children(encoding));
    }
    if lossy {
        let now = output.bit_rate;
        body = body.child(row("Bit Rate").child(pop_up(
            look,
            format!("{name}-bit-rate"),
            format!("{now} kbit/s"),
            POP_UP_W,
            move |_| {
                BIT_RATES
                    .into_iter()
                    .map(|rate| Item::checked(format!("{rate} kbit/s"), rate == now, rate))
                    .collect()
            },
            move |s, rate| set(pick, move |o| o.bit_rate = rate)(&mut s.ui),
        )));
    }
    let resolutions = [Resolution::Int16, Resolution::Int24, Resolution::Float32];
    let resolutions = resolutions.map(|resolution| {
        choice(
            look,
            format!("{name}-resolution-{resolution:?}"),
            resolution_name(resolution),
            output.resolution == resolution,
            output.allows(resolution),
            set(pick, move |o| o.resolution = resolution),
        )
    });
    body = body.child(row("Resolution").gap(dp(4.0)).children(resolutions));
    if split {
        let files = [(false, tr("Interleaved")), (true, tr("Split"))].map(|(split, text)| {
            choice(
                look,
                format!("{name}-split-{split}"),
                text,
                output.split == split,
                !flac && !encoded,
                set(pick, move |o| o.split = split),
            )
        });
        body = body.child(row("Stereo File").gap(dp(4.0)).children(files));
    }
    let dithers = [Dither::None, Dither::Tpdf, Dither::Shaped];
    let dither = output.dither;
    let dithering = !lossy && output.resolution != Resolution::Float32;
    body = body.child(
        row("Dithering").child(
            pop_up(
                look,
                format!("{name}-dither"),
                dither_name(dither).to_string(),
                POP_UP_W,
                move |_| {
                    dithers
                        .into_iter()
                        .map(|d| Item::checked(dither_name(d), d == dither, d))
                        .collect()
                },
                move |s, d| set(pick, move |o| o.dither = d)(&mut s.ui),
            )
            .disabled(!dithering),
        ),
    );
    body = body.child(row("Normalize").child(normalize_pop_up(
        look,
        format!("{name}-normalize"),
        output.normalize,
        move |s, n| set(pick, move |o| o.normalize = n)(s),
    )));
    let blocked = bounce_encode::blocked(&output);
    body.children(blocked.map(|why| indented().child(warning(look, why).w(dp(250.0)))))
}

/// The Normalize pop-up menu.
pub(super) fn normalize_pop_up(
    look: &Look,
    id: String,
    now: Normalize,
    apply: impl Fn(&mut ViewState, Normalize) + 'static,
) -> prowave_ui_kit::MenuButton {
    pop_up(
        look,
        id,
        normalize_name(now).to_string(),
        POP_UP_W,
        move |_| {
            [Normalize::Off, Normalize::OverloadProtection, Normalize::On]
                .into_iter()
                .map(|n| Item::checked(normalize_name(n), n == now, n))
                .collect()
        },
        move |s, n| apply(&mut s.ui, n),
    )
}

fn choices(s: &mut ViewState) -> Option<&mut Choices> {
    s.file_menu.bounce.window.as_mut().map(|w| &mut w.choices)
}

fn output(s: &mut ViewState) -> Option<&mut Output> {
    choices(s).map(|c| &mut c.output)
}

/// A position in bars, dragged or typed.
fn bar(
    look: &Look,
    id: &'static str,
    value: f64,
    put: impl Fn(&mut Bounce, f64) + 'static,
) -> DragValue {
    let shell = look.shell.clone();
    DragValue::new(id, value as f32, 1.0, 10_000.0, 0.25)
        .typed()
        .width(90.0)
        .format(|v| format!("{v:.2}"))
        .on_edit(move |edit, _, cx| {
            let value = match edit {
                &Edit::Change(value) => Some(value),
                Edit::Begin | Edit::End => None,
            };
            shell.update(cx, |shell, cx| {
                if let (Some(value), Some(window)) =
                    (value, shell.session.ui.file_menu.bounce.window.as_mut())
                {
                    put(window, f64::from(value));
                }
                cx.notify();
            });
        })
}

impl Shell {
    /// "Bounce…": asks where the file goes; the window stays if that is cancelled.
    fn bounce(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p = &self.session.project;
        let Some(open) = self.session.ui.file_menu.bounce.window.as_ref() else {
            return;
        };
        if !open.ready() {
            return;
        }
        let (spec, name) = (open.destination(p), open.file_name(p));
        if IN_BROWSER {
            bounce_dialog::bounce_to(&self.session.project, &mut self.session.ui, name.into());
            self.close_file_sheet(window, cx);
            return;
        }
        self.pick_then(spec, window, cx, |shell, path, _, _| {
            bounce_dialog::bounce_to(&shell.session.project, &mut shell.session.ui, path);
        });
    }
}

pub(super) fn sheet(look: &Look) -> Option<Div> {
    let p = look.project();
    let open = look.view().file_menu.bounce.window.as_ref()?;
    let c = open.choices;
    let body = frame(look, "bounce", 520.0).child(heading(open.title(p)));
    let mut body = output_rows(look, body, "bounce", c.output, true, output);
    let device = trf(
        "Device ({} Hz)",
        &[&prowave_studio::render_queue::sample_rate(look.view())],
    );
    let shown = c.rate.map_or_else(|| device.clone(), |r| format!("{r} Hz"));
    let now = c.rate;
    body = body.child(
        row("Sample Rate").child(
            pop_up(
                look,
                "bounce-rate",
                shown,
                POP_UP_W,
                move |_| {
                    std::iter::once(Item::checked(device.clone(), now.is_none(), None))
                        .chain(RATES.into_iter().map(|rate| {
                            Item::checked(format!("{rate} Hz"), now == Some(rate), Some(rate))
                        }))
                        .collect()
                },
                |s, rate| {
                    if let Some(c) = choices(&mut s.ui) {
                        c.rate = rate;
                    }
                },
            )
            .disabled(c.realtime),
        ),
    );
    // A browser bounces offline only: a real-time one needs a thread of its own.
    if !IN_BROWSER {
        let modes = [(false, tr("Offline")), (true, tr("Realtime"))].map(|(realtime, text)| {
            choice(
                look,
                format!("bounce-realtime-{realtime}"),
                text,
                c.realtime == realtime,
                true,
                move |s| {
                    if let Some(c) = choices(s) {
                        c.realtime = realtime;
                    }
                },
            )
        });
        body = body.child(row("Mode").gap(dp(4.0)).children(modes));
    }
    let start = bar(look, "bounce-start", open.start_bar, |w, v| w.start_bar = v);
    let end = bar(look, "bounce-end", open.end_bar, |w, v| w.end_bar = v);
    let tail = check(
        look,
        "bounce-tail",
        tr("Include Audio Tail").into(),
        c.tail,
        !c.realtime,
        |s, on| {
            if let Some(c) = choices(&mut s.ui) {
                c.tail = on;
            }
        },
    );
    Some(
        body.child(row_of(tr("Start (bar)")).child(start))
            .child(row_of(tr("End (bar)")).child(end))
            .child(line().child(tail))
            .child(buttons().child(cancel(look, "bounce-cancel")).child(button(
                look,
                "bounce-go",
                "Bounce…",
                open.ready(),
                Shell::bounce,
            ))),
    )
}
