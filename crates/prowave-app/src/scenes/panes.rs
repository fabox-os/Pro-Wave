//! The shell with what scrolls, splits and floats: many tracks, the list editors and the Note
//! Pad, a name and a cell being edited, the editor pane dragged taller and the Plugin Manager.

use gpui::{AnyView, App, AppContext, Entity, Window};
use prowave_studio::session::Session;

use super::session::{self, session};
use crate::shell::{Shell, StripKey};

fn shell(
    session: Session,
    window: &mut Window,
    cx: &mut App,
    set_up: impl FnOnce(&mut Shell, &mut Window, &mut gpui::Context<Shell>),
) -> Entity<Shell> {
    let shell = cx.new(|cx| Shell::new(session, cx));
    shell.update(cx, |shell, cx| {
        shell.focus(window, cx);
        set_up(shell, window, cx);
    });
    shell
}

/// Fifteen tracks, the areas scrolled, both right panes and a velocity being typed in the event
/// list.
pub(super) fn lists(window: &mut Window, cx: &mut App) -> AnyView {
    shell(session::song(14), window, cx, |shell, window, cx| {
        shell.scroll_to(44.0 * 3.0, 56.0 * 5.0, 69.0 * 2.0, window);
        shell.make_lists(window, cx);
        if let Some(table) = shell.event_table().cloned() {
            table.update(cx, |table, cx| {
                table.select([2, 3, 4], cx);
                table.edit(6, 6, "101", window, cx);
            });
        }
    })
    .into()
}

/// The editor pane dragged taller, over scrolled tracks, one of them being renamed.
pub(super) fn editor(window: &mut Window, cx: &mut App) -> AnyView {
    let mut song = session::song(20);
    song.ui.bottom = prowave_studio::Bottom::PianoRoll;
    shell(song, window, cx, |shell, window, cx| {
        shell.set_editor_height(470.0, cx);
        shell.scroll_to(44.0 * 12.0, 56.0 * 20.0, 0.0, window);
        shell.begin_rename("header", StripKey::Track(15), window, cx);
    })
    .into()
}

pub(super) fn plugin_manager(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = session();
    session.ui.show_plugin_manager = true;
    shell(session, window, cx, |shell, window, cx| {
        shell.set_plugin_source(session::plugins());
        shell.change(|_| {}, window, cx);
    })
    .into()
}
