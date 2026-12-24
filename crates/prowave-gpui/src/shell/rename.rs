//! A track renamed where its name stands: in its header or under its strip. A double click puts
//! a field there; Return or a press elsewhere takes the name, Escape leaves it.

use gpui::{
    div, AnyWindowHandle, AppContext, Context, Entity, InteractiveElement, MouseButton,
    ParentElement, SharedString, Stateful, Styled, Subscription, Window,
};
use prowave_studio::track_dialogs::{rename_track, MAX_TRACK_NAME};
use prowave_ui_kit::{TextField, TextFieldEvent};

use super::choices::say;
use super::{Look, Shell, StripKey};

/// The rename under way.
pub(super) struct Rename {
    /// Which of the places that show the name has the field.
    pub place: &'static str,
    pub track: usize,
    /// The window the field is in.
    pub window: AnyWindowHandle,
    pub field: Entity<TextField>,
    _events: Subscription,
}

impl Shell {
    /// Puts a field over the name of a track at `place` ("header", "mixer" or "inspector"),
    /// with the name selected. The outputs keep their names.
    pub fn begin_rename(
        &mut self,
        place: &'static str,
        channel: StripKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let StripKey::Track(track) = channel else {
            return;
        };
        // A rename under way elsewhere keeps what was typed.
        if let Some(old) = self.rename.take() {
            let text = old.field.read(cx).text().to_string();
            self.take_name(old.track, &text, window, cx);
        }
        let Some(name) = self
            .session
            .project
            .tracks
            .get(track)
            .map(|t| t.name.clone())
        else {
            return;
        };
        let home = self.home_focus(window).clone();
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
        let events = cx.subscribe_in(&field, window, move |shell, _, event, window, cx| {
            match event {
                TextFieldEvent::Commit { text, .. } => shell.take_name(track, text, window, cx),
                TextFieldEvent::Cancel => {}
                TextFieldEvent::Changed(_) => return,
            }
            // A newer rename may have taken its place already.
            if shell.rename.as_ref().is_some_and(|r| r.track == track) {
                shell.rename = None;
            }
            cx.notify();
        });
        self.rename = Some(Rename {
            place,
            track,
            window: window.window_handle(),
            field,
            _events: events,
        });
        cx.notify();
    }

    fn take_name(&mut self, track: usize, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if rename_track(&mut self.session.project, track, name) {
            self.acted(window, cx);
        }
    }

    /// The field of the rename under way.
    pub fn rename_field(&self) -> Option<&Entity<TextField>> {
        self.rename.as_ref().map(|rename| &rename.field)
    }
}

/// The name of a strip at `place`, or the field renaming it there.
pub(super) fn name(look: &Look, place: &'static str, channel: StripKey) -> Stateful<gpui::Div> {
    let id = SharedString::from(match channel {
        StripKey::Track(track) => format!("name-{place}-{track}"),
        StripKey::StereoOut => format!("name-{place}-out"),
        StripKey::Master => format!("name-{place}-master"),
    });
    let selector = id.clone();
    let row = div()
        .id(id)
        .debug_selector(move || selector.to_string())
        .flex()
        .w_full()
        .min_w_0();
    let row = row.overflow_hidden().whitespace_nowrap();
    let track = match channel {
        StripKey::Track(track) => track,
        StripKey::StereoOut => return row.child(say("Stereo Out")),
        StripKey::Master => return row.child(say("Master")),
    };
    let here = |r: &&Rename| (r.place, r.track, r.window) == (place, track, look.window);
    if let Some(rename) = look.rename.filter(here) {
        return row.child(rename.field.clone());
    }
    let shell = look.shell.clone();
    let text = look
        .project()
        .tracks
        .get(track)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    // A box of its own, so that a name that may wrap wraps within the row.
    row.child(div().flex_1().min_w_0().child(text))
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
