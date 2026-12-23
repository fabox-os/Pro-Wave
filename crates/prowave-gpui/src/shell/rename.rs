//! A track renamed where its name stands: in its header or under its strip. A double click puts
//! a field there; Return or a press elsewhere takes the name, Escape leaves it.

use gpui::{
    div, AppContext, Context, Entity, InteractiveElement, MouseButton, ParentElement, SharedString,
    Stateful, Styled, Subscription, Window,
};
use prowave_ui_kit::{TextField, TextFieldEvent};

use super::demo::{MASTER, MAX_TRACK_NAME, STEREO_OUT};
use super::{Look, Shell};

/// The rename under way.
pub(super) struct Rename {
    /// Which of the places that show the name has the field.
    pub place: &'static str,
    pub channel: usize,
    pub field: Entity<TextField>,
    _events: Subscription,
}

impl Shell {
    /// Puts a field over the name of `channel` at `place` ("header", "mixer" or "inspector"),
    /// with the name selected. The outputs keep their names.
    pub fn begin_rename(
        &mut self,
        place: &'static str,
        channel: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if channel == STEREO_OUT || channel == MASTER || channel >= self.demo.channels.len() {
            return;
        }
        // A rename under way elsewhere keeps what was typed.
        if let Some(old) = self.rename.take() {
            let text = old.field.read(cx).text().to_string();
            self.demo.rename(old.channel, &text);
        }
        let name = self.demo.channels[channel].name.clone();
        let home = self.focus.clone();
        let field = cx.new(|cx| {
            TextField::new("rename", window, cx)
                .bare()
                .limit(MAX_TRACK_NAME)
                .home(home)
        });
        field.update(cx, |field, cx| {
            field.set_text(&name, cx);
            field.select_all(cx);
            field.focus(window, cx);
        });
        let events = cx.subscribe(&field, move |shell, _, event, cx| {
            match event {
                TextFieldEvent::Commit { text, .. } => shell.demo.rename(channel, text),
                TextFieldEvent::Cancel => {}
                TextFieldEvent::Changed(_) => return,
            }
            // A newer rename may have taken its place already.
            if shell.rename.as_ref().is_some_and(|r| r.channel == channel) {
                shell.rename = None;
            }
            cx.notify();
        });
        self.rename = Some(Rename {
            place,
            channel,
            field,
            _events: events,
        });
        cx.notify();
    }

    /// The field of the rename under way.
    pub fn rename_field(&self) -> Option<&Entity<TextField>> {
        self.rename.as_ref().map(|rename| &rename.field)
    }
}

/// The name of a strip at `place`, or the field renaming it there.
pub(super) fn name(look: &Look, place: &'static str, channel: usize) -> Stateful<gpui::Div> {
    let id = SharedString::from(format!("name-{place}-{channel}"));
    let selector = id.clone();
    let row = div()
        .id(id)
        .debug_selector(move || selector.to_string())
        .flex()
        .w_full()
        .min_w_0();
    if let Some(rename) = look
        .rename
        .filter(|r| (r.place, r.channel) == (place, channel))
    {
        return row.child(rename.field.clone());
    }
    let shell = look.shell.clone();
    row.overflow_hidden()
        .whitespace_nowrap()
        .child(look.demo.channels[channel].name.clone())
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            if event.click_count == 2 {
                window.prevent_default();
                cx.stop_propagation();
                shell.update(cx, |shell, cx| {
                    shell.begin_rename(place, channel, window, cx);
                });
            }
        })
}
