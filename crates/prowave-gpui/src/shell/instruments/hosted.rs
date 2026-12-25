//! The window of a hosted instrument plug-in: its saved settings, outputs and parameters as
//! sliders (Logic's Controls view), a button for the plug-in's own window, and Reload when it
//! stopped working.

use gpui::{
    div, AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, Styled, Window,
};
use prowave_document::hosted_plugins::{self, settings};
use prowave_document::i18n::tr;
use prowave_document::instrument_automation::Lanes;
use prowave_document::model::{AutoTarget, Project};
use prowave_studio::automation;
use prowave_studio::instrument_slot::{current, Instrument};
use prowave_studio::native_popup::Item;
use prowave_studio::plugin_outputs::{bus_name, choose, make_audible, pair_name};
use prowave_studio::plugin_settings::Ask;
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, virtual_list, CommitBy, Slider, Taper, TextField, TextFieldEvent, Theme};

use super::follow::State;
use super::parts::{self, body, line, weak};
use crate::shell::{Look, Shell, ShellPanel};

const ROW_H: f32 = 22.0;
const NAME_W: f32 = 170.0;
const VALUE_W: f32 = 104.0;
const SLIDER_W: f32 = 200.0;

pub(super) fn is_hosted(p: &Project, track: usize) -> bool {
    let t = p.tracks.get(track);
    matches!(t.map(current), Some(Instrument::Hosted(_)))
}

pub(super) fn content(
    look: &Look,
    track: usize,
    plugin: u32,
    state: &State,
    panel: &ShellPanel,
    height: f32,
) -> gpui::Div {
    let Some(info) = hosted_plugins::info(plugin) else {
        return div();
    };
    let head = body().child(weak(
        look.theme,
        format!("{} · {}", info.vendor, info.format.name()),
    ));
    if hosted_plugins::crashed(plugin) {
        let reload = parts::push(look, "hosted-reload", tr("Reload"), move |session| {
            let Some(fresh) = hosted_plugins::again(plugin) else {
                return;
            };
            if let Some(t) = session.project.tracks.get_mut(track) {
                t.hosted_instrument = fresh;
            }
        });
        return head
            .child(tr("The plug-in stopped working. The track is silent."))
            .child(line().child(reload));
    }
    let Some(instance) = hosted_plugins::instance(plugin) else {
        // Loaded by the engine's next sync, or not at all: say which.
        let text = hosted_plugins::error(plugin).unwrap_or_else(|| tr("Loading…").to_string());
        return head.child(weak(look.theme, text));
    };
    let editor = instance.has_editor().then(|| {
        let open = instance.editor_open();
        let instance = instance.clone();
        line().child(
            parts::button("hosted-editor", tr("Editor"))
                .on(open)
                .on_click(look.on_shell(move |shell, window, cx| {
                    if instance.editor_open() {
                        instance.close_editor();
                    } else if let Some(t) = shell.session.project.tracks.get(track) {
                        instance.open_editor(&t.name, false);
                    }
                    shell.tick(window, cx);
                })),
        )
    });
    let search = panel.fields.first().map(|(field, _)| field.clone());
    let query = state.search.trim().to_lowercase();
    let rows: Vec<usize> = instance
        .params()
        .iter()
        .enumerate()
        .filter(|(_, param)| query.is_empty() || param.name.to_lowercase().contains(&query))
        .map(|(index, _)| index)
        .collect();
    let list = if rows.is_empty() {
        div()
            .p(dp(10.0))
            .child(weak(look.theme, tr("No plug-ins match")))
    } else {
        let (theme, shell, count) = (look.theme, look.shell.clone(), rows.len());
        div().size_full().child(virtual_list(
            "hosted-rows",
            count,
            &panel.rows,
            move |range, _, cx| {
                range
                    .map(|at| row(theme, &shell, track, plugin, rows[at], cx))
                    .collect()
            },
        ))
    };
    let pairs = instance.extra_outputs();
    let top = head
        .children(editor)
        .child(settings_row(look, plugin, panel))
        .children(outputs(look, track, state, pairs))
        .children(search);
    div()
        .flex()
        .flex_col()
        .h(dp(height))
        .child(top)
        .child(div().flex_1().min_h_0().child(list))
}

/// Uses the Settings menu of the hosted plug-in `plugin`.
fn ask(shell: &mut Shell, plugin: u32, ask: Ask) {
    let instance = hosted_plugins::instance(plugin);
    let info = hosted_plugins::info(plugin);
    let (Some(instance), Some(info), Some(config)) = (instance, info, shell.plugin_config()) else {
        return;
    };
    let folder = settings::folder(&config, &info);
    let rows = &mut shell.session.ui.mixer.plugin_settings;
    let row = rows.entry(plugin).or_default();
    row.carry_out(ask, &folder, &instance, &info);
    row.refresh(&folder, 0.0);
}

/// Logic's header: the arrows, the Settings menu, Save As and Delete.
fn settings_row(look: &Look, plugin: u32, panel: &ShellPanel) -> gpui::Div {
    let rows = &look.view().mixer.plugin_settings;
    let row = rows.get(&plugin).cloned().unwrap_or_default();
    let (before, after) = row.neighbours();
    let arrow = |id: &'static str, text: &'static str, to: usize| {
        let name = row.names.get(to).cloned();
        parts::button(id, text)
            .disabled(name.is_none())
            .on_click(look.on_shell(move |shell, window, cx| {
                if let Some(name) = name.clone() {
                    ask(shell, plugin, Ask::Load(name));
                    shell.acted(window, cx);
                }
            }))
    };
    let shown = row.current.clone();
    let names = row.names.clone();
    let menu = parts::menu(
        &look.shell,
        "hosted-setting",
        shown.clone().unwrap_or_else(|| tr("Settings").to_string()),
        170.0,
        move |_| {
            let mut items = vec![
                Item::action(tr("Reset Parameters"), Ask::Reset),
                Item::Separator,
            ];
            for name in &names {
                let on = shown.as_ref() == Some(name);
                items.push(Item::checked(name.clone(), on, Ask::Load(name.clone())));
            }
            items
        },
        move |shell, chosen| ask(shell, plugin, chosen),
    );
    let current = row.current.clone();
    let save_as = parts::button("hosted-save-as", tr("Save As…")).on_click(look.on_shell(
        move |shell, window, cx| {
            let rows = &mut shell.session.ui.mixer.plugin_settings;
            let row = rows.entry(plugin).or_default();
            row.naming = match row.naming {
                None => Some(row.current.clone().unwrap_or_default()),
                Some(_) => None,
            };
            shell.tick(window, cx);
        },
    ));
    let delete = current.map(|name| {
        parts::button("hosted-delete", tr("Delete")).on_click(look.on_shell(
            move |shell, window, cx| {
                ask(shell, plugin, Ask::Delete(name.clone()));
                shell.acted(window, cx);
            },
        ))
    });
    let naming = row.naming.as_ref().and_then(|name| {
        let field = panel.fields.get(1)?.0.clone();
        let valid = settings::file_name(name).is_some();
        let name = name.clone();
        let save = parts::button("hosted-save", tr("Save"))
            .disabled(!valid)
            .on_click(look.on_shell(move |shell, window, cx| {
                ask(shell, plugin, Ask::Save(name.clone()));
                shell.acted(window, cx);
            }));
        Some(line().child(div().w(dp(230.0)).child(field)).child(save))
    });
    let error = row.error.clone().map(|text| parts::error(look.theme, text));
    div()
        .flex()
        .flex_col()
        .gap(dp(4.0))
        .child(
            line()
                .child(arrow("hosted-previous", "◀", before))
                .child(arrow("hosted-next", "▶", after))
                .child(menu)
                .child(save_as)
                .children(delete),
        )
        .children(naming)
        .children(error)
}

/// A folded section with one menu per extra pair of outputs.
fn outputs(look: &Look, track: usize, state: &State, pairs: usize) -> Option<gpui::Div> {
    if pairs == 0 {
        return None;
    }
    let t = look.project().tracks.get(track)?;
    let open = state.outputs_open;
    let fold = parts::button(
        "hosted-outputs",
        format!("{} {}", if open { "▾" } else { "▸" }, tr("Multi-Output")),
    )
    .on_click(look.on_shell(|shell, _, cx| {
        shell.instruments.outputs_open ^= true;
        cx.notify();
    }));
    let rows = (0..pairs).filter(|_| open).map(|pair| {
        let bus = t.hosted_outputs.get(pair).copied().unwrap_or(0);
        let menu = parts::combo(
            &look.shell,
            format!("hosted-output{pair}"),
            bus_name(bus),
            120.0,
            move |_| {
                (0..=prowave_engine::MAX_BUSES as u16)
                    .map(|n| Item::checked(bus_name(n), n == bus, n))
                    .collect()
            },
            move |session: &mut Session, n| {
                let p = &mut session.project;
                let Some(t) = p.tracks.get_mut(track) else {
                    return;
                };
                let before = t.hosted_outputs.clone();
                choose(&mut t.hosted_outputs, pair, n);
                make_audible(p, track, &before);
            },
        );
        line()
            .child(div().w(dp(90.0)).child(pair_name(pair)))
            .child(menu)
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(dp(4.0))
            .child(line().child(fold))
            .children(rows),
    )
}

/// The row of parameter `index`: its name, a slider and its value.
fn row(
    theme: Theme,
    shell: &Entity<Shell>,
    track: usize,
    plugin: u32,
    index: usize,
    cx: &mut App,
) -> AnyElement {
    let empty = || div().h(dp(ROW_H)).into_any_element();
    let p = &shell.read(cx).session.project;
    let Some(t) = p.tracks.get(track) else {
        return empty();
    };
    let Some(instance) = hosted_plugins::instance(plugin) else {
        return empty();
    };
    let Some(param) = instance.params().get(index) else {
        return empty();
    };
    let lane = Lanes::Instrument(t).of(index);
    let free = lane.is_none_or(|(t, target)| automation::editable(t, target));
    let value = match lane {
        Some((t, target)) => automation::shown_value(t, target, p.position_beats),
        None => instance.param(index),
    };
    // A slider move goes through the track's automation, as an effect's does: it sets the
    // plug-in, and in Touch, Latch and Write it is written to the lane.
    let target = u8::try_from(index)
        .ok()
        .map(|param| AutoTarget::Instrument { param });
    let on_edit = parts::held_until(
        shell,
        move |session, value| {
            let t = session.project.tracks.get_mut(track);
            match (t, target) {
                (Some(t), Some(target)) => automation::moved(t, target, value),
                _ => {
                    hosted_plugins::set_param(plugin, index, value);
                }
            }
        },
        move |session| {
            let p = &mut session.project;
            let (beat, playing) = (p.position_beats, p.playing);
            if let (Some(t), Some(target)) = (p.tracks.get_mut(track), target) {
                automation::released(t, target, beat, playing);
            }
        },
    );
    let slider = Slider::new(
        format!("hosted-slider{index}"),
        value,
        Taper::linear(0.0, 1.0),
    )
    .width(SLIDER_W)
    .default_value(param.default)
    .disabled(!free)
    .label(param.name.clone())
    .on_edit(on_edit);
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .h(dp(ROW_H))
        .px(dp(10.0))
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .justify_end()
                .w(dp(NAME_W))
                .min_w_0()
                .child(div().truncate().child(param.name.clone())),
        )
        .child(slider)
        .child(
            div()
                .flex_shrink_0()
                .w(dp(VALUE_W))
                .px(dp(6.0))
                .rounded(dp(3.0))
                .bg(theme.plugin_well)
                .child(div().truncate().child(instance.param_text(index))),
        )
        .into_any_element()
}

impl ShellPanel {
    /// Keeps the Search and Setting name fields of a hosted instrument's window.
    pub(super) fn follow_hosted_fields(
        &mut self,
        track: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.fields.is_empty() {
            let search =
                cx.new(|cx| TextField::new("hosted-search", window, cx).placeholder(tr("Search")));
            let events = cx.subscribe_in(&search, window, |panel, _, event, _, cx| {
                if let TextFieldEvent::Changed(text) = event {
                    let text = text.to_string();
                    panel.shell().update(cx, |shell, cx| {
                        shell.instruments.search = text;
                        cx.notify();
                    });
                }
            });
            self.fields.push((search, events));
            let name = cx.new(|cx| {
                TextField::new("hosted-setting-name", window, cx).placeholder(tr("Setting name"))
            });
            let events = cx.subscribe_in(&name, window, move |panel, _, event, window, cx| {
                let event = event.clone();
                panel.shell().update(cx, |shell, cx| {
                    shell.name_instrument_setting(track, event, window, cx);
                });
            });
            self.fields.push((name, events));
        }
        let shell = self.shell().read(cx);
        let query = shell.instruments.search.clone();
        if let Some((field, _)) = self.fields.first() {
            // A window opened later shows what is searched for.
            let read = field.read(cx);
            if !read.is_editing() && read.text() != query {
                field.update(cx, |field, cx| field.set_text(&query, cx));
            }
        }
        let shell = self.shell().read(cx);
        let t = shell.session.project.tracks.get(track);
        let naming = match t.map(current) {
            Some(Instrument::Hosted(plugin)) => {
                let rows = &shell.session.ui.mixer.plugin_settings;
                rows.get(&plugin).and_then(|r| r.naming.clone())
            }
            _ => None,
        };
        let opened = naming.is_some() && !self.naming;
        self.naming = naming.is_some();
        if let (true, Some((field, _))) = (opened, self.fields.get(1)) {
            let field = field.clone();
            cx.defer_in(window, move |_, window, cx| {
                field.update(cx, |field, cx| {
                    field.set_text(naming.as_deref().unwrap_or_default(), cx);
                    field.select_all(cx);
                    field.focus(window, cx);
                });
            });
        }
    }
}

impl Shell {
    fn name_instrument_setting(
        &mut self,
        track: usize,
        event: TextFieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = self.session.project.tracks.get(track);
        let Some(Instrument::Hosted(plugin)) = t.map(current) else {
            return;
        };
        let rows = &mut self.session.ui.mixer.plugin_settings;
        let row = rows.entry(plugin).or_default();
        match event {
            TextFieldEvent::Changed(text) => row.naming = Some(text.to_string()),
            TextFieldEvent::Commit { text, by } => {
                if by == CommitBy::Enter && settings::file_name(&text).is_some() {
                    ask(self, plugin, Ask::Save(text.to_string()));
                    self.acted(window, cx);
                }
            }
            TextFieldEvent::Cancel => row.naming = None,
        }
        cx.notify();
    }
}
