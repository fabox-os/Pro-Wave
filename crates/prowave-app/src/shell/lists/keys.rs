//! The keys of a list the pointer is over: Delete, and on the Event tab Select All and the
//! clipboard. The List Editors' other keys are key commands of their own.

use gpui::{Context, Window};
use prowave_studio::event_list::ListTab;
use prowave_studio::event_menus::Command;
use prowave_studio::keys::dispatch::Press;
use prowave_studio::keys::Key;
use prowave_studio::tempo_list::Kind;

use super::super::Shell;

impl Shell {
    /// Takes `press` if it is one of the list under the pointer's. Returns whether it did.
    pub(in crate::shell) fn list_key(
        &mut self,
        press: &Press,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(tab) = self.list_under_pointer(window, cx) else {
            return false;
        };
        let held = press.modifiers;
        let plain = !held.command && !held.ctrl && !held.alt && !held.mac_cmd;
        let delete = plain && matches!(press.key, Key::Delete | Key::Backspace);
        match tab {
            ListTab::Events => {
                let clipboard = held.command && !held.alt && !held.shift;
                let command = match press.key {
                    _ if delete => Command::Delete,
                    Key::A if clipboard => Command::SelectAll,
                    Key::C if clipboard => Command::Copy,
                    Key::X if clipboard => Command::Cut,
                    Key::V if clipboard => Command::Paste,
                    _ => return false,
                };
                self.run_event_command(command, window, cx);
            }
            ListTab::Tempo if delete => self.delete_change(Kind::Tempo, window, cx),
            ListTab::Signature if delete => self.delete_change(Kind::Signature, window, cx),
            _ => return false,
        }
        true
    }
}

impl Shell {
    /// Whether the Event table itself has the keyboard.
    pub(in crate::shell) fn event_table_focused(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> bool {
        use gpui::Focusable;
        self.session.ui.show_lists
            && self
                .lists
                .as_ref()
                .is_some_and(|l| l.events.read(cx).focus_handle(cx).is_focused(window))
    }

    /// The list whose rows the pointer is over, in the main window. Where the pointer is is
    /// asked rather than what is hovered: GPUI reports nothing as hovered after a key.
    fn list_under_pointer(&self, window: &Window, cx: &Context<Self>) -> Option<ListTab> {
        // The Project Chooser covers the lists, whose bounds are those of the last time they
        // were drawn.
        let covered = self.session.ui.chooser.is_some() || self.panel_of(window).is_some();
        if !self.session.ui.show_lists || covered {
            return None;
        }
        let lists = self.lists.as_ref()?;
        let tab = self.session.ui.lists.tab;
        let table = match tab {
            ListTab::Events => &lists.events,
            ListTab::Markers => &lists.markers,
            ListTab::Tempo => &lists.tempo,
            ListTab::Signature => &lists.signature,
        };
        let rows = table.read(cx).scroll().bounds();
        rows.contains(&window.mouse_position()).then_some(tab)
    }
}
