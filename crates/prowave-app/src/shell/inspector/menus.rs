//! The pop-up menus of the inspector: their entries are the studio's, and so is what picking
//! one does.

use gpui::{Context, Window};
use prowave_document::region_midi::{DYNAMICS, GATES};
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::inspector::choices::{self, QuantizePick};
use prowave_studio::inspector::instrument::{self, FileWanted, InstrumentPick, Then};
use prowave_studio::inspector::number::{dynamics_text, gate_text};
use prowave_studio::native_popup::Item;
use prowave_studio::{midi_out, mtc_in};
use prowave_ui_kit::{Anchoring, MenuSpec, Target};

use super::region::change_region;
use crate::shell::choices::{studio_menu, Menu};
use crate::shell::Shell;

/// A pop-up of the inspector: a region by its track and place, or a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum InspectorMenu {
    Quantize(usize, usize),
    Curve(usize, usize),
    Dynamics(usize, usize),
    Gate(usize, usize),
    MidiOutPort(usize),
    Instrument(usize),
    MidiInPort(usize),
    MidiInChannel(usize),
    Flex(usize),
}

impl Shell {
    pub(in crate::shell) fn open_inspector_menu(
        &mut self,
        menu: InspectorMenu,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use InspectorMenu as M;
        let p = &self.session.project;
        let region = |t: usize, r: usize| p.tracks.get(t)?.regions.get(r);
        match menu {
            M::Quantize(t, r) => {
                let Some(params) = region(t, r).map(|r| r.params) else {
                    return;
                };
                let items = choices::quantize_items(p, &params);
                self.below(
                    studio_menu(items),
                    target,
                    window,
                    cx,
                    move |shell, pick, _, _| {
                        let session = &mut shell.session;
                        if pick == QuantizePick::Make {
                            let status = choices::make_groove(&mut session.project, (t, r));
                            session.ui.status = Some(status);
                            return;
                        }
                        change_region(session, (t, r), |params, _| {
                            choices::apply_quantize(params, pick);
                        });
                    },
                );
            }
            M::Curve(t, r) => {
                let Some(params) = region(t, r).map(|r| r.params) else {
                    return;
                };
                let items = choices::curve_items(params.fade_curve);
                self.below(
                    studio_menu(items),
                    target,
                    window,
                    cx,
                    move |shell, curve, _, _| {
                        change_region(&mut shell.session, (t, r), |params, _| {
                            params.fade_curve = curve;
                        });
                    },
                );
            }
            M::Dynamics(t, r) => {
                let Some(params) = region(t, r).map(|r| r.params) else {
                    return;
                };
                let items = choices::value_items(&DYNAMICS, params.midi.dynamics, dynamics_text);
                self.below(
                    studio_menu(items),
                    target,
                    window,
                    cx,
                    move |shell, v, _, _| {
                        change_region(&mut shell.session, (t, r), |params, _| {
                            params.midi.dynamics = v;
                        });
                    },
                );
            }
            M::Gate(t, r) => {
                let Some(params) = region(t, r).map(|r| r.params) else {
                    return;
                };
                let items = choices::value_items(&GATES, params.midi.gate, gate_text);
                self.below(
                    studio_menu(items),
                    target,
                    window,
                    cx,
                    move |shell, v, _, _| {
                        change_region(&mut shell.session, (t, r), |params, _| {
                            params.midi.gate = v;
                        });
                    },
                );
            }
            _ => self.open_track_menu(menu, target, window, cx),
        }
    }

    fn open_track_menu(
        &mut self,
        menu: InspectorMenu,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use InspectorMenu as M;
        let p = &self.session.project;
        match menu {
            M::MidiOutPort(ti) => {
                let Some(t) = p.tracks.get(ti) else { return };
                let items = choices::midi_out_items(t.midi_port.as_deref(), &midi_out::ports());
                self.below(
                    studio_menu(items),
                    target,
                    window,
                    cx,
                    move |shell, port, _, _| {
                        if let Some(t) = shell.session.project.tracks.get_mut(ti) {
                            t.midi_port = port;
                        }
                    },
                );
            }
            M::MidiInPort(ti) => {
                let Some(t) = p.tracks.get(ti) else { return };
                let items = choices::midi_in_items(t.midi_in_port.as_deref(), &mtc_in::ports());
                self.below(
                    studio_menu(items),
                    target,
                    window,
                    cx,
                    move |shell, port, _, _| {
                        if let Some(t) = shell.session.project.tracks.get_mut(ti) {
                            t.midi_in_port = port;
                        }
                    },
                );
            }
            M::MidiInChannel(ti) => {
                let Some(t) = p.tracks.get(ti) else { return };
                let items = choices::midi_channel_items(t.params.midi_in_channel);
                self.below(
                    studio_menu(items),
                    target,
                    window,
                    cx,
                    move |shell, n, _, _| {
                        let p = &mut shell.session.project;
                        if let Some(t) = p.tracks.get_mut(ti) {
                            if t.params.midi_in_channel != n {
                                t.params.midi_in_channel = n;
                                p.song_rev += 1;
                            }
                        }
                    },
                );
            }
            M::Flex(ti) => {
                let Some(t) = p.tracks.get(ti) else { return };
                let items = choices::flex_items(t.params.flex_mode);
                self.below(
                    studio_menu(items),
                    target,
                    window,
                    cx,
                    move |shell, mode, _, _| {
                        let waker = shell.waker();
                        choices::set_flex_mode(&mut shell.session.project, ti, mode, &waker);
                    },
                );
            }
            M::Instrument(ti) => {
                let Some(t) = p.tracks.get(ti) else { return };
                let items = instrument_items(t);
                self.below(
                    studio_menu(items),
                    target,
                    window,
                    cx,
                    move |shell, pick, window, cx| shell.pick_instrument(ti, pick, window, cx),
                );
            }
            _ => {}
        }
    }

    /// Shows a menu under `target`, and does `run` with what is chosen, as one undo step.
    fn below<A: Clone + 'static>(
        &mut self,
        menu: Menu<A>,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
        run: impl Fn(&mut Shell, A, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Below(target));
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

    /// Carries out a choice of the instrument menu, asking for the file it needs.
    fn pick_instrument(
        &mut self,
        ti: usize,
        pick: InstrumentPick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = &mut self.session;
        match instrument::apply(&mut session.project, &mut session.ui, ti, pick) {
            Then::Nothing => {}
            Then::Window => {
                prowave_studio::synth_window::open(&mut self.session.ui, ti);
                self.acted(window, cx);
            }
            Then::File(wanted) => self.ask_instrument(ti, wanted, window, cx),
        }
    }

    fn ask_instrument(
        &mut self,
        ti: usize,
        wanted: FileWanted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.asking {
            return;
        }
        self.asking = true;
        let spec = FileDialogSpec {
            picker: Picker::OpenFile,
            title: None,
            filters: vec![(wanted.name.to_string(), wanted.extensions)],
            file_name: None,
        };
        let answer = (self.pick_file.clone())(spec, window, cx);
        cx.spawn_in(window, async move |shell, cx| {
            let path = answer.await;
            // The window may be gone.
            let _ = shell.update_in(cx, |shell, window, cx| {
                shell.asking = false;
                if let Some(path) = path {
                    let session = &mut shell.session;
                    let (p, s) = (&mut session.project, &mut session.ui);
                    instrument::load(p, s, ti, wanted.pick, path);
                }
                shell.acted(window, cx);
            });
        })
        .detach();
        cx.notify();
    }
}

/// The instrument menu in one list: the Sampler's part is a submenu.
fn instrument_items(t: &prowave_document::model::Track) -> Vec<Item<InstrumentPick>> {
    let menu = instrument::menu(t);
    let mut sampler = menu.sampler;
    if let Some(error) = menu.sampler_error {
        sampler.push(Item::Label(error));
    }
    sampler.extend(menu.sampler_remove);
    let mut items = menu.head;
    items.push(Item::sub(menu.sampler_title, sampler));
    items.extend(menu.foot);
    items.extend(menu.presets);
    items.extend(menu.tail);
    items
}
