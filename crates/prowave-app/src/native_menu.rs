//! macOS: the menus live in the system menu bar at the top of the screen, as in Logic, instead
//! of a bar inside the window (`menus::IN_WINDOW`). Built with `muda` from the same menu lists
//! as the in-window bar, and run through the same `menus::apply`.
//!
//! What each entry becomes is decided by [`kind`], which is plain data so it is tested on every
//! platform; only [`NativeMenu`] itself is macOS-only.
// Off macOS only the tests use the entry mapping.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use crate::file_commands::FileCmd;
use crate::keys::Key;

#[cfg(any(target_os = "macos", test))]
mod report;

/// What a menu-list entry becomes in the system menu bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// One of macOS's own items, which the system runs (minimize, zoom, full screen…).
    System(SystemItem),
    /// An entry with a check mark that follows `menus::checked`.
    Check,
    /// A plain entry, with Logic's key command if it has one with Cmd. Single-key commands
    /// (Y, I, X) are left to the app, so they never steal typing from a text field.
    Plain(Option<Accel>),
    /// Shown in the app menu on macOS instead (About Pro Wave).
    Skip,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SystemItem {
    Minimize,
    Zoom,
    FullScreen,
    BringAllToFront,
}

/// A key command with Cmd: the letter key and whether Shift is held too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Accel {
    pub key: Key,
    pub shift: bool,
}

pub fn kind(label: &str) -> Kind {
    match label {
        "Minimize" => return Kind::System(SystemItem::Minimize),
        "Zoom" => return Kind::System(SystemItem::Zoom),
        "Enter Full Screen" => return Kind::System(SystemItem::FullScreen),
        "Bring All to Front" => return Kind::System(SystemItem::BringAllToFront),
        "About Pro Wave" => return Kind::Skip,
        _ => {}
    }
    if crate::menus::is_checkable(label) {
        return Kind::Check;
    }
    Kind::Plain(accel(label))
}

/// The accelerator the system menu shows and runs: the file commands' key in Key Commands, if
/// it has Cmd.
fn accel(label: &str) -> Option<Accel> {
    FileCmd::from_menu(label)
        .and_then(|_| crate::menus::shortcut_of(label))
        .filter(|s| s.modifiers.command && !s.modifiers.alt && !s.modifiers.ctrl)
        .map(|s| Accel {
            key: s.key,
            shift: s.modifiers.shift,
        })
}

#[cfg(target_os = "macos")]
pub use mac::NativeMenu;

/// Elsewhere the menus are drawn in the window, so there is nothing to install.
#[cfg(not(target_os = "macos"))]
pub struct NativeMenu;

#[cfg(not(target_os = "macos"))]
impl NativeMenu {
    pub fn update(
        &mut self,
        _: &egui::Context,
        _: &mut crate::model::Project,
        _: &mut crate::UiState,
    ) {
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{accel, kind, Accel, Kind, SystemItem};
    use crate::i18n::{self, tr, Lang};
    use crate::model::Project;
    use crate::{menus, UiState};
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{
        AboutMetadata, CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem,
        Submenu,
    };
    use std::path::PathBuf;
    use std::sync::mpsc;

    const QUIT: &str = "app:quit";
    const RECENT_CLEAR: &str = "recent:clear";
    const RECENT: &str = "recent:";

    /// The installed menu bar. Keep it alive for as long as the window is open.
    pub struct NativeMenu {
        _menu: Menu,
        events: mpsc::Receiver<String>,
        /// Check-mark entries: (label, item, checked, enabled) as last shown.
        checks: Vec<(&'static str, CheckMenuItem, bool, bool)>,
        /// Other entries: (label, item, enabled, accelerator) as last shown.
        plains: Vec<(&'static str, MenuItem, bool, Option<Accel>)>,
        recent_menu: Submenu,
        recent_shown: Vec<PathBuf>,
        /// Every item with its English label, relabelled when the language changes.
        labels: Vec<(&'static str, Label)>,
        /// The language the labels are in.
        lang: Lang,
        /// The check CI runs on the installed menu bar, when asked for (`report`).
        report: Option<super::report::Report>,
    }

    /// A menu-bar item whose text follows the interface language.
    enum Label {
        Item(MenuItem),
        Check(CheckMenuItem),
        Sub(Submenu),
        System(PredefinedMenuItem),
    }

    impl Label {
        fn set_text(&self, text: &str) {
            match self {
                Label::Item(m) => m.set_text(text),
                Label::Check(m) => m.set_text(text),
                Label::Sub(m) => m.set_text(text),
                Label::System(m) => m.set_text(text),
            }
        }
    }

    fn code(key: crate::keys::Key) -> Option<Code> {
        use crate::keys::Key as K;
        const KEYS: [(K, Code); 36] = [
            (K::A, Code::KeyA),
            (K::B, Code::KeyB),
            (K::C, Code::KeyC),
            (K::D, Code::KeyD),
            (K::E, Code::KeyE),
            (K::F, Code::KeyF),
            (K::G, Code::KeyG),
            (K::H, Code::KeyH),
            (K::I, Code::KeyI),
            (K::J, Code::KeyJ),
            (K::K, Code::KeyK),
            (K::L, Code::KeyL),
            (K::M, Code::KeyM),
            (K::N, Code::KeyN),
            (K::O, Code::KeyO),
            (K::P, Code::KeyP),
            (K::Q, Code::KeyQ),
            (K::R, Code::KeyR),
            (K::S, Code::KeyS),
            (K::T, Code::KeyT),
            (K::U, Code::KeyU),
            (K::V, Code::KeyV),
            (K::W, Code::KeyW),
            (K::X, Code::KeyX),
            (K::Y, Code::KeyY),
            (K::Z, Code::KeyZ),
            (K::Num0, Code::Digit0),
            (K::Num1, Code::Digit1),
            (K::Num2, Code::Digit2),
            (K::Num3, Code::Digit3),
            (K::Num4, Code::Digit4),
            (K::Num5, Code::Digit5),
            (K::Num6, Code::Digit6),
            (K::Num7, Code::Digit7),
            (K::Num8, Code::Digit8),
            (K::Num9, Code::Digit9),
        ];
        KEYS.iter().find(|(k, _)| *k == key).map(|(_, c)| *c)
    }

    /// Keys this menu bar cannot show are left to the app.
    fn accelerator(a: Accel) -> Option<Accelerator> {
        let mods = if a.shift {
            Modifiers::META | Modifiers::SHIFT
        } else {
            Modifiers::META
        };
        Some(Accelerator::new(mods, code(a.key)?))
    }

    /// The system menu item for a menu-list entry; check-mark and plain entries are kept in
    /// `checks` / `plains` so `update` can bring them up to date.
    fn entry(
        label: &'static str,
        checks: &mut Vec<(&'static str, CheckMenuItem, bool, bool)>,
        plains: &mut Vec<(&'static str, MenuItem, bool, Option<Accel>)>,
        labels: &mut Vec<(&'static str, Label)>,
    ) -> Option<Box<dyn IsMenuItem>> {
        // Brought up to date by the first `update`.
        let enabled = true;
        let text = Some(tr(label));
        let system = |m: PredefinedMenuItem, labels: &mut Vec<(&'static str, Label)>| {
            labels.push((label, Label::System(m.clone())));
            Box::new(m) as Box<dyn IsMenuItem>
        };
        Some(match kind(label) {
            Kind::Skip => return None,
            Kind::System(SystemItem::Minimize) => {
                system(PredefinedMenuItem::minimize(text), labels)
            }
            Kind::System(SystemItem::Zoom) => system(PredefinedMenuItem::maximize(text), labels),
            Kind::System(SystemItem::FullScreen) => {
                system(PredefinedMenuItem::fullscreen(text), labels)
            }
            Kind::System(SystemItem::BringAllToFront) => {
                system(PredefinedMenuItem::bring_all_to_front(text), labels)
            }
            Kind::Check => {
                let c = CheckMenuItem::with_id(label, tr(label), enabled, false, None);
                checks.push((label, c.clone(), false, enabled));
                labels.push((label, Label::Check(c.clone())));
                Box::new(c)
            }
            Kind::Plain(accel) => {
                let m = MenuItem::with_id(label, tr(label), enabled, accel.and_then(accelerator));
                plains.push((label, m.clone(), enabled, accel));
                labels.push((label, Label::Item(m.clone())));
                Box::new(m)
            }
        })
    }

    impl NativeMenu {
        /// Puts Pro Wave's menus in the system menu bar. Menu clicks wake the app up.
        pub fn install(ctx: &egui::Context) -> Self {
            let (tx, events) = mpsc::channel();
            let wake = ctx.clone();
            MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
                // A line of a pop-up menu (a slot's menu) goes to the widget that opened it.
                if !crate::native_popup::route(&e.id.0) {
                    let _ = tx.send(e.id.0);
                }
                wake.request_repaint();
            }));

            let menu = Menu::new();
            let about = AboutMetadata {
                name: Some("Pro Wave".into()),
                version: Some(env!("CARGO_PKG_VERSION").into()),
                license: Some("GPL-3.0-or-later".into()),
                ..Default::default()
            };
            let app_menu = Submenu::new("Pro Wave", true);
            let quit = MenuItem::with_id(
                QUIT,
                tr("Quit Pro Wave"),
                true,
                Some(Accelerator::new(Modifiers::META, Code::KeyQ)),
            );
            let about = PredefinedMenuItem::about(Some(tr("About Pro Wave")), Some(about));
            let services = PredefinedMenuItem::services(Some(tr("Services")));
            let hide = PredefinedMenuItem::hide(Some(tr("Hide Pro Wave")));
            let hide_others = PredefinedMenuItem::hide_others(Some(tr("Hide Others")));
            let show_all = PredefinedMenuItem::show_all(Some(tr("Show All")));
            let _ = app_menu.append_items(&[
                &about,
                &PredefinedMenuItem::separator(),
                &services,
                &PredefinedMenuItem::separator(),
                &hide,
                &hide_others,
                &show_all,
                &PredefinedMenuItem::separator(),
                &quit,
            ]);
            let _ = menu.append(&app_menu);

            let mut checks = Vec::new();
            let mut plains = Vec::new();
            let mut labels = vec![
                ("Quit Pro Wave", Label::Item(quit.clone())),
                ("About Pro Wave", Label::System(about)),
                ("Services", Label::System(services)),
                ("Hide Pro Wave", Label::System(hide)),
                ("Hide Others", Label::System(hide_others)),
                ("Show All", Label::System(show_all)),
            ];
            let recent_menu = Submenu::new(tr("Open Recent"), true);
            labels.push(("Open Recent", Label::Sub(recent_menu.clone())));
            for (title, items) in menus::MENUS {
                let sub = Submenu::new(tr(title), true);
                labels.push((title, Label::Sub(sub.clone())));
                for &label in items {
                    if label == "-" {
                        let _ = sub.append(&PredefinedMenuItem::separator());
                        continue;
                    }
                    if label == "Open Recent" {
                        let _ = sub.append(&recent_menu);
                        continue;
                    }
                    if let Some(children) = menus::submenu(label) {
                        let inner = Submenu::new(tr(label), true);
                        labels.push((label, Label::Sub(inner.clone())));
                        for &child in children {
                            if child == "-" {
                                let _ = inner.append(&PredefinedMenuItem::separator());
                            } else if let Some(item) =
                                entry(child, &mut checks, &mut plains, &mut labels)
                            {
                                let _ = inner.append(item.as_ref());
                            }
                        }
                        let _ = sub.append(&inner);
                        continue;
                    }
                    let Some(item) = entry(label, &mut checks, &mut plains, &mut labels) else {
                        continue;
                    };
                    let _ = sub.append(item.as_ref());
                }
                let _ = menu.append(&sub);
                match title {
                    "Window" => sub.set_as_windows_menu_for_nsapp(),
                    "Help" => sub.set_as_help_menu_for_nsapp(),
                    _ => {}
                }
            }
            menu.init_for_nsapp();
            let mut native = Self {
                _menu: menu,
                events,
                checks,
                plains,
                recent_menu,
                // Differs from any real list, so the first `update` fills Open Recent.
                recent_shown: vec![PathBuf::from("\0")],
                labels,
                lang: i18n::current(),
                report: super::report::Report::from_env(),
            };
            native.refresh_recent(&[]);
            native
        }

        /// Rebuilds File > Open Recent when the list of projects changed.
        fn refresh_recent(&mut self, paths: &[PathBuf]) {
            if self.recent_shown == paths {
                return;
            }
            while self.recent_menu.remove_at(0).is_some() {}
            for (k, path) in paths.iter().enumerate() {
                let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("?");
                let item = MenuItem::with_id(format!("{RECENT}{k}"), name, true, None);
                let _ = self.recent_menu.append(&item);
            }
            if !paths.is_empty() {
                let _ = self.recent_menu.append(&PredefinedMenuItem::separator());
            }
            let clear = MenuItem::with_id(RECENT_CLEAR, tr("Clear Menu"), !paths.is_empty(), None);
            let _ = self.recent_menu.append(&clear);
            self.recent_shown = paths.to_vec();
        }

        /// Runs the entries picked since the last frame and brings check marks and Open Recent
        /// up to date. Call once per frame, before the panels are drawn.
        pub fn update(&mut self, ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
            while let Ok(id) = self.events.try_recv() {
                if id == QUIT {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else if id == RECENT_CLEAR {
                    s.recent.clear();
                } else if let Some(k) = id.strip_prefix(RECENT) {
                    let path = k
                        .parse::<usize>()
                        .ok()
                        .and_then(|k| s.recent.paths().get(k));
                    if let Some(path) = path.cloned() {
                        s.recent_pick = Some(path);
                        s.file_cmd = Some(crate::file_commands::FileCmd::OpenRecent);
                    }
                } else {
                    menus::apply(&id, p, s);
                }
            }
            for (label, item, shown, was_enabled) in &mut self.checks {
                let now = menus::checked(label, p, s);
                if now != *shown {
                    item.set_checked(now);
                    *shown = now;
                }
                let on = menus::enabled(label, p, s);
                if on != *was_enabled {
                    item.set_enabled(on);
                    *was_enabled = on;
                }
            }
            // While Key Commands waits for a key, the menu bar must not take it.
            let learning = s.key_commands.is_learning();
            for (label, item, was_enabled, shown) in &mut self.plains {
                let on = menus::enabled(label, p, s);
                if on != *was_enabled {
                    item.set_enabled(on);
                    *was_enabled = on;
                }
                let now = if learning { None } else { accel(label) };
                if now != *shown && item.set_accelerator(now.and_then(accelerator)).is_ok() {
                    *shown = now;
                }
            }
            if self.lang != i18n::current() {
                self.lang = i18n::current();
                for (label, item) in &self.labels {
                    item.set_text(tr(label));
                }
                // Open Recent's Clear Menu is rebuilt in the new language.
                self.recent_shown = vec![PathBuf::from("\0")];
            }
            let paths = s.recent.paths().to_vec();
            self.refresh_recent(&paths);
            if let Some(report) = &mut self.report {
                report.frame(ctx, s);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_entries_become_the_systems_own() {
        assert_eq!(kind("Minimize"), Kind::System(SystemItem::Minimize));
        assert_eq!(kind("Zoom"), Kind::System(SystemItem::Zoom));
        assert_eq!(
            kind("Enter Full Screen"),
            Kind::System(SystemItem::FullScreen)
        );
        assert_eq!(
            kind("About Pro Wave"),
            Kind::Skip,
            "it lives in the app menu"
        );
    }

    #[test]
    fn only_cmd_key_commands_are_given_to_the_menu_bar() {
        let save_as = Accel {
            key: Key::S,
            shift: true,
        };
        assert_eq!(kind("Save As…"), Kind::Plain(Some(save_as)));
        assert_eq!(
            kind("Open…"),
            Kind::Plain(Some(Accel {
                key: Key::O,
                shift: false
            }))
        );
        // Y / I / X stay with the app, so typing in a text field still works.
        assert_eq!(kind("Show Library"), Kind::Check);
        assert_eq!(kind("Bounce"), Kind::Plain(None));
    }

    #[test]
    fn every_checkable_entry_is_in_a_menu() {
        for label in crate::menus::CHECKABLE {
            assert!(
                crate::menus::MENUS
                    .iter()
                    .any(|(_, items)| items.contains(label)),
                "{label}"
            );
        }
    }
}
