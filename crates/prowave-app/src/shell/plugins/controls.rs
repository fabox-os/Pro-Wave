//! Logic's Controls view, for any plug-in: every parameter as a row with its name, a slider (a
//! pop-up or a switch for a list) and its value. A hosted plug-in's rows are searched and
//! built only while in view; one that stopped working offers Reload.

use gpui::{
    div, AnyElement, AppContext, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window,
};
use prowave_document::hosted_plugins;
use prowave_document::i18n::tr;
use prowave_document::instrument_automation::Lanes;
use prowave_document::model::Insert;
use prowave_document::plugins;
use prowave_engine::FxKind;
use prowave_studio::automation;
use prowave_studio::fxp_common::{choices, side_chain_param, Values};
use prowave_studio::mixer::MASTER_STRIP;
use prowave_ui_kit::{dp, tooltip, virtual_list, Button, Slider, Taper, TextField, TextFieldEvent};

use super::face::{named_choices, Face};
use super::{insert_of, Act};
use crate::shell::{Look, Param, Shell, ShellPanel};

/// The content size of a window that shows its Controls.
pub(super) const SIZE: (f32, f32) = (600.0, 420.0);

const ROW_H: f32 = 24.0;
const NAME_W: f32 = 170.0;
const VALUE_W: f32 = 104.0;
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;

/// The name of a row, right-aligned as Logic sets it.
fn name_cell(name: String) -> gpui::Div {
    div()
        .flex()
        .flex_shrink_0()
        .justify_end()
        .w(dp(NAME_W))
        .min_w_0()
        .child(div().truncate().child(name))
}

/// The value of a row, in a dark field.
fn value_cell(look_theme: prowave_ui_kit::Theme, name: String, text: String) -> impl IntoElement {
    div()
        .id(gpui::SharedString::from(name.clone()))
        .debug_selector(move || name.clone())
        .flex_shrink_0()
        .w(dp(VALUE_W))
        .h(dp(18.0))
        .px(dp(6.0))
        .rounded(dp(3.0))
        .bg(look_theme.plugin_well)
        .text_size(dp(10.5))
        .line_height(dp(18.0))
        .child(div().truncate().child(text))
}

fn row() -> gpui::Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(GAP))
        .h(dp(ROW_H))
        .px(dp(PAD))
}

/// The width a slider gets in a window `width` points wide.
fn slider_width(width: f32) -> f32 {
    (width - 2.0 * PAD - NAME_W - VALUE_W - 2.0 * GAP).max(60.0)
}

pub(super) fn view(
    look: &Look,
    key: u32,
    panel: &ShellPanel,
    (width, height): (f32, f32),
) -> gpui::Div {
    let windows = &look.view().mixer.plugin_windows;
    let Some(shown) = windows.get(key) else {
        return div();
    };
    let Some(insert) = insert_of(look.project(), shown.strip, shown.slot) else {
        return div();
    };
    if insert.hosted != 0 {
        hosted(look, key, insert, panel, (width, height))
    } else {
        built_in(look, key, insert, width)
    }
}

/// The rows of a built-in effect. The side chain is in the header.
fn built_in(look: &Look, key: u32, insert: Insert, width: f32) -> gpui::Div {
    let windows = &look.view().mixer.plugin_windows;
    let Some(shown) = windows.get(key) else {
        return div();
    };
    let stand_in = prowave_studio::fx_ui::stand_in_track();
    let track = match look.project().tracks.get(shown.strip) {
        Some(t) if shown.strip != MASTER_STRIP => t,
        _ => &stand_in,
    };
    let face = Face {
        shell: look.shell.clone(),
        theme: look.theme,
        key,
        strip: String::new(),
        values: Values {
            insert,
            track,
            slot: shown.slot,
            beat: look.project().position_beats,
        },
        accent: super::face::accent(insert.kind, &look.theme),
        reduction: 0.0,
        tap: &look.view().fx_tap,
        analyzer: Default::default(),
        input: 0.0,
        memory: Default::default(),
        field: None,
    };
    let kind = insert.kind;
    if kind == FxKind::Plugin {
        return ladspa(&face, slider_width(width));
    }
    let side = side_chain_param(kind);
    let wide = slider_width(width);
    let mut column = div().flex().flex_col().py(dp(6.0));
    for (i, info) in kind.params().iter().enumerate() {
        if Some(i) == side {
            continue;
        }
        let names = choices(kind, info);
        let listed = names.is_some() || named_choices(kind, info).is_some();
        let control: AnyElement = if names.is_some_and(|n| n == ["Off", "On"]) {
            let on = face.values.value(i) >= 0.5;
            div()
                .w(dp(wide))
                .child(face.switch(i, if on { tr("On") } else { tr("Off") }.into()))
                .into_any_element()
        } else if listed {
            div()
                .w(dp(wide))
                .child(face.choice(i, 160.0))
                .into_any_element()
        } else {
            let taper = Taper::mapped(|v| info.to_norm(v), |n| info.from_norm(n));
            Slider::new(face.id(format!("slider{i}")), face.values.value(i), taper)
                .width(wide)
                .default_value(info.default)
                .disabled(!face.values.free(i))
                .label(info.name)
                .on_edit(face.edit(i))
                .into_any_element()
        };
        let text = if listed {
            String::new()
        } else {
            face.text(i, face.values.value(i))
        };
        let dot = face.values.automated(i).then(|| {
            let id = face.id(format!("auto{i}"));
            div()
                .id(id.clone())
                .debug_selector(move || id.to_string())
                .absolute()
                .left(dp(3.0))
                .top(dp(10.0))
                .size(dp(5.0))
                .rounded(dp(2.5))
                .bg(face.accent)
                .tooltip(tooltip(tr("Automated")))
        });
        column = column.child(
            row()
                .relative()
                .children(dot)
                .child(name_cell(info.name.to_string()))
                .child(control)
                .child(value_cell(look.theme, format!("fx{key}-value{i}"), text)),
        );
    }
    column
}

/// The rows of a LADSPA plug-in's controls, whose settings are positions from 0 to 1.
fn ladspa(face: &Face, wide: f32) -> gpui::Div {
    let mut column = div().flex().flex_col().py(dp(6.0));
    let Some(info) = face.values.insert.plugin.and_then(plugins::info) else {
        return column.child(row().child(tr(
            "This plug-in is not on this computer; the sound passes through.",
        )));
    };
    if info.controls.is_empty() {
        return column.child(row().child(tr("This plug-in has no settings.")));
    }
    for (i, control) in info.controls.iter().enumerate() {
        let norm = face.values.value(i);
        let slider = Slider::new(face.id(format!("slider{i}")), norm, Taper::linear(0.0, 1.0))
            .width(wide)
            .default_value(control.to_norm(control.clamp(control.default)))
            .disabled(!face.values.free(i))
            .label(control.name.clone())
            .on_edit(face.edit(i));
        column = column.child(
            row()
                .child(name_cell(control.name.clone()))
                .child(slider)
                .child(value_cell(
                    face.theme,
                    format!("fx{}-value{i}", face.key),
                    control.text(control.at_norm(norm)),
                )),
        );
    }
    column
}

/// A hosted plug-in's Controls: what is wrong with it, or the search field and the rows.
fn hosted(
    look: &Look,
    key: u32,
    insert: Insert,
    panel: &ShellPanel,
    (width, height): (f32, f32),
) -> gpui::Div {
    let dim = look.theme.text_dim;
    let note = |text: String| div().px(dp(PAD)).py(dp(10.0)).child(text);
    if hosted_plugins::crashed(insert.hosted) {
        let (shell, id) = (look.shell.clone(), format!("fx{key}-reload"));
        return div()
            .flex()
            .flex_col()
            .items_start()
            .child(note(
                tr("The plug-in stopped working. The sound passes through its slot.").to_string(),
            ))
            .child(
                div().px(dp(PAD)).child(
                    Button::new(gpui::SharedString::from(id))
                        .text(tr("Reload"))
                        .width(72.0)
                        .on_click(move |window, cx| {
                            shell.update(cx, |shell, cx| {
                                shell.plugin_act(key, Act::Reload, window, cx);
                            });
                        }),
                ),
            );
    }
    let Some(instance) = hosted_plugins::instance(insert.hosted) else {
        // Loaded by the engine's next sync, or not at all: say which.
        let text =
            hosted_plugins::error(insert.hosted).unwrap_or_else(|| tr("Loading…").to_string());
        return div().text_color(dim).child(note(text));
    };
    let windows = &look.view().mixer.plugin_windows;
    let Some(shown) = windows.get(key).cloned() else {
        return div();
    };
    let query = shown.search.trim().to_lowercase();
    let rows: Vec<usize> = instance
        .params()
        .iter()
        .enumerate()
        .filter(|(_, param)| query.is_empty() || param.name.to_lowercase().contains(&query))
        .map(|(index, _)| index)
        .collect();
    let search = panel.fields.first().map(|(field, _)| {
        div()
            .id(("plugin-search", key as usize))
            .debug_selector(move || format!("fx{key}-search"))
            .px(dp(PAD))
            .py(dp(6.0))
            .flex_shrink_0()
            .child(field.clone())
    });
    let body = if rows.is_empty() {
        div()
            .text_color(look.theme.text_dim)
            .child(note(tr("No plug-ins match").to_string()))
    } else {
        let (theme, shell) = (look.theme, look.shell.clone());
        let wide = slider_width(width);
        let count = rows.len();
        virtual_list("plugin-rows", count, &panel.rows, move |range, _, cx| {
            range
                .map(|at| hosted_row(theme, &shell, key, rows[at], wide, cx))
                .collect()
        })
    };
    div()
        .flex()
        .flex_col()
        .h(dp(height))
        .children(search)
        .child(div().flex_1().min_h_0().child(body))
}

/// The row of parameter `index` of the hosted plug-in of the window `key`.
fn hosted_row(
    theme: prowave_ui_kit::Theme,
    shell: &gpui::Entity<Shell>,
    key: u32,
    index: usize,
    wide: f32,
    cx: &mut gpui::App,
) -> AnyElement {
    let empty = || row().into_any_element();
    let session = &shell.read(cx).session;
    let Some(shown) = session.ui.mixer.plugin_windows.get(key) else {
        return empty();
    };
    let p = &session.project;
    let Some(insert) = insert_of(p, shown.strip, shown.slot) else {
        return empty();
    };
    let Some(instance) = hosted_plugins::instance(insert.hosted) else {
        return empty();
    };
    let Some(param) = instance.params().get(index) else {
        return empty();
    };
    let lanes = match p.tracks.get(shown.strip) {
        Some(t) if shown.strip != MASTER_STRIP => Lanes::Effect(t, shown.slot),
        _ => Lanes::None,
    };
    let lane = lanes.of(index);
    let free = lane.is_none_or(|(t, target)| automation::editable(t, target));
    let value = match lane {
        Some((t, target)) => automation::shown_value(t, target, p.position_beats),
        None => instance.param(index),
    };
    let on_edit = {
        let shell = shell.clone();
        move |&edit: &prowave_ui_kit::Edit, window: &mut Window, cx: &mut gpui::App| {
            shell.update(cx, |shell, cx| {
                shell.edit(Param::Effect(key, index), edit, window, cx);
            });
        }
    };
    let slider = Slider::new(
        gpui::SharedString::from(format!("fx{key}-slider{index}")),
        value,
        Taper::linear(0.0, 1.0),
    )
    .width(wide)
    .default_value(param.default)
    .disabled(!free)
    .label(param.name.clone())
    .on_edit(on_edit);
    row()
        .child(name_cell(param.name.clone()))
        .child(slider)
        .child(value_cell(
            theme,
            format!("fx{key}-value{index}"),
            instance.param_text(index),
        ))
        .into_any_element()
}

impl ShellPanel {
    /// Keeps the Search and name fields of the plug-in window `key`.
    pub(crate) fn follow_plugin_fields(
        &mut self,
        key: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.fields.is_empty() {
            let search = cx.new(|cx| {
                TextField::new(format!("fx{key}-find"), window, cx).placeholder("Search")
            });
            let events = cx.subscribe_in(&search, window, move |panel, _, event, window, cx| {
                if let TextFieldEvent::Changed(text) = event {
                    let text = text.to_string();
                    panel.shell().update(cx, |shell, cx| {
                        let windows = &mut shell.session.ui.mixer.plugin_windows;
                        if let Some(w) = windows.get_mut(key) {
                            w.search = text;
                        }
                        shell.settle(window, cx);
                    });
                }
            });
            self.fields.push((search, events));
            let name = cx.new(|cx| {
                TextField::new(format!("fx{key}-setting-name"), window, cx)
                    .placeholder("Setting name")
            });
            let events = cx.subscribe_in(&name, window, move |panel, _, event, window, cx| {
                let event = event.clone();
                panel.shell().update(cx, |shell, cx| {
                    shell.name_setting(key, event, window, cx);
                });
            });
            self.fields.push((name, events));
        }
        let shell = self.shell().read(cx);
        let windows = &shell.session.ui.mixer.plugin_windows;
        let search = windows.get(key).map(|w| w.search.clone());
        let naming = shell.plugin(key).and_then(|(_, insert)| {
            let rows = &shell.session.ui.mixer.plugin_settings;
            rows.get(&insert.hosted).and_then(|r| r.naming.clone())
        });
        // A window shown another plug-in starts with an empty search.
        if let (Some((field, _)), Some(search)) = (self.fields.first(), search) {
            if field.read(cx).text() != search {
                field.update(cx, |field, cx| field.set_text(&search, cx));
            }
        }
        let opened = naming.is_some() && !self.naming;
        self.naming = naming.is_some();
        let Some((field, _)) = self.fields.get(1) else {
            return;
        };
        if opened {
            let field = field.clone();
            // Not before the field has been drawn once: until then the window's own focus
            // does not count it as inside, and takes the keys back.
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
    fn name_setting(
        &mut self,
        key: u32,
        event: TextFieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        let rows = &mut self.session.ui.mixer.plugin_settings;
        let row = rows.entry(insert.hosted).or_default();
        match event {
            TextFieldEvent::Changed(text) => {
                row.naming = Some(text.to_string());
                self.settle(window, cx);
            }
            TextFieldEvent::Commit { text, by } => {
                if by == prowave_ui_kit::CommitBy::Enter {
                    self.plugin_act(key, Act::Save(text.to_string()), window, cx);
                }
            }
            TextFieldEvent::Cancel => {
                row.naming = None;
                self.settle(window, cx);
            }
        }
    }
}
