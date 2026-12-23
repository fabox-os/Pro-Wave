//! What opens the shell's menus, and what their entries do: a change to the demo state where it
//! has one, and the name of the entry in the status line.

use gpui::{App, Context, Pixels, Point, SharedString, Window};
use prowave_ui_kit::{Anchoring, MenuSpec, SlotEvent, Target};

use super::choices::{self, Choice, PluginAct, SlotAct, Toolbar};
use super::Shell;

/// The strip slots that have menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    /// The Audio FX slot of this row.
    Effect(usize),
    Send,
    Input,
    Output,
}

impl Shell {
    /// Shows in the status line the entry that was chosen. Running it comes with lot S.
    pub fn report(&mut self, id: impl Into<SharedString>, cx: &mut Context<Self>) {
        let id = id.into();
        match id.as_ref() {
            "Plugin Manager" => {
                // Later: a panel is opened from its window, which a menu's event does not give.
                if let Some(window) = self.window {
                    let shell = cx.entity();
                    cx.defer(move |cx| {
                        // The window may be closing.
                        let _ = window.update(cx, |_, window, cx| {
                            shell.update(cx, |shell, cx| shell.open_plugin_manager(window, cx));
                        });
                    });
                }
            }
            "Show List Editors" => self.demo.set_lit("lists", !self.demo.is_lit("lists")),
            "Show Project Notes" => {
                self.demo.set_lit("note-pad", !self.demo.is_lit("note-pad"));
            }
            _ => {}
        }
        let status = format!("Chose: {id}");
        if let Some(bar) = &self.bar {
            bar.update(cx, |bar, cx| {
                bar.set_status(Some(status.clone().into()), cx);
            });
        }
        self.demo.status = Some(status);
        cx.notify();
    }

    /// Opens a pop-up or context menu; `pick` is told the id chosen.
    fn show(
        &mut self,
        spec: MenuSpec,
        pick: impl Fn(&mut Shell, &str, &mut Context<Shell>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shell = cx.entity();
        let pick = move |id: SharedString, _: &mut Window, cx: &mut App| {
            shell.update(cx, |shell, cx| {
                pick(shell, &id, cx);
                shell.wake(cx);
                cx.notify();
            });
        };
        self.host
            .update(cx, |host, cx| host.show(spec, pick, window, cx));
    }

    /// The menu of a pop-up button, over its button.
    pub fn open_choice(
        &mut self,
        choice: Choice,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = choices::pop_up(choice, &self.demo);
        let chosen = self.demo.chosen(choice);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Over(target, chosen));
        self.show(
            spec,
            move |shell, id, _| {
                if let Some(set) = menu.action(id) {
                    shell.demo.set_choice(choice, set);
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
        let entries = choices::toolbar_menu(toolbar, &self.demo);
        let spec = MenuSpec::new(entries, Anchoring::Below(target));
        self.show(
            spec,
            |shell, id, cx| shell.report(id.to_string(), cx),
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

    /// What a strip slot asked for.
    pub fn slot_event(
        &mut self,
        channel: usize,
        kind: SlotKind,
        event: SlotEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (event, kind) {
            (SlotEvent::ToggleBypass, SlotKind::Effect(k)) => {
                self.demo.slot(channel, k, SlotAct::Bypass);
                self.wake(cx);
                cx.notify();
            }
            (SlotEvent::Open, SlotKind::Effect(k)) => {
                let name = self.demo.channels[channel].inserts.get(k).map(|i| i.name);
                if let Some(name) = name {
                    self.report(format!("Open {name}"), cx);
                }
            }
            (SlotEvent::Menu(at), SlotKind::Effect(k)) => {
                self.open_plugins(channel, k, at, window, cx);
            }
            (SlotEvent::ContextMenu(at), SlotKind::Effect(k)) => {
                self.open_effect_menu(channel, k, at, window, cx);
            }
            (SlotEvent::Menu(at) | SlotEvent::ContextMenu(at), SlotKind::Send) => {
                self.open_send(channel, at, window, cx);
            }
            (SlotEvent::Menu(at) | SlotEvent::ContextMenu(at), SlotKind::Input) => {
                self.open_input(channel, at, window, cx);
            }
            (SlotEvent::Menu(at) | SlotEvent::ContextMenu(at), SlotKind::Output) => {
                self.open_output(channel, at, window, cx);
            }
            (SlotEvent::Open | SlotEvent::ToggleBypass, _) => {}
        }
    }

    fn open_plugins(
        &mut self,
        channel: usize,
        k: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filled = k < self.demo.channels[channel].inserts.len();
        let menu = choices::plugins(filled);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::At(at));
        self.show(
            spec,
            move |shell, id, cx| {
                let Some(act) = menu.action(id) else { return };
                shell.demo.plug(channel, k, act);
                match act {
                    PluginAct::NoPlugin => shell.report("No Plug-in", cx),
                    PluginAct::Effect(kind) => shell.report(kind.name(), cx),
                }
            },
            window,
            cx,
        );
    }

    fn open_effect_menu(
        &mut self,
        channel: usize,
        k: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inserts = &self.demo.channels[channel].inserts;
        let Some(insert) = inserts.get(k) else { return };
        let menu = choices::effect_slot(insert.bypass, k, inserts.len());
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::At(at));
        self.show(
            spec,
            move |shell, id, cx| {
                let Some(act) = menu.action(id) else { return };
                shell.demo.slot(channel, k, act);
                shell.report(format!("{act:?}"), cx);
            },
            window,
            cx,
        );
    }

    fn open_send(
        &mut self,
        channel: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let strip = &self.demo.channels[channel];
        let bus = strip.send.map(|_| strip.send_bus);
        let on_faders = match self.demo.chosen(Choice::SendsOnFaders) {
            0 => None,
            bus => u16::try_from(bus).ok(),
        };
        let menu = choices::send(bus, on_faders);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::At(at));
        self.show(
            spec,
            move |shell, id, cx| {
                let Some(act) = menu.action(id) else { return };
                shell.demo.send(channel, act);
                shell.report(format!("{act:?}"), cx);
            },
            window,
            cx,
        );
    }

    fn open_input(
        &mut self,
        channel: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = choices::input(self.demo.channels[channel].input);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::At(at));
        self.show(
            spec,
            move |shell, id, _| {
                if let Some(input) = menu.action(id) {
                    shell.demo.channels[channel].input = input;
                }
            },
            window,
            cx,
        );
    }

    fn open_output(
        &mut self,
        channel: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = choices::output(self.demo.channels[channel].output);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::At(at));
        self.show(
            spec,
            move |shell, id, _| {
                if let Some(bus) = menu.action(id) {
                    shell.demo.channels[channel].output = bus;
                }
            },
            window,
            cx,
        );
    }
}
