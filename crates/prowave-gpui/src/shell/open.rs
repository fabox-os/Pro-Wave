//! What opens the shell's menus, and what their entries do: each of them a change to the
//! project or to the view, by the studio's own functions.

use gpui::{App, Context, Pixels, Point, SharedString, Window};
use prowave_document::i18n::{tr, trf};
use prowave_studio::native_popup::Item;
use prowave_studio::new_track_dialog::{self, Entry, NewTrackDialog};
use prowave_studio::stack_dialog::{self, StackChoice};
use prowave_studio::tracks_area::CtxAction;
use prowave_ui_kit::{Anchoring, MenuSpec, Target};

use super::choices::{self, Choice, Menu};
use super::toolbars::{self, Toolbar};
use super::Shell;

impl Shell {
    /// Shows a right-click menu of the Tracks area at `at`.
    pub(super) fn context_menu(
        &mut self,
        items: Vec<Item<CtxAction>>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if items.is_empty() {
            return;
        }
        let menu = choices::studio_menu_keyed(items, |action| action.shortcut_id());
        self.show_at(
            menu,
            at,
            |shell, action, window, cx| shell.run_ctx(action, window, cx),
            window,
            cx,
        );
    }

    /// Track > Create Track Stack: the two kinds, where the pointer is.
    pub(super) fn open_stack_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = vec![
            Item::Label(tr("Create Track Stack…").to_string()),
            Item::action(tr("Folder Stack"), StackChoice::Folder),
            Item::action(tr("Summing Stack"), StackChoice::Summing),
        ];
        let at = window.mouse_position();
        self.show_at(
            choices::studio_menu(items),
            at,
            |shell, choice, _, _| {
                let (p, s) = (&mut shell.session.project, &mut shell.session.ui);
                s.stack_dialog.choice = choice;
                stack_dialog::create(p, s);
            },
            window,
            cx,
        );
    }

    /// Says in the status line that what was asked for is not here yet.
    pub(super) fn unavailable(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = tr(name);
        self.session.ui.status = Some(trf("{} is not available in this version yet", &[&name]));
        self.tick(window, cx);
    }

    /// Opens a pop-up or context menu; `pick` is told the id chosen.
    pub(super) fn show(
        &mut self,
        spec: MenuSpec,
        pick: impl Fn(&mut Shell, &str, &mut Window, &mut Context<Shell>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shell = cx.entity();
        let pick = move |id: SharedString, window: &mut Window, cx: &mut App| {
            shell.update(cx, |shell, cx| pick(shell, &id, window, cx));
        };
        self.host_of(window)
            .update(cx, |host, cx| host.show(spec, pick, window, cx));
    }

    /// Shows a menu at `at`, and does `run` with what is chosen, as one undo step.
    pub(super) fn show_at<A: Clone + 'static>(
        &mut self,
        menu: Menu<A>,
        at: Point<Pixels>,
        run: impl Fn(&mut Shell, A, &mut Window, &mut Context<Shell>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::At(at));
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some(action) = menu.action(id) {
                    run(shell, action, window, cx);
                    shell.acted(window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// The menu of a pop-up button, over its button.
    pub fn open_choice(
        &mut self,
        choice: Choice,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = choices::pop_up(choice, &self.session);
        let chosen = choice.index(&self.session);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Over(target, chosen));
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some(set) = menu.action(id) {
                    choices::set(choice, &mut shell.session, set);
                    shell.acted(window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// A toolbar's pull-down menu, under its button.
    pub fn open_toolbar(
        &mut self,
        toolbar: Toolbar,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = toolbars::menu(toolbar, &self.session);
        let spec = MenuSpec::new(entries, Anchoring::Below(target));
        self.show(
            spec,
            move |shell, id, window, cx| {
                toolbars::run(toolbar, id, &mut shell.session);
                shell.acted(window, cx);
            },
            window,
            cx,
        );
    }

    /// Where the button of a pop-up or a toolbar menu is.
    pub fn choice_target(&self, choice: Choice) -> Target {
        self.choice_targets[choice as usize].clone()
    }

    pub fn toolbar_target(&self, toolbar: Toolbar) -> Target {
        self.toolbar_targets[toolbar as usize].clone()
    }

    /// The kinds of track to add, where the pointer is: the choices of the New Track dialog.
    pub(super) fn open_new_track(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use new_track_dialog::Choice as Kind;
        let items = [
            Kind::SoftwareInstrument,
            Kind::ExternalMidi,
            Kind::Aria,
            Kind::AudioMic,
            Kind::AudioGuitar,
        ]
        .map(|kind| Item::action(Entry::offered(kind).label, kind))
        .into_iter()
        .collect();
        let at = window.mouse_position();
        self.show_at(
            choices::studio_menu(items),
            at,
            |shell, choice, _, _| {
                let dialog = NewTrackDialog {
                    choice,
                    count: 1,
                    ..NewTrackDialog::default()
                };
                new_track_dialog::add_tracks(&mut shell.session.project, &dialog);
            },
            window,
            cx,
        );
    }
}
