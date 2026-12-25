//! The Key Commands window: search the commands, give them keys (press to learn), clear and
//! reset them, resolve conflicts, and save, load, import and export presets.

use std::rc::Rc;

use gpui::{
    div, AnyElement, App, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window,
};
use prowave_document::i18n::tr;
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::keys::command::Command;
use prowave_studio::keys::keymap::{self, Keymap};
use prowave_studio::keys::window::{
    conflict_lines, count_text, find, keys_text, listed, name_of, preset_label, used_by_text,
    BUILTINS,
};
use prowave_studio::keys::Shortcut;
use prowave_studio::native_popup::Item;
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, virtual_list, Button, ButtonLook, Theme};

use super::super::choices::say;
use super::super::menubar::shortcut_text;
use super::super::panel_view::ShellPanel;
use super::super::{Look, Shell};
use super::widgets::{button, line, pop_up};

const ROW_H: f32 = 22.0;
const KEYS_W: f32 = 180.0;
const LEARN_W: f32 = 100.0;

/// A line of the list.
enum Row {
    Section(&'static str),
    Command(&'static Command),
}

/// A key as the menus print it.
fn key_text(shortcut: Shortcut) -> String {
    shortcut_text(shortcut, cfg!(target_os = "macos"))
}

impl Shell {
    /// Import… and Export…: the file asked for, then read or written.
    fn key_file(&mut self, export: bool, window: &mut Window, cx: &mut Context<Self>) {
        let picker = if export {
            Picker::SaveFile
        } else {
            Picker::OpenFile
        };
        let spec = FileDialogSpec::new(picker).filter(tr("Key Commands"), &["json"]);
        let spec = if export {
            spec.name("key-commands.json".to_string())
        } else {
            spec
        };
        self.pick_then(spec, window, cx, move |shell, path, _, _| {
            let keys = &mut shell.session.ui.key_commands;
            if export {
                keys.export(&path);
            } else {
                keys.import(&path);
            }
        });
    }
}

fn presets(look: &Look, panel: &ShellPanel, map: &Keymap) -> Div {
    let st = &look.view().key_commands;
    let user = st.user_presets();
    let own = user.contains(&map.preset);
    let current = map.preset.clone();
    let chooser = pop_up(
        look,
        "key-preset",
        preset_label(&map.preset),
        170.0,
        move |s| {
            let user = s.ui.key_commands.user_presets();
            BUILTINS
                .iter()
                .map(|name| name.to_string())
                .chain(user)
                .map(|name| Item::checked(preset_label(&name), name == current, name))
                .collect()
        },
        |s: &mut Session, name: String| s.ui.key_commands.choose_preset(&name),
    );
    let name = panel.fields.first().map(|(field, _)| field.clone());
    let save = button("key-save", "Save as Preset")
        .disabled(st.savable_name().is_none())
        .on_click(look.act(|s| s.ui.key_commands.save_preset()));
    let delete = button("key-delete", "Delete Preset")
        .disabled(!own)
        .on_click(look.act(|s| s.ui.key_commands.delete_preset()));
    let import = button("key-import", "Import…")
        .on_click(look.on_shell(|shell, window, cx| shell.key_file(false, window, cx)));
    let export = button("key-export", "Export…")
        .on_click(look.on_shell(|shell, window, cx| shell.key_file(true, window, cx)));
    let reset = button("key-reset-all", "Reset All")
        .on_click(look.act(|s| s.ui.key_commands.apply(Keymap::default())));
    line()
        .flex_wrap()
        .child(say("Preset"))
        .child(chooser)
        .child(say("Name"))
        .child(div().w(dp(130.0)).children(name))
        .child(save)
        .child(delete)
        .child(import)
        .child(export)
        .child(reset)
}

/// The question of a key other commands have, and the list of the conflicts there are.
fn conflicts(look: &Look, map: &Keymap) -> Div {
    let warn = look.theme.meter_yellow;
    let st = &look.view().key_commands;
    let question = st.pending.and_then(|(id, key, _)| {
        let command = find(id)?;
        let replace = button("key-replace", "Replace")
            .on_click(look.act(|s| s.ui.key_commands.replace_pending()));
        let cancel = button("key-replace-cancel", "Cancel")
            .on_click(look.act(|s| s.ui.key_commands.pending = None));
        Some(
            line()
                .flex_wrap()
                .child(
                    div()
                        .text_color(warn)
                        .child(used_by_text(map, command, &key, &key_text)),
                )
                .child(replace)
                .child(cancel),
        )
    });
    let found = conflict_lines(map, &key_text)
        .into_iter()
        .map(|text| div().text_color(warn).child(text));
    div().flex().flex_col().children(question).children(found)
}

/// What a row draws with.
struct Rows {
    rows: Vec<Row>,
    map: Keymap,
    waiting: Option<&'static str>,
    shell: Entity<Shell>,
}

impl Rows {
    /// A button of a row that changes the Key Commands.
    fn act(
        &self,
        id: String,
        text: SharedString,
        width: f32,
        enabled: bool,
        change: impl Fn(&mut Session) + 'static,
    ) -> Button {
        let shell = self.shell.clone();
        Button::new(SharedString::from(id))
            .text(text)
            .width(width)
            .height(18.0)
            .disabled(!enabled)
            .on_click(move |window: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| {
                    change(&mut shell.session);
                    shell.acted(window, cx);
                });
            })
    }

    fn row(&self, i: usize, cx: &App) -> Option<AnyElement> {
        let theme = *cx.global::<Theme>();
        let base = div()
            .flex()
            .items_center()
            .gap(dp(6.0))
            .w_full()
            .h(dp(ROW_H))
            .px(dp(4.0));
        let c = match self.rows.get(i)? {
            Row::Section(group) => {
                let title = div().text_color(theme.text_dim).child(say(group));
                return Some(base.child(title).into_any_element());
            }
            Row::Command(c) => *c,
        };
        let id = c.id;
        let keys = self.map.keys(c).len();
        let waiting = self.waiting == Some(id);
        let learn = if waiting {
            say("Press a key…")
        } else {
            say("Learn")
        };
        let learn = self
            .act(format!("key-learn-{id}"), learn, LEARN_W, true, move |s| {
                s.ui.key_commands.toggle_learn(id);
            })
            .look(ButtonLook::Plain)
            .on(waiting);
        let more = self
            .act(
                format!("key-add-{id}"),
                "+".into(),
                22.0,
                keys > 0 && keys < keymap::MAX_KEYS,
                move |s| s.ui.key_commands.learn_another(id),
            )
            .tooltip(say("Add another key"));
        let clear = self.act(
            format!("key-clear-{id}"),
            say("Clear"),
            60.0,
            keys > 0,
            move |s| {
                if let Some(c) = find(id) {
                    s.ui.key_commands.edit(|m| m.set(c, &[]));
                }
            },
        );
        let reset = self.act(
            format!("key-reset-{id}"),
            say("Reset"),
            60.0,
            self.map.is_changed(c),
            move |s| {
                if let Some(c) = find(id) {
                    s.ui.key_commands.edit(|m| m.reset(c));
                }
            },
        );
        let name = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .child(name_of(c));
        let shown = div()
            .flex_shrink_0()
            .w(dp(KEYS_W))
            .overflow_hidden()
            .whitespace_nowrap()
            .child(keys_text(&self.map, c, &key_text));
        let row = base
            .child(name)
            .child(shown)
            .child(learn)
            .child(more)
            .child(clear)
            .child(reset);
        let row = if i % 2 == 1 {
            row.bg(theme.row_alt)
        } else {
            row
        };
        Some(row.into_any_element())
    }
}

pub(super) fn content(look: &Look, panel: &ShellPanel) -> Div {
    let st = &look.view().key_commands;
    let map = keymap::with(Keymap::clone);
    let rows: Vec<Row> = listed(&map, &st.search, &key_text)
        .into_iter()
        .flat_map(|(group, commands)| {
            std::iter::once(Row::Section(group)).chain(commands.into_iter().map(Row::Command))
        })
        .collect();
    let count = rows.len();
    let search = panel.fields.get(1).map(|(field, _)| field.clone());
    let head = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(8.0))
        .p(dp(10.0))
        .child(presets(look, panel, &map))
        .child(
            line()
                .child(say("Search"))
                .child(div().w(dp(240.0)).children(search))
                .child(count_text(&map)),
        )
        .children(
            st.message
                .clone()
                .map(|m| div().text_color(look.theme.meter_red).child(m)),
        )
        .child(conflicts(look, &map));
    let shown = Rc::new(Rows {
        rows,
        map,
        waiting: st.learning.map(|(id, _)| id),
        shell: look.shell.clone(),
    });
    let list = virtual_list("key-list", count, &panel.rows, move |range, _, cx| {
        range.filter_map(|i| shown.row(i, cx)).collect()
    });
    div()
        .debug_selector(|| "key-commands-window".to_string())
        .flex()
        .flex_col()
        .size_full()
        .child(head)
        .child(div().h(dp(1.0)).flex_shrink_0().bg(look.theme.split))
        .child(div().flex_1().min_h_0().child(list))
}
