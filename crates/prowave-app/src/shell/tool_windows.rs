//! The small windows of the control bar's commands: Go to Position, Automation Quick Access,
//! Customize Toolbar and Quick Help. Each is one of the shell's floating windows.

use gpui::{div, App, AppContext, Context, Div, InteractiveElement, ParentElement, Styled, Window};
use prowave_document::i18n::tr;
use prowave_studio::customize_toolbar::CHOICES;
use prowave_studio::goto_position;
use prowave_studio::quick_access::moves_text;
use prowave_ui_kit::{
    dp, scroll_area, Button, ButtonLook, Icon, ScrollAxes, TextField, TextFieldEvent,
};

use super::panel_view::ShellPanel;
use super::{Look, Shell};

/// The most characters of a position or a time.
const MAX_TEXT: usize = 32;
const FIELD_W: f32 = 150.0;

impl Shell {
    /// OK and Return of Go to Position: nothing while the field cannot be read.
    pub(super) fn go_to_position(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let Some(beat) = s.goto.as_ref().and_then(|d| d.target(p)) else {
            return;
        };
        goto_position::go(p, &mut s.tracks, beat);
        s.goto = None;
        self.acted(window, cx);
    }

    /// Escape, outside a text field: closes the window that takes it. Returns whether one did.
    pub(super) fn escape_tool_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let s = &mut self.session.ui;
        let closed = if s.goto.is_some() {
            s.goto = None;
            true
        } else {
            std::mem::take(&mut s.toolbar.customizing)
        };
        if closed {
            self.acted(window, cx);
        }
        closed
    }
}

impl ShellPanel {
    /// Keeps the two fields of Go to Position. When the window opens, the position takes the
    /// keyboard with all of it selected.
    pub(super) fn follow_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fields.is_empty() {
            for (name, by_time) in [("goto-position", false), ("goto-time", true)] {
                let field = cx.new(|cx| TextField::new(name, window, cx).limit(MAX_TEXT));
                let events = cx.subscribe_in(&field, window, move |panel, _, event, window, cx| {
                    let event = event.clone();
                    panel.shell().update(cx, |shell, cx| match event {
                        TextFieldEvent::Changed(text) => {
                            if let Some(d) = shell.session.ui.goto.as_mut() {
                                if by_time {
                                    d.time = text.to_string();
                                } else {
                                    d.position = text.to_string();
                                }
                                d.by_time = by_time;
                            }
                            cx.notify();
                        }
                        TextFieldEvent::Commit { by, .. } => {
                            if by == prowave_ui_kit::CommitBy::Enter {
                                shell.go_to_position(window, cx);
                            }
                        }
                        TextFieldEvent::Cancel => {
                            shell.session.ui.goto = None;
                            shell.acted(window, cx);
                        }
                    });
                });
                self.fields.push((field, events));
            }
        }
        let Some((texts, opening)) = self.shell().update(cx, |shell, _| {
            let d = shell.session.ui.goto.as_mut()?;
            let texts = [d.position.clone(), d.time.clone()];
            Some((texts, std::mem::take(&mut d.focus)))
        }) else {
            return;
        };
        for (i, ((field, _), text)) in self.fields.iter().zip(&texts).enumerate() {
            let read = field.read(cx);
            if opening {
                let (field, text) = (field.clone(), text.clone());
                // Not before it is drawn, and after the key that opened the window is over.
                cx.defer_in(window, move |_, window, cx| {
                    field.update(cx, |field, cx| {
                        field.set_text(&text, cx);
                        if i == 0 {
                            field.select_all(cx);
                            field.focus(window, cx);
                        }
                    });
                });
            } else if !read.is_editing() && read.text() != text {
                field.update(cx, |field, cx| field.set_text(text, cx));
            }
        }
    }
}

/// The body of a tool window.
fn body() -> Div {
    div().flex().flex_col().gap(dp(8.0)).p(dp(12.0))
}

fn buttons() -> Div {
    div().flex().justify_end().gap(dp(8.0))
}

pub(super) fn goto(look: &Look, panel: &ShellPanel) -> Div {
    let Some(d) = look.view().goto.as_ref() else {
        return body();
    };
    let readable = d.target(look.project()).is_some();
    let rows = ["Position", "Time"].into_iter().zip(&panel.fields);
    let cancel = Button::new("goto-cancel")
        .text(tr("Cancel"))
        .width(72.0)
        .on_click(look.act(|s| s.ui.goto = None));
    let ok = Button::new("goto-ok")
        .text(tr("OK"))
        .width(72.0)
        .disabled(!readable)
        .on_click(look.on_shell(|shell, window, cx| shell.go_to_position(window, cx)));
    body()
        .children(rows.map(|(label, (field, _))| {
            div()
                .flex()
                .items_center()
                .gap(dp(12.0))
                .child(div().w(dp(64.0)).child(tr(label)))
                .child(div().w(dp(FIELD_W)).child(field.clone()))
        }))
        .child(buttons().child(cancel).child(ok))
}

pub(super) fn quick_access(look: &Look) -> Div {
    let q = &look.view().quick_access;
    let learn = Button::new("quick-access-learn")
        .text(tr(if q.learning { "Cancel" } else { "Learn" }))
        .width(72.0)
        .on_click(look.act(|s| s.ui.quick_access.toggle_learn()));
    let forget = Button::new("quick-access-forget")
        .text(tr("Forget"))
        .width(72.0)
        .disabled(q.learned.is_none())
        .on_click(look.act(|s| s.ui.quick_access.forget()));
    body()
        .child(q.controller_text())
        .children(
            q.learning
                .then(|| tr("Move a knob or fader of your controller now.")),
        )
        .children(
            moves_text(look.project())
                .map(|text| div().text_color(look.theme.text_dim).child(text)),
        )
        .child(div().flex().gap(dp(8.0)).child(learn).child(forget))
}

/// A box with its entry's name beside it.
fn check(look: &Look, label: &'static str) -> gpui::Stateful<Div> {
    let on = look.view().toolbar.has(label);
    let id = gpui::SharedString::from(format!("toolbar-choice:{label}"));
    let square = Button::new(id.clone())
        .look(ButtonLook::Field)
        .width(13.0)
        .height(13.0)
        .label(tr(label))
        .lit(look.theme.button_on);
    let square = if on {
        square.icon(Icon::Check, 10.0)
    } else {
        square
    };
    div()
        .id(gpui::SharedString::from(format!("row:{id}")))
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .h(dp(20.0))
        .child(look.toggle(square, on, move |s, on| {
            s.ui.toolbar.set(label, on);
            s.ui.toolbar.save();
        }))
        .child(tr(label))
}

pub(super) fn customize(look: &Look, cx: &App) -> Div {
    let mut list = div().flex().flex_col();
    for (i, group) in CHOICES.iter().enumerate() {
        if i > 0 {
            let rule = div().flex_shrink_0().h(dp(1.0)).my(dp(4.0));
            list = list.child(rule.bg(look.theme.split));
        }
        list = list.children(group.iter().map(|&label| check(look, label)));
    }
    let restore = Button::new("toolbar-restore")
        .text(tr("Restore Defaults"))
        .width(120.0)
        .on_click(look.act(|s| {
            s.ui.toolbar.restore_defaults();
            s.ui.toolbar.save();
        }));
    let done = Button::new("toolbar-done")
        .text(tr("Done"))
        .width(72.0)
        .on_click(look.act(|s| s.ui.toolbar.customizing = false));
    body()
        .size_full()
        .child(div().flex_1().min_h_0().child(scroll_area(
            "toolbar-choices",
            &look.scrolls.mappings,
            ScrollAxes::Vertical,
            list,
            cx,
        )))
        .child(buttons().child(restore).child(done))
}

pub(super) fn quick_help() -> Div {
    body().children(prowave_studio::quick_help::lines())
}
