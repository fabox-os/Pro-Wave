//! The macOS menu bar. The program's menus go to the system, after the application menu macOS
//! expects (About, Services, Hide, Quit), as the egui app's do. Their keys are key bindings
//! that never fire from a window, bound again whenever they change, as when a key command of
//! the user's does. A window of its own (the floating Mixer, a plug-in) has no menus to run:
//! the program runs them for it, on the main window.

use gpui::{App, Context, MenuItem, PromptLevel, SystemMenuType, Window};
use prowave_document::i18n::{tr, trf};
use prowave_ui_kit::{bind_menu_keys, system_menus, MenuCommand};

use super::{menubar, Shell};

/// Gives the system `tree` (see [`menubar::system_tree`]).
pub(super) fn set(tree: &[menubar::Menu], cx: &mut App) {
    // The menu keys are the only key bindings the program has: its fields read keys themselves.
    cx.clear_key_bindings();
    bind_menu_keys(tree, cx);
    let mut menus = system_menus(tree);
    if let Some(application) = menus.first_mut() {
        // Under About, where macOS has it.
        let services = MenuItem::os_submenu(tr("Services").to_string(), SystemMenuType::Services);
        let at = application.items.len().min(2);
        application.items.insert(at, services);
        application.items.insert(at + 1, MenuItem::separator());
    }
    cx.set_menus(menus);
}

impl Shell {
    /// Runs the entries picked while a window other than the main one has the keyboard.
    pub(super) fn listen_to_system_menus(&self, cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        App::on_action(cx, move |command: &MenuCommand, cx| {
            // The shell may be gone.
            let _ = shell.update(cx, |shell, cx| shell.later(command.id.clone(), cx));
        });
    }

    /// The entries of the application menu that are the system's business. Returns whether
    /// `id` was one.
    pub(super) fn application_entry(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match id {
            menubar::HIDE => cx.hide(),
            menubar::HIDE_OTHERS => cx.hide_other_apps(),
            menubar::SHOW_ALL => cx.unhide_other_apps(),
            menubar::ABOUT_APPLICATION => {
                let version = trf("Version {}", &[&env!("CARGO_PKG_VERSION")]);
                let detail = format!("{version}\n{}", trf("Licence: {}", &[&"GPL-3.0-or-later"]));
                // GPUI has no About panel, so this is an alert; nothing waits for its button.
                drop(window.prompt(PromptLevel::Info, "Pro Wave", Some(&detail), &["OK"], cx));
            }
            _ => return false,
        }
        true
    }
}
