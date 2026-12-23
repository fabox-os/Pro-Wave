//! The shell with what scrolls, splits and floats: many tracks, the list editors and the Note
//! Pad, a name and a cell being edited, the editor pane dragged taller and the Plugin Manager.

use gpui::{AnyView, App, AppContext, Entity, Window};

use crate::shell::{Pane, Shell};

fn shell(
    pane: Pane,
    window: &mut Window,
    cx: &mut App,
    set_up: impl FnOnce(&mut Shell, &mut Window, &mut gpui::Context<Shell>),
) -> Entity<Shell> {
    let shell = cx.new(|cx| Shell::new(pane, cx));
    shell.update(cx, |shell, cx| {
        shell.focus(window, cx);
        set_up(shell, window, cx);
    });
    shell
}

/// Fifteen tracks, the areas scrolled, both right panes and a velocity being typed in the event
/// list.
pub(super) fn lists(window: &mut Window, cx: &mut App) -> AnyView {
    shell(Pane::Mixer, window, cx, |shell, window, cx| {
        shell.demo_tracks(14, cx);
        shell.demo_show("lists", true, cx);
        shell.demo_show("note-pad", true, cx);
        shell.demo_notes(
            "Verse 2: bring the pad in one bar later.\n\n\
             Mix notes\n- less low end on the kick\n- automate the send of the lead in the \
             chorus, and check it against the reference in mono.",
        );
        shell.demo_scroll(44.0 * 3.0, 56.0 * 5.0, 69.0 * 2.0, window);
        shell.make_lists(window, cx);
        if let Some(table) = shell.event_table().cloned() {
            table.update(cx, |table, cx| {
                table.select([2, 3, 4], cx);
                table.edit(6, 4, "101", window, cx);
            });
        }
    })
    .into()
}

/// The editor pane dragged taller, over scrolled tracks, one of them being renamed.
pub(super) fn editor(window: &mut Window, cx: &mut App) -> AnyView {
    shell(Pane::Editor, window, cx, |shell, window, cx| {
        shell.demo_tracks(20, cx);
        shell.demo_editor_height(470.0, cx);
        shell.demo_scroll(44.0 * 12.0, 56.0 * 20.0, 0.0, window);
        shell.begin_rename("header", 15, window, cx);
    })
    .into()
}

pub(super) fn plugin_manager(window: &mut Window, cx: &mut App) -> AnyView {
    shell(Pane::Mixer, window, cx, |shell, window, cx| {
        shell.open_plugin_manager(window, cx);
    })
    .into()
}
