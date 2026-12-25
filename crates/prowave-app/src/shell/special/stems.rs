//! Mix > Stem Splitter…: which stems to keep of the region being split.

use std::sync::atomic::Ordering;

use gpui::{div, Div, ParentElement};
use prowave_engine::stems::Stem;
use prowave_studio::stem_splitter::{self as splitter, stem_name};

use super::{alarm, button, check, column, line, progress, weak};
use crate::shell::choices::say;
use crate::shell::Look;

pub(super) fn content(look: &Look) -> Div {
    let w = &look.view().stems;
    let Some(source) = &w.target else {
        return column();
    };
    let boxes = Stem::ALL.into_iter().enumerate().map(|(i, stem)| {
        check(
            look,
            ("stem", i),
            stem_name(stem),
            (w.keep[i], true),
            move |shell, on| shell.session.ui.stems.keep[i] = on,
        )
    });
    let work = match &w.job {
        Some(job) => {
            let done = job.done.load(Ordering::Relaxed) as f32 / 1000.0;
            line()
                .child(progress(look, done, format!("{:.0} %", done * 100.0)))
                .child(button(look, "stems-cancel", "Cancel", true, |shell| {
                    shell.session.ui.stems.job = None;
                }))
        }
        None => line().child(button(
            look,
            "stems-split",
            "Split",
            w.keep.contains(&true),
            |shell| splitter::split_chosen(&mut shell.session.ui.stems),
        )),
    };
    column()
        .child(div().child(source.name.clone()))
        .child(weak(
            look,
            say("Classic signal processing, not a trained model: centred instruments land in Vocals and kick drums can bleed into Bass."),
        ))
        .child(line().children(boxes))
        .child(work)
        .children(w.error.clone().map(alarm))
}
