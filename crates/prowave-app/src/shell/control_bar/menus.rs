//! The menus of the control bar and the Toolbar: the LCD's display modes, the synchronization
//! menu of its time, the buttons the bar has no room for, and the Toolbar's own.

use gpui::{Context, Pixels, Point, Window};
use prowave_document::i18n::tr;
use prowave_studio::control_bar::LcdMode;
use prowave_studio::sync_menu;
use prowave_ui_kit::{Anchoring, MenuEntry, MenuSpec, Theme};

use super::super::choices;
use super::super::Shell;
use super::fit::BarFit;
use super::items::BarItem;

/// The entry that opens View > Customize Toolbar….
const CUSTOMIZE: &str = "Customize Toolbar…";

impl Shell {
    /// Option-click on Smart Controls switches the menus between dark and light.
    pub(in crate::shell) fn follow_menu_look(&mut self, cx: &mut Context<Self>) {
        let light = self.session.ui.light_menus;
        if light != self.light_menus {
            self.light_menus = light;
            let theme = if light {
                Theme::LOGIC.with_light_menus()
            } else {
                Theme::LOGIC
            };
            cx.set_global(theme);
            cx.refresh_windows();
        }
    }

    /// Shows `entries` at `at`; `run` is told the id chosen, and what it does is one undo step.
    fn bar_menu(
        &mut self,
        entries: Vec<MenuEntry>,
        at: Point<Pixels>,
        run: impl Fn(&mut Shell, &str, &mut Window, &mut Context<Shell>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spec = MenuSpec::new(entries, Anchoring::At(at));
        self.show(spec, run, window, cx);
    }

    /// The LCD's display modes.
    pub(super) fn open_lcd_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = self.session.ui.lcd_mode;
        let entries = LcdMode::ALL
            .into_iter()
            .map(|mode| {
                MenuEntry::item(mode.name(), tr(mode.name()).to_string()).checked(mode == now)
            })
            .collect();
        self.bar_menu(
            entries,
            at,
            |shell, id, window, cx| {
                let mode = LcdMode::from_text(id);
                shell.session.ui.lcd_mode = mode;
                mode.save();
                shell.acted(window, cx);
            },
            window,
            cx,
        );
    }

    /// The right-click menu of the SMPTE time.
    pub(super) fn open_sync_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = sync_menu::items(&self.session.project);
        self.show_at(
            choices::studio_menu(items),
            at,
            |shell, pick, _, _| sync_menu::apply(&mut shell.session.project, pick),
            window,
            cx,
        );
    }

    /// The buttons that do not fit the bar.
    pub(super) fn open_bar_overflow(
        &mut self,
        fit: &BarFit,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hidden: Vec<BarItem> = BarItem::all().filter(|&item| !fit.shows(item)).collect();
        let entries = hidden
            .iter()
            .map(|&item| {
                let entry = MenuEntry::item(item.id(), tr(item.label()).to_string())
                    .enabled(!item.disabled());
                match item.state(&self.session) {
                    Some(on) => entry.checked(on),
                    None => entry,
                }
            })
            .collect();
        self.bar_menu(
            entries,
            at,
            |shell, id, window, cx| {
                if let Some(item) = BarItem::all().find(|item| item.id() == id) {
                    item.press(shell, false, window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// The Toolbar's right-click menu.
    pub(in crate::shell) fn open_toolbar_context(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = vec![MenuEntry::item(CUSTOMIZE, tr(CUSTOMIZE).to_string())];
        self.bar_menu(
            entries,
            at,
            |shell, id, window, cx| shell.pick(id, window, cx),
            window,
            cx,
        );
    }
}
