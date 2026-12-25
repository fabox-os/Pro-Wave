//! Edit > Undo History… and Help > Web Remote….

use std::rc::Rc;

use gpui::{
    div, Div, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
};
use prowave_document::i18n::trf;
use prowave_ui_kit::{dp, virtual_list};

use super::{alarm, check, column, line, rule, weak};
use crate::shell::choices::say;
use crate::shell::{Look, ShellPanel};

/// The steps this session can go back and forward to; a click jumps there.
pub(super) fn undo_history(look: &Look, panel: &ShellPanel) -> Div {
    let (back, forward) = look.session.history.depths();
    let shell = look.shell.clone();
    let row = Rc::new(move |i: usize| {
        let (text, undo, redo) = if i == 0 {
            (say("Current").to_string(), 0, 0)
        } else if i <= back {
            (trf("Undo {}", &[&i]), i, 0)
        } else {
            (trf("Redo {}", &[&(i - back)]), 0, i - back)
        };
        let shell = shell.clone();
        let row = div()
            .id(("undo-step", i))
            .debug_selector(move || format!("undo-step-{i}"))
            .w_full()
            .h(dp(20.0))
            .px(dp(8.0))
            .rounded(dp(3.0))
            .hover(|s| s.bg(gpui::rgba(0xffff_ff18)))
            .on_click(move |_, window, cx| {
                shell.update(cx, |shell, cx| {
                    let s = &mut shell.session;
                    s.history.undo_steps(&mut s.project, undo);
                    s.history.redo_steps(&mut s.project, redo);
                    shell.acted(window, cx);
                });
            })
            .child(text);
        if i == 0 {
            row.bg(gpui::rgb(0x2a5599)).into_any_element()
        } else {
            row.into_any_element()
        }
    });
    let count = 1 + back + forward;
    let list = virtual_list("undo-steps", count, &panel.rows, move |range, _, _| {
        range.map(|i| row(i)).collect()
    });
    let nothing = (back == 0 && forward == 0).then(|| weak(look, say("Nothing to undo yet")));
    column()
        .size_full()
        .child(div().flex_1().min_h_0().child(list))
        .children(nothing)
}

/// The switch of the Web Remote and, while it is on, where to reach it.
pub(super) fn web_remote(look: &Look) -> Div {
    let remote = &look.view().remote;
    let on = check(
        look,
        "web-remote-on",
        "Let devices on this network control Pro Wave",
        (remote.on, true),
        |shell, on| shell.session.ui.remote.on = on,
    );
    let error = remote
        .error
        .as_ref()
        .map(|error| alarm(trf("The Web Remote could not start: {}", &[error])));
    let server = remote.server.as_ref().map(|server| {
        let alone = server
            .addr()
            .ip()
            .is_loopback()
            .then(|| say("No local network was found: only this computer can connect."));
        div()
            .flex()
            .flex_col()
            .gap(dp(6.0))
            .child(rule(look))
            .child(say(
                "Open this address in the browser of a phone or tablet:",
            ))
            .child(div().text_size(dp(18.0)).child(server.url()))
            .children(alone)
            .child(say("Pairing code"))
            .child(
                line()
                    .text_size(dp(32.0))
                    .line_height(dp(40.0))
                    .child(server.code()),
            )
            .child(trf("Connected devices: {}", &[&server.clients()]))
            .child(weak(
                look,
                say("The connection is not encrypted: use it only on a network you trust."),
            ))
    });
    column().child(on).children(error).children(server)
}
