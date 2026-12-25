//! The MIDI FX window of the selected track: its chain of effects, each with its settings, and
//! Scripter's code editor. The settings are the studio's (`midi_fx_fields`).

use gpui::{
    div, AnyElement, App, AppContext, Context, Div, Entity, InteractiveElement, IntoElement,
    ParentElement, SharedString, Styled, Subscription, Window,
};
use prowave_document::midi_fx::{FxSlot, MidiFx, MAX_FX};
use prowave_document::scripter;
use prowave_studio::midi_fx_fields::{
    add_action, move_up, new_variation, note, rows, varies, Control, Figure, List,
};
use prowave_studio::midi_fx_slot::{self, SlotAction};
use prowave_ui_kit::{
    dp, scroll_area, Anchoring, Button, ButtonLook, DpStyled, DragValue, Icon, MenuButton,
    MenuSpec, ScrollAxes, Target, TextField, TextFieldEvent,
};

use super::choices::{self, say};
use super::panel_view::ShellPanel;
use super::{Look, Param, Shell};

/// The rows of the code editor when the script is short, and the most before it scrolls.
const CODE_ROWS: (usize, usize) = (9, 24);
/// The height of a row of code, in points (estimated).
const CODE_LINE: f32 = 15.0;
const FIGURE_W: f32 = 52.0;

/// The code editor of one Scripter in the chain.
pub(super) struct Script {
    track: usize,
    slot: usize,
    field: Entity<TextField>,
    _events: Subscription,
    /// The script last seen in the project, and what the check of it said.
    checked: (String, Result<(), String>),
}

/// The effect in slot `slot` of track `track`.
fn effect(shell: &Shell, track: usize, slot: usize) -> Option<&MidiFx> {
    let t = shell.session.project.tracks.get(track)?;
    t.midi_fx.get(slot).map(|s| &s.fx)
}

impl Shell {
    /// Changes the chain of `track` and tells the engine when it did.
    fn change_chain(&mut self, track: usize, change: impl FnOnce(&mut Vec<FxSlot>) -> bool) {
        let p = &mut self.session.project;
        let Some(t) = p.tracks.get_mut(track) else {
            return;
        };
        if change(&mut t.midi_fx) {
            p.song_rev += 1;
        }
    }

    /// The same as one undo step.
    fn act_on_chain(
        &mut self,
        track: usize,
        change: impl FnOnce(&mut Vec<FxSlot>) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_chain(track, change);
        self.acted(window, cx);
    }

    /// Opens a list of an effect's settings.
    pub(super) fn open_fx_list(
        &mut self,
        track: usize,
        slot: usize,
        list: List,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((names, now)) = effect(self, track, slot).and_then(|fx| list.choices(fx)) else {
            return;
        };
        let items = names
            .into_iter()
            .enumerate()
            .map(|(i, text)| prowave_studio::native_popup::Item::Action {
                text,
                enabled: true,
                checked: i == now,
                action: i,
            })
            .collect();
        let menu = choices::studio_menu(items);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Over(target, now));
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some(i) = menu.action(id) {
                    shell.act_on_chain(
                        track,
                        |chain| {
                            chain
                                .get_mut(slot)
                                .is_some_and(|s| list.choose(&mut s.fx, i))
                        },
                        window,
                        cx,
                    );
                }
            },
            window,
            cx,
        );
    }

    /// The menu of Add MIDI FX, under its button.
    pub(super) fn open_add_fx(
        &mut self,
        track: usize,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = choices::studio_menu(midi_fx_slot::add_items());
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Below(target));
        self.show(
            spec,
            move |shell, id, window, cx| {
                let Some(SlotAction::Add(kind)) = menu.action(id) else {
                    return;
                };
                shell.act_on_chain(
                    track,
                    |chain| {
                        let add = add_action(chain, kind);
                        add.is_some_and(|action| midi_fx_slot::apply_to(chain, action))
                    },
                    window,
                    cx,
                );
            },
            window,
            cx,
        );
    }

    /// Text typed into a script's editor: the engine gets it, and a burst of typing is one
    /// undo step.
    fn type_script(
        &mut self,
        (track, slot): (usize, usize),
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.to_string();
        self.change_chain(track, |chain| {
            match chain.get_mut(slot).map(|s| &mut s.fx) {
                Some(MidiFx::Scripter { source }) if *source != text => {
                    *source = text;
                    true
                }
                _ => false,
            }
        });
        self.settle(window, cx);
        cx.notify();
    }
}

impl ShellPanel {
    /// Keeps a code editor for every Scripter of the selected track's chain, showing its
    /// script, and checks a script when it changes.
    pub(super) fn follow_midi_fx(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = self.shell().read(cx);
        let p = &shell.session.project;
        let track = p.selected_track;
        let wanted: Vec<(usize, String)> = p.tracks.get(track).map_or_else(Vec::new, |t| {
            t.midi_fx
                .iter()
                .enumerate()
                .filter_map(|(i, s)| match &s.fx {
                    MidiFx::Scripter { source } => Some((i, source.clone())),
                    _ => None,
                })
                .collect()
        });
        self.scripts
            .retain(|s| s.track == track && wanted.iter().any(|(i, _)| *i == s.slot));
        for (slot, source) in wanted {
            let at = self.scripts.iter().position(|s| s.slot == slot);
            let at = at.unwrap_or_else(|| {
                let field = cx.new(|cx| {
                    TextField::new(format!("script-{slot}"), window, cx)
                        .code()
                        .limit(scripter::MAX_SCRIPT_CHARS)
                });
                field.update(cx, |field, cx| field.set_text(&source, cx));
                let events = cx.subscribe_in(&field, window, move |panel, _, event, window, cx| {
                    if let TextFieldEvent::Changed(text) = event {
                        panel.shell().update(cx, |shell, cx| {
                            shell.type_script((track, slot), text, window, cx);
                        });
                    }
                });
                self.scripts.push(Script {
                    track,
                    slot,
                    field,
                    _events: events,
                    checked: (source.clone(), scripter::check(&source)),
                });
                self.scripts.len() - 1
            });
            // Only a script changed under the field replaces its text: by Start Over, an Undo
            // or another project. What is being composed into it is left alone.
            let script = &mut self.scripts[at];
            if script.checked.0 != source {
                if script.field.read(cx).text() != source {
                    script
                        .field
                        .update(cx, |field, cx| field.set_text(&source, cx));
                }
                script.checked = (source.clone(), scripter::check(&source));
            }
        }
    }
}

/// The button of a list that shows its choice.
fn list_button(look: &Look, at: (usize, usize), list: List, fx: &MidiFx, on: bool) -> Div {
    let Some((names, now)) = list.choices(fx) else {
        return div();
    };
    let (track, slot) = at;
    if list == List::Mode {
        // Major and Minor side by side, as two buttons.
        let buttons = names.into_iter().enumerate().map(|(i, name)| {
            let button = Button::new(SharedString::from(format!("fx-mode-{slot}-{i}")))
                .text(name)
                .width(56.0)
                .height(18.0)
                .lit(look.theme.button_on)
                .disabled(!on);
            look.toggle(button, i == now, move |s, _| {
                let chain = s.project.tracks.get_mut(track).map(|t| &mut t.midi_fx);
                let changed = chain
                    .and_then(|c| c.get_mut(slot))
                    .is_some_and(|s| list.choose(&mut s.fx, i));
                if changed {
                    s.project.song_rev += 1;
                }
            })
        });
        return div().flex().gap(dp(2.0)).children(buttons);
    }
    let shell = look.shell.clone();
    let width = match list {
        List::Root => 56.0,
        List::Rate => 72.0,
        List::Chord => 130.0,
        List::Pattern => 110.0,
        _ => 100.0,
    };
    let button = MenuButton::pop_up(
        SharedString::from(format!("fx-{slot}-{list:?}")),
        names.get(now).cloned().unwrap_or_default(),
    )
    .label(list.label())
    .width(width)
    .disabled(!on)
    .on_open(move |target, window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_fx_list(track, slot, list, target, window, cx);
        });
    });
    div()
        .flex()
        .items_center()
        .gap(dp(6.0))
        .child(div().flex_shrink_0().child(list.label()))
        .child(button)
}

/// The value box of a figure.
fn figure_box(look: &Look, at: (usize, usize), figure: Figure, fx: &MidiFx, on: bool) -> Div {
    let Some(value) = figure.get(fx) else {
        return div();
    };
    let (track, slot) = at;
    let (min, max) = figure.range();
    let suffix = figure.suffix();
    let id = SharedString::from(format!("fx-{slot}-{figure:?}"));
    let drag = DragValue::new(id, value, min, max, 1.0)
        .step(1.0)
        .typed()
        .disabled(!on)
        .width(FIGURE_W)
        .height(18.0)
        .label(figure.label())
        .format(move |v| format!("{v}{suffix}"))
        .on_edit(look.edit(Param::MidiFx(track, slot, figure)));
    div()
        .flex()
        .items_center()
        .gap(dp(6.0))
        .child(div().flex_shrink_0().child(figure.label()))
        .child(drag)
}

/// Scripter's editor, what the check of its script said, and Start Over.
fn scripter_body(look: &Look, at: (usize, usize), script: &Script, on: bool) -> Div {
    let (track, slot) = at;
    let lines = script.checked.0.split('\n').count();
    let height = (lines.clamp(CODE_ROWS.0, CODE_ROWS.1) as f32) * CODE_LINE + 12.0;
    let message = match &script.checked.1 {
        Ok(()) => div()
            .debug_selector(|| "script-works".to_string())
            .child(say("The script works")),
        Err(e) => div()
            .debug_selector(|| "script-error".to_string())
            .text_color(gpui::rgb(0xe87060))
            .child(SharedString::from(e.clone())),
    };
    let start_over = Button::new(SharedString::from(format!("fx-start-over-{slot}")))
        .text(say("Start Over"))
        .min_width(90.0)
        .height(20.0)
        .disabled(!on)
        .on_click(look.on_shell(move |shell, window, cx| {
            shell.act_on_chain(
                track,
                |chain| match chain.get_mut(slot).map(|s| &mut s.fx) {
                    Some(MidiFx::Scripter { source }) => {
                        *source = scripter::DEFAULT_SCRIPT.to_string();
                        true
                    }
                    _ => false,
                },
                window,
                cx,
            );
        }));
    let mut editor = div()
        .h(dp(height))
        .flex_shrink_0()
        .child(script.field.clone());
    if !on {
        editor = editor.opacity(0.4);
    }
    div()
        .flex()
        .flex_col()
        .gap(dp(6.0))
        .child(editor)
        .child(message)
        .child(div().flex().child(start_over))
}

/// One effect: its switch and title, the chain buttons and its settings.
fn slot(look: &Look, panel: &ShellPanel, at: (usize, usize), count: usize, s: &FxSlot) -> Div {
    let (track, i) = at;
    let on = s.on;
    let check = Button::new(SharedString::from(format!("fx-on-{i}")))
        .look(ButtonLook::Field)
        .width(13.0)
        .height(13.0)
        .label(midi_fx_slot::title(&s.fx))
        .lit(look.theme.button_on);
    let check = if on {
        check.icon(Icon::Check, 10.0)
    } else {
        check
    };
    let check = look.toggle(check, on, move |s, on| {
        let chain = s.project.tracks.get_mut(track).map(|t| &mut t.midi_fx);
        if let Some(slot) = chain.and_then(|c| c.get_mut(i)) {
            slot.on = on;
            s.project.song_rev += 1;
        }
    });
    let small = |id: &str, text: &'static str, label: &str| {
        Button::new(SharedString::from(format!("fx-{id}-{i}")))
            .text(text)
            .label(say(label))
            .width(20.0)
            .height(16.0)
    };
    let act = move |change: fn(&mut Vec<FxSlot>, usize) -> bool| {
        look.on_shell(move |shell, window, cx| {
            shell.act_on_chain(track, |chain| change(chain, i), window, cx);
        })
    };
    let head = div()
        .flex()
        .items_center()
        .gap(dp(8.0))
        .child(check)
        .child(midi_fx_slot::title(&s.fx))
        .child(div().flex_1())
        .child(
            small("up", "↑", "Move Up")
                .disabled(i == 0)
                .on_click(act(|chain, i| move_up(chain, i))),
        )
        .child(
            small("down", "↓", "Move Down")
                .disabled(i + 1 >= count)
                .on_click(act(|chain, i| move_up(chain, i + 1))),
        )
        .child(small("remove", "×", "Remove").on_click(act(|chain, i| {
            midi_fx_slot::apply_to(chain, SlotAction::Remove(i))
        })));
    let mut body = div()
        .debug_selector(move || format!("fx-slot-{i}"))
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(8.0))
        .py(dp(8.0))
        .border_t_dp(1.0)
        .border_color(look.theme.split)
        .child(head);
    if let Some(script) = panel.scripts.iter().find(|s| s.slot == i) {
        if matches!(s.fx, MidiFx::Scripter { .. }) {
            body = body.child(scripter_body(look, at, script, on));
        }
    }
    for line in rows(&s.fx) {
        let controls: Vec<AnyElement> = line
            .into_iter()
            .map(|control| match control {
                Control::List(list) => list_button(look, at, list, &s.fx, on).into_any_element(),
                Control::Figure(figure) => {
                    figure_box(look, at, figure, &s.fx, on).into_any_element()
                }
            })
            .collect();
        body = body.child(div().flex().flex_wrap().gap(dp(12.0)).children(controls));
    }
    if varies(&s.fx) {
        let again = Button::new(SharedString::from(format!("fx-variation-{i}")))
            .text(say("New Variation"))
            .min_width(110.0)
            .height(20.0)
            .disabled(!on)
            .on_click(act(|chain, i| {
                chain.get_mut(i).is_some_and(|s| new_variation(&mut s.fx))
            }));
        body = body.child(div().flex().child(again));
    }
    if let Some(note) = note(&s.fx) {
        body = body.child(div().text_color(look.theme.text_dim).child(note));
    }
    body
}

pub(super) fn content(look: &Look, panel: &ShellPanel, cx: &App) -> Div {
    let p = look.project();
    let track = p.selected_track;
    let Some(t) = p.tracks.get(track) else {
        return div();
    };
    let mut list = div().flex().flex_col().p(dp(10.0));
    if t.midi_fx.is_empty() {
        list = list.child(
            div()
                .debug_selector(|| "fx-none".to_string())
                .child(say("No MIDI FX on this track")),
        );
    }
    let count = t.midi_fx.len();
    for (i, s) in t.midi_fx.iter().enumerate() {
        list = list.child(slot(look, panel, (track, i), count, s));
    }
    let shell = look.shell.clone();
    let add = MenuButton::pull_down("fx-add", say("Add MIDI FX"))
        .disabled(count >= MAX_FX)
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_add_fx(track, target, window, cx);
            });
        });
    list = list.child(
        div()
            .flex()
            .flex_shrink_0()
            .py(dp(8.0))
            .border_t_dp(1.0)
            .border_color(look.theme.split)
            .child(add),
    );
    div().flex().flex_col().size_full().child(scroll_area(
        "midi-fx",
        &look.scrolls.mappings,
        ScrollAxes::Vertical,
        list,
        cx,
    ))
}

/// The window's title: the track's name is in it.
pub(super) fn title(name: &str) -> String {
    prowave_document::i18n::trf("MIDI FX: {}", &[&name])
}
