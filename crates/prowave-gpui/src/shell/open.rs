//! What opens the shell's menus, and what their entries do: each of them a change to the
//! project or to the view, by the studio's own functions.

use gpui::{App, Context, Pixels, Point, SharedString, Window};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::{SendSlot, TrackKind};
use prowave_studio::mixer::{edit, slot_menus};
use prowave_studio::native_popup::Item;
use prowave_studio::new_track_dialog::{self, Entry, NewTrackDialog};
use prowave_studio::stack_dialog::{self, StackChoice};
use prowave_studio::tracks_area::CtxAction;
use prowave_studio::{instrument_slot, midi_out, plugin_picker, send_menu};
use prowave_ui_kit::{Anchoring, MenuSpec, SlotEvent, Target};

use super::choices::{self, Choice, Menu};
use super::toolbars::{self, Toolbar};
use super::{Shell, StripKey, MASTER_STRIP};

/// The strip slots that have menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    /// The Audio FX slot of this row.
    Effect(usize),
    /// The send slot of this row.
    Send(usize),
    Input,
    Output,
    Group,
}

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
    fn show(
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
        self.host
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

    /// What a strip slot asked for.
    pub fn slot_event(
        &mut self,
        channel: StripKey,
        kind: SlotKind,
        event: SlotEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = match channel {
            StripKey::Track(i) if i < self.session.project.tracks.len() => i,
            StripKey::StereoOut => MASTER_STRIP,
            _ => return,
        };
        match (event, kind) {
            (SlotEvent::ToggleBypass, SlotKind::Effect(k)) => {
                self.insert(index, k, edit::InsertAct::Bypass, window, cx);
            }
            (SlotEvent::Open, SlotKind::Effect(k)) => {
                self.insert(index, k, edit::InsertAct::Open, window, cx);
            }
            (SlotEvent::Menu(at), SlotKind::Effect(k)) => {
                self.open_plugins(index, k, at, window, cx);
            }
            (SlotEvent::ContextMenu(at), SlotKind::Effect(k)) => {
                self.open_effect_menu(index, k, at, window, cx);
            }
            (SlotEvent::Menu(at) | SlotEvent::ContextMenu(at), SlotKind::Send(k)) => {
                self.open_send(index, k, at, window, cx);
            }
            (SlotEvent::Menu(at) | SlotEvent::ContextMenu(at), SlotKind::Input) => {
                self.open_input(index, at, window, cx);
            }
            (SlotEvent::Menu(at) | SlotEvent::ContextMenu(at), SlotKind::Output) => {
                self.open_output(index, at, window, cx);
            }
            (SlotEvent::Menu(at) | SlotEvent::ContextMenu(at), SlotKind::Group) => {
                self.open_group(index, at, window, cx);
            }
            (SlotEvent::Open | SlotEvent::ToggleBypass, _) => {}
        }
    }

    fn insert(
        &mut self,
        i: usize,
        k: usize,
        act: edit::InsertAct,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = &mut self.session;
        edit::apply_insert(&mut session.project, &mut session.ui.mixer, i, k, act);
        self.acted(window, cx);
    }

    fn open_plugins(
        &mut self,
        i: usize,
        k: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filled = k < edit::strip_inserts(&self.session.project, i).len();
        let items = plugin_picker::items(&self.session.ui.mixer.recent_picks, filled);
        self.show_at(
            choices::studio_menu(items),
            at,
            move |shell, choice, _, _| {
                let session = &mut shell.session;
                let act = edit::plugin_choice(&mut session.ui.mixer, choice, filled);
                edit::apply_insert(&mut session.project, &mut session.ui.mixer, i, k, act);
            },
            window,
            cx,
        );
    }

    fn open_effect_menu(
        &mut self,
        i: usize,
        k: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inserts = edit::strip_inserts(&self.session.project, i);
        let Some(&fx) = inserts.get(k) else {
            // An empty slot has the plug-in menu only.
            self.open_plugins(i, k, at, window, cx);
            return;
        };
        let items = edit::slot_menu_items(fx, k, inserts.len());
        self.show_at(
            choices::studio_menu(items),
            at,
            move |shell, act, _, _| {
                let session = &mut shell.session;
                edit::apply_insert(&mut session.project, &mut session.ui.mixer, i, k, act);
            },
            window,
            cx,
        );
    }

    fn open_send(
        &mut self,
        i: usize,
        k: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = &self.session.project;
        let Some(track) = p.tracks.get(i) else {
            return;
        };
        let send = track.sends.get(k).copied();
        let aux = slot_menus::aux_bus_names(p);
        let items = send_menu::send_menu_items(send, &aux, self.session.ui.mixer.sends_on_faders);
        self.show_at(
            choices::studio_menu(items),
            at,
            move |shell, act, _, _| shell.send(i, k, act),
            window,
            cx,
        );
    }

    fn send(&mut self, i: usize, k: usize, act: send_menu::SendAct) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let before = slot_menus::send_buses(p, i);
        let Some(track) = p.tracks.get_mut(i) else {
            return;
        };
        let old: Option<SendSlot> = track.sends.get(k).copied();
        let mut new = old;
        let fader = (track.volume_db, track.pan);
        send_menu::apply_send(act, &mut new, &mut s.mixer.sends_on_faders, fader);
        match new {
            Some(send) if old.is_some() => track.sends[k] = send,
            Some(send) => track.sends.push(send),
            None if old.is_some() => {
                track.sends.remove(k);
            }
            None => {}
        }
        slot_menus::add_auxes_for_new_sends(p, i, &before);
    }

    fn open_input(
        &mut self,
        i: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(kind) = self.session.project.tracks.get(i).map(|t| t.kind) else {
            return;
        };
        match kind {
            TrackKind::Audio => {
                self.session.ui.mixer.inputs.refresh();
                let source = self.session.project.tracks[i].input;
                let items = slot_menus::input_items(source, &self.session.ui.mixer.inputs);
                self.show_at(
                    choices::studio_menu(items),
                    at,
                    move |shell, pick, _, _| {
                        let session = &mut shell.session;
                        let inputs = &mut session.ui.mixer.inputs;
                        slot_menus::apply_input(&mut session.project, inputs, i, pick);
                    },
                    window,
                    cx,
                );
            }
            TrackKind::Aux => {
                let items = slot_menus::aux_bus_items(self.session.project.aux_bus_of(i));
                self.show_at(
                    choices::studio_menu(items),
                    at,
                    move |shell, bus, _, _| shell.session.project.set_aux_bus(i, bus),
                    window,
                    cx,
                );
            }
            TrackKind::ExternalMidi => {
                let current = self.session.project.tracks[i].midi_port.clone();
                let items =
                    slot_menus::port_items(current.as_deref(), &midi_out::ports(), |port| port);
                self.show_at(
                    choices::studio_menu(items),
                    at,
                    move |shell, port, _, _| {
                        if let Some(t) = shell.session.project.tracks.get_mut(i) {
                            t.midi_port = port;
                        }
                    },
                    window,
                    cx,
                );
            }
            TrackKind::Instrument | TrackKind::Drummer => {
                let now = instrument_slot::current(&self.session.project.tracks[i]);
                self.show_at(
                    choices::studio_menu(instrument_slot::items(now)),
                    at,
                    move |shell, choice, window, cx| {
                        let Some(t) = shell.session.project.tracks.get_mut(i) else {
                            return;
                        };
                        instrument_slot::pick(t, choice);
                        // The egui app opens the instrument's window here.
                        if instrument_slot::has_window(instrument_slot::current(t)) {
                            shell.unavailable("Instrument window", window, cx);
                        }
                    },
                    window,
                    cx,
                );
            }
            _ => {}
        }
    }

    fn open_output(
        &mut self,
        i: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = self.session.project.tracks.get(i).map(|t| t.output) else {
            return;
        };
        self.show_at(
            choices::studio_menu(slot_menus::output_items(current)),
            at,
            move |shell, bus, _, _| {
                if let Some(t) = shell.session.project.tracks.get_mut(i) {
                    t.output = bus;
                }
            },
            window,
            cx,
        );
    }

    fn open_group(
        &mut self,
        i: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if i >= self.session.project.tracks.len() {
            return;
        }
        self.show_at(
            choices::studio_menu(slot_menus::group_items(&self.session.project, i)),
            at,
            move |shell, pick, _, _| slot_menus::apply_group(&mut shell.session.project, i, pick),
            window,
            cx,
        );
    }
}
