//! The Add SysEx window of the Event list: a System Exclusive message typed in hex, put into
//! the region at the playhead (the studio's `sysex`).

use gpui::{div, AppContext, Context, Div, InteractiveElement, ParentElement, Styled, Window};
use prowave_studio::sysex;
use prowave_ui_kit::{dp, Button, TextField, TextFieldEvent};

use super::choices::say;
use super::panel_view::ShellPanel;
use super::{Look, Shell};

/// The most characters typed: each of the message's bytes as "0x00," and room to spare.
const MOST: usize = sysex::MAX_BYTES * 6;

impl Shell {
    /// Insert: one undo step, and the window closes.
    fn insert_sysex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.session.ui.sysex_entry.clone() else {
            return;
        };
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let target = sysex::target(p, s.tracks.selected);
        if let (Ok(bytes), Some((t, r))) = (sysex::parse(&text), target) {
            sysex::insert_typed(p, s, t, r, &bytes);
            s.sysex_entry = None;
            self.acted(window, cx);
        }
    }
}

impl ShellPanel {
    /// Keeps the window's field, showing what has been typed.
    pub(super) fn follow_sysex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fields.is_empty() {
            let field = cx.new(|cx| {
                TextField::new("sysex-bytes", window, cx)
                    .multiline()
                    .limit(MOST)
            });
            let events = cx.subscribe(&field, |panel, _, event, cx| {
                if let TextFieldEvent::Changed(text) = event {
                    let text = text.to_string();
                    panel.shell().update(cx, |shell, cx| {
                        shell.session.ui.sysex_entry = Some(text);
                        cx.notify();
                    });
                }
            });
            self.fields.push((field, events));
        }
        let text = self.shell().read(cx).session.ui.sysex_entry.clone();
        if let (Some(text), Some((field, _))) = (text, self.fields.first()) {
            let read = field.read(cx);
            if !read.is_editing() && read.text() != text {
                field.update(cx, |field, cx| field.set_text(&text, cx));
            }
        }
    }
}

pub(super) fn content(look: &Look, panel: &ShellPanel) -> Div {
    let text = look.view().sysex_entry.clone().unwrap_or_default();
    let parsed = sysex::parse(&text);
    let target = sysex::target(look.project(), look.view().tracks.selected);
    let insert = Button::new("sysex-insert")
        .text(say("Insert"))
        .width(72.0)
        .disabled(parsed.is_err() || target.is_none())
        .on_click(look.on_shell(|shell, window, cx| shell.insert_sysex(window, cx)));
    let cancel = Button::new("sysex-cancel")
        .text(say("Cancel"))
        .width(72.0)
        .on_click(look.act(|s| s.ui.sysex_entry = None));
    let bad = parsed.is_err() && !text.trim().is_empty();
    div()
        .flex()
        .flex_col()
        .gap(dp(8.0))
        .p(dp(10.0))
        .child(say("Bytes in hex, from F0 to F7"))
        .child(
            div()
                .h(dp(56.0))
                .flex_shrink_0()
                .children(panel.fields.first().map(|(field, _)| field.clone())),
        )
        .children(bad.then(|| {
            div()
                .debug_selector(|| "sysex-error".to_string())
                .text_color(gpui::rgb(0xe06050))
                .child(say(
                    "The message must start with F0 and end with F7, in hex",
                ))
        }))
        .children(
            target
                .is_none()
                .then(|| say("Select a MIDI region to add the message to")),
        )
        .child(div().flex().gap(dp(8.0)).child(insert).child(cancel))
}
