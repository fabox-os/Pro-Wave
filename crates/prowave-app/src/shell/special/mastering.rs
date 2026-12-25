//! Mix > Mastering: the assistant's analysis of the song, and what it puts on the Stereo Out.

use gpui::{div, Div, ParentElement, Styled};
use prowave_engine::mastering::Mastered;
use prowave_studio::mastering_assistant::{self as mastering, has_chain};
use prowave_ui_kit::dp;

use super::{alarm, button, check, column, line, progress, rule, slider};
use crate::shell::choices::say;
use crate::shell::Look;

fn report(done: &Mastered) -> Div {
    let row = |name: &str, before: String, after: String| {
        line()
            .child(div().w(dp(110.0)).child(name.to_string()))
            .child(div().w(dp(110.0)).child(before))
            .child(div().w(dp(110.0)).child(after))
    };
    let rows = mastering::report_rows(done).map(|(name, before, after)| row(name, before, after));
    div()
        .flex()
        .flex_col()
        .gap(dp(3.0))
        .child(row("", say("Before").to_string(), say("After").to_string()))
        .children(rows)
        .child(div().child(mastering::summary(&done.settings)))
}

pub(super) fn content(look: &Look) -> Div {
    let m = &look.view().mastering;
    let target = slider(
        look,
        "mastering-target",
        "Target loudness",
        (m.target, -20.0, -8.0),
        format!("{:.1} LUFS", m.target),
        |shell, value, _, _| {
            shell.session.ui.mastering.target = (value * 2.0).round() / 2.0;
        },
    )
    .child(say("Target loudness"));
    let percent = m.eq_amount * 100.0;
    let amount = slider(
        look,
        "mastering-eq",
        "Auto EQ",
        (percent, 0.0, 100.0),
        format!("{percent:.0} %"),
        |shell, value, _, _| {
            shell.session.ui.mastering.eq_amount = (value / 5.0).round() * 0.05;
        },
    )
    .child(say("Auto EQ"));
    let work = match &m.job {
        Some(job) => {
            let done = job.progress();
            line()
                .child(progress(look, done, format!("{:.0} %", done * 100.0)))
                .child(button(look, "mastering-cancel", "Cancel", true, |shell| {
                    shell.session.ui.mastering.job = None;
                }))
        }
        None => line().child(button(
            look,
            "mastering-analyze",
            "Analyze",
            true,
            |shell| {
                let session = &mut shell.session;
                mastering::analyze(&session.project, &mut session.ui.mastering);
            },
        )),
    };
    let result = m.result.as_ref().map(|result| match result {
        Ok(done) => {
            let settings = done.settings.clone();
            let apply = button(look, "mastering-apply", "Apply", true, move |shell| {
                mastering::put_on_master(&mut shell.session.project, &settings);
            });
            div()
                .flex()
                .flex_col()
                .gap(dp(8.0))
                .child(rule(look))
                .child(report(done))
                .child(say(
                    "Apply replaces the Channel EQ, Compressor and Limiter of the Stereo Out and sets its fader.",
                ))
                .child(line().child(apply))
        }
        Err(e) => alarm(e.clone()),
    });
    let p = look.project();
    let bypass = has_chain(p).then(|| {
        check(
            look,
            "mastering-bypass",
            "Bypass mastering",
            (mastering::bypassed(p), true),
            |shell, on| mastering::set_bypass(&mut shell.session.project, on),
        )
    });
    column()
        .child(target)
        .child(amount)
        .child(work)
        .children(result)
        .children(bypass)
}
