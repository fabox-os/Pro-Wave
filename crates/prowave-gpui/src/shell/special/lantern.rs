//! Window > Lantern: the MIDI ports, their clocks, a test note and what goes through them.

use std::rc::Rc;

use gpui::{div, App, Div, IntoElement, ParentElement, Styled, Window};
use prowave_studio::lantern::{self, Dir};
use prowave_ui_kit::{dp, virtual_list, Button, DragValue, Edit};

use super::{button, column, line, pop_up, rule, weak};
use crate::shell::choices::say;
use crate::shell::{Look, ShellPanel};

const ROW_H: f32 = 17.0;

/// The output and input ports, with what the project sends to each.
fn ports(look: &Look) -> Div {
    let (p, state) = (look.project(), &look.view().lantern);
    let sides = [
        ("Output", lantern::output_rows(p, state)),
        ("Input", lantern::input_rows(p, state)),
    ];
    div()
        .flex()
        .flex_shrink_0()
        .gap(dp(16.0))
        .children(sides.map(|(title, rows)| {
            let none = rows.is_empty().then(|| weak(look, say("No ports")));
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(div().child(say(title)))
                .children(none)
                .children(rows.into_iter().map(|row| div().truncate().child(row)))
        }))
}

/// The test note and All Notes Off, to the chosen port and channel.
fn tools(look: &Look) -> Div {
    let state = &look.view().lantern;
    let ports = state.out_ports.clone();
    let chosen = state
        .test_port
        .as_ref()
        .and_then(|t| ports.iter().position(|p| p == t));
    let names = ports.iter().map(|p| lantern::short(p, 30)).collect();
    let port = pop_up(
        look,
        "lantern-port",
        "Port",
        names,
        chosen.unwrap_or(0),
        180.0,
        move |shell, i| shell.session.ui.lantern.test_port = ports.get(i).cloned(),
    );
    let shell = look.shell.clone();
    let channel = DragValue::new(
        "lantern-channel",
        f32::from(state.test_channel),
        1.0,
        16.0,
        0.2,
    )
    .step(1.0)
    .typed()
    .width(40.0)
    .label(say("Channel"))
    .format(|v| format!("{v:.0}"))
    .on_edit(move |edit, _: &mut Window, cx: &mut App| {
        if let &Edit::Change(v) = edit {
            shell.update(cx, |shell, cx| {
                shell.session.ui.lantern.test_channel = v.round().clamp(1.0, 16.0) as u8;
                cx.notify();
            });
        }
    });
    let ready = look.session.midi_out.is_some() && state.test_port.is_some();
    let send = |id, text, off: bool| {
        button(look, id, text, ready, move |shell| {
            let s = &shell.session;
            let state = &s.ui.lantern;
            if let (Some(out), Some(port)) = (s.midi_out.as_ref(), state.test_port.as_deref()) {
                if off {
                    out.all_notes_off(port);
                } else {
                    out.test_note(port, state.test_channel);
                }
            }
        })
    };
    line()
        .flex_wrap()
        .child(say("Port"))
        .child(port)
        .child(say("Channel"))
        .child(channel)
        .child(send("lantern-test", "Send Test Note", false))
        .child(send("lantern-off", "All Notes Off", true))
}

pub(super) fn content(look: &Look, panel: &ShellPanel) -> Div {
    let state = &look.view().lantern;
    let (entries, clocks) = lantern::shown(state);
    let none = clocks.is_empty().then(|| weak(look, say("Nothing yet")));
    let readings = clocks.iter().map(|c| div().child(lantern::clock_line(c)));
    let frozen = (entries.clone(), clocks.clone());
    let pause = button(
        look,
        "lantern-pause",
        if state.paused { "Resume" } else { "Pause" },
        true,
        move |shell| lantern::toggle_pause(&mut shell.session.ui.lantern, frozen.clone()),
    );
    let clear: Button = button(look, "lantern-clear", "Clear", true, |shell| {
        lantern::clear_all(&mut shell.session.ui.lantern);
    });
    let empty = entries.is_empty().then(|| weak(look, say("Nothing yet")));
    let entries = Rc::new(entries);
    let rows = virtual_list("lantern-activity", entries.len(), &panel.rows, {
        let entries = entries.clone();
        move |range, _, _| {
            range
                .filter_map(|i| entries.get(i))
                .map(|e| {
                    let colour = match e.dir {
                        Dir::Out => gpui::rgb(0xe8b45a),
                        Dir::In => gpui::rgb(0x6fb2ff),
                    };
                    div()
                        .h(dp(ROW_H))
                        .whitespace_nowrap()
                        .text_color(colour)
                        .child(lantern::entry_line(e))
                        .into_any_element()
                })
                .collect()
        }
    });
    column()
        .size_full()
        .child(ports(look))
        .child(rule(look))
        .child(div().flex_shrink_0().child(say("Clock")))
        .children(none)
        .children(readings)
        .child(rule(look))
        .child(tools(look))
        .child(rule(look))
        .child(line().child(say("Activity")).child(pause).child(clear))
        .children(empty)
        .child(div().flex_1().min_h_0().child(rows))
}
