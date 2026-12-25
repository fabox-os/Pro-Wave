//! The MIDI Transform window, laid out as Logic's: a column for each thing a note has, the
//! conditions in the upper box and the operations in the lower one. The fields and what Apply
//! does are the studio's (`transform_fields`, `transform_ui`).

use gpui::{
    div, App, AppContext, Context, Div, InteractiveElement, ParentElement, SharedString, Styled,
    Window,
};
use prowave_document::i18n::tr;
use prowave_document::transform::Preset;
use prowave_document::transform_presets::MOST_NAME;
use prowave_studio::transform_fields::{Field, Figure};
use prowave_studio::transform_ui;
use prowave_ui_kit::{
    dp, scroll_area, Anchoring, Button, ButtonLook, DragValue, MenuButton, MenuSpec, ScrollAxes,
    Target, TextField, TextFieldEvent,
};

use super::choices::{self, say};
use super::panel_view::ShellPanel;
use super::{Look, Param, Shell};
use prowave_studio::native_popup::Item;

/// The width of a column of the two boxes, in points.
const COLUMN_W: f32 = 124.0;
const BOX_W: f32 = 108.0;

/// A list of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Which {
    Presets,
    Operation(Field),
}

/// The preset whose settings the window shows, if any.
fn shown_preset(shell: &Shell) -> Option<Preset> {
    let t = shell.session.ui.transform.t;
    Preset::ALL.into_iter().find(|p| p.transform() == t)
}

impl Shell {
    /// Opens one of the window's pop-ups.
    pub(super) fn open_transform_list(
        &mut self,
        which: Which,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = self.session.ui.transform.t;
        let (names, chosen): (Vec<&'static str>, Option<usize>) = match which {
            Which::Presets => (
                Preset::ALL.map(transform_ui::preset_name).to_vec(),
                shown_preset(self).and_then(|p| Preset::ALL.iter().position(|&x| x == p)),
            ),
            Which::Operation(field) => (field.operations(), Some(field.operation(&t))),
        };
        let items = names
            .into_iter()
            .enumerate()
            .map(|(i, text)| Item::Action {
                text: text.to_string(),
                enabled: true,
                checked: chosen == Some(i),
                action: i,
            })
            .collect();
        let menu = choices::studio_menu(items);
        let anchoring = match chosen {
            Some(chosen) => Anchoring::Over(target, chosen),
            None => Anchoring::Below(target),
        };
        let spec = MenuSpec::new(menu.entries.clone(), anchoring);
        self.show(
            spec,
            move |shell, id, window, cx| {
                let Some(i) = menu.action(id) else {
                    return;
                };
                let view = &mut shell.session.ui.transform;
                match which {
                    Which::Presets => {
                        if let Some(preset) = Preset::ALL.get(i) {
                            view.t = preset.transform();
                        }
                    }
                    Which::Operation(field) => field.choose(&mut view.t, i),
                }
                shell.acted(window, cx);
            },
            window,
            cx,
        );
    }

    /// Apply: one undo step.
    fn apply_transform(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        if let Some((t, r)) = transform_ui::target(p, s) {
            transform_ui::apply_to(p, s, t, r);
            self.acted(window, cx);
        }
    }
}

impl ShellPanel {
    /// Keeps the field of the next preset's name, and reads the saved presets once.
    pub(super) fn follow_transform(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell().update(cx, |shell, _| {
            shell.session.ui.transform.own.load();
        });
        if self.fields.is_empty() {
            let field = cx.new(|cx| {
                TextField::new("transform-name", window, cx)
                    .limit(MOST_NAME)
                    .placeholder(tr("Preset name"))
            });
            let events = cx.subscribe(&field, |panel, _, event, cx| {
                if let TextFieldEvent::Changed(text) = event {
                    let text = text.to_string();
                    panel.shell().update(cx, |shell, cx| {
                        shell.session.ui.transform.name = text;
                        cx.notify();
                    });
                }
            });
            self.fields.push((field, events));
        }
        let name = self.shell().read(cx).session.ui.transform.name.clone();
        if let Some((field, _)) = self.fields.first() {
            let read = field.read(cx);
            if !read.is_editing() && read.text() != name {
                field.update(cx, |field, cx| field.set_text(&name, cx));
            }
        }
    }
}

/// A figure as its box shows it.
fn shown(value: f32, decimals: usize, suffix: &str) -> String {
    let text = format!("{value:.decimals$}");
    let text = match decimals {
        3 => text.trim_end_matches('0').trim_end_matches('.'),
        _ => &text,
    };
    format!("{text}{suffix}")
}

/// A value box of one figure: drag it, or click it and type.
fn value_box(id: SharedString, figure: &Figure, param: Param, look: &Look) -> DragValue {
    let suffix = figure.suffix.clone();
    // A finer drag shows finer figures.
    let decimals = match figure {
        f if f.whole => 0,
        f if f.speed < 0.01 => 3,
        f if f.speed < 1.0 => 2,
        _ => 3,
    };
    let mut drag = DragValue::new(id, figure.value, figure.min, figure.max, figure.speed)
        .typed()
        .width(BOX_W)
        .height(18.0)
        .format(move |v| shown(v, decimals, &suffix))
        .on_edit(look.edit(param));
    if figure.whole {
        drag = drag.step(1.0);
    }
    drag
}

fn column() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .w(dp(COLUMN_W))
}

fn heading(look: &Look, field: Field) -> Div {
    div()
        .text_color(look.theme.label)
        .child(field.label().trim_end_matches(':').to_string())
}

/// The range each field of a note must be in.
fn condition(look: &Look, field: Field) -> Div {
    let t = &look.view().transform.t;
    let (lo, hi) = field.range(t);
    let (min, max) = field.bounds();
    let figure = |value| Figure {
        value,
        min,
        max,
        speed: 1.0,
        whole: field.whole_range(),
        suffix: String::new(),
        before: None,
    };
    let end = |upper: bool, value: f32| {
        let id = format!("tf-range-{field:?}-{upper}");
        value_box(
            id.into(),
            &figure(value),
            Param::TransformRange(field, upper),
            look,
        )
    };
    column()
        .child(heading(look, field))
        .child(end(false, lo))
        .child(div().text_color(look.theme.text_dim).child(say("to")))
        .child(end(true, hi))
}

/// What is done to one field: its list and the figures under it.
fn operation(look: &Look, field: Field) -> Div {
    let t = &look.view().transform.t;
    let names = field.operations();
    let now = field.operation(t);
    let shell = look.shell.clone();
    let list = MenuButton::pop_up(
        SharedString::from(format!("tf-op-{field:?}")),
        names.get(now).copied().unwrap_or_default(),
    )
    .label(field.label())
    .width(BOX_W)
    .on_open(move |target, window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_transform_list(Which::Operation(field), target, window, cx);
        });
    });
    let mut column = column().child(heading(look, field)).child(list);
    for (i, figure) in field.figures(t).iter().enumerate() {
        if let Some(words) = figure.before {
            column = column.child(div().text_color(look.theme.text_dim).child(words));
        }
        let id = format!("tf-figure-{field:?}-{now}-{i}");
        column = column.child(value_box(
            id.into(),
            figure,
            Param::TransformFigure(field, i),
            look,
        ));
    }
    column
}

fn boxed(look: &Look, height: f32) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .justify_center()
        .py(dp(8.0))
        .h(dp(height))
        .rounded(dp(8.0))
        .bg(look.theme.plugin_body)
}

/// Your own presets: press one to use it, save the settings shown under a name.
fn own_presets(look: &Look, panel: &ShellPanel) -> Div {
    let view = &look.view().transform;
    let mut row = div()
        .flex()
        .flex_shrink_0()
        .flex_wrap()
        .items_center()
        .gap(dp(6.0))
        .child(say("My Presets:"));
    for (i, preset) in view.own.list.iter().enumerate() {
        let t = preset.t;
        let use_it = Button::new(("tf-own", i))
            .text(preset.name.clone())
            .min_width(24.0)
            .height(18.0)
            .on_click(look.act(move |s| s.ui.transform.t = t));
        let remove = Button::new(("tf-own-remove", i))
            .look(ButtonLook::Plain)
            .text("×")
            .label(say("Delete"))
            .width(18.0)
            .height(18.0)
            .on_click(look.act(move |s| s.ui.transform.own.delete(i)));
        row = row.child(div().flex().child(use_it).child(remove));
    }
    let save = Button::new("tf-save")
        .text(say("Save Preset"))
        .min_width(90.0)
        .height(20.0)
        .on_click(look.act(|s| {
            let view = &mut s.ui.transform;
            view.own.save(&view.name, view.t);
        }));
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(6.0))
        .child(row)
        .child(
            div()
                .flex()
                .items_center()
                .gap(dp(8.0))
                .child(
                    div()
                        .w(dp(160.0))
                        .children(panel.fields.first().map(|(field, _)| field.clone())),
                )
                .child(save),
        )
}

pub(super) fn content(look: &Look, panel: &ShellPanel, cx: &App) -> Div {
    let body = div().flex().flex_col().size_full();
    if transform_ui::target(look.project(), look.view()).is_none() {
        return body.p(dp(12.0)).child(
            div()
                .debug_selector(|| "tf-none".to_string())
                .child(say("Select an ordinary MIDI region to transform its notes")),
        );
    }
    let preset = shown_preset_name(look);
    let shell = look.shell.clone();
    let presets = MenuButton::pop_up("tf-presets", preset)
        .label(say("Presets:"))
        .width(180.0)
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_transform_list(Which::Presets, target, window, cx);
            });
        });
    let apply = Button::new("tf-apply")
        .text(say("Apply"))
        .width(96.0)
        .on_click(look.on_shell(|shell, window, cx| shell.apply_transform(window, cx)));
    let conditions = Field::ALL
        .into_iter()
        .fold(boxed(look, 112.0), |row, field| {
            row.child(condition(look, field))
        });
    let operations = Field::ALL
        .into_iter()
        .fold(boxed(look, 124.0), |row, field| {
            row.child(operation(look, field))
        });
    let list = div()
        .flex()
        .flex_col()
        .gap(dp(8.0))
        .p(dp(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(dp(8.0))
                .child(say("Presets:"))
                .child(presets),
        )
        .child(own_presets(look, panel))
        .child(div().flex_shrink_0().child(say("Notes that match")))
        .child(conditions)
        .child(div().flex_shrink_0().child(say("What is done to them")))
        .child(operations)
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .child(transform_ui::scope_text(look.view()))
                .child(apply),
        );
    body.child(scroll_area(
        "transform",
        &look.scrolls.mappings,
        ScrollAxes::Both,
        list,
        cx,
    ))
}

fn shown_preset_name(look: &Look) -> SharedString {
    let t = look.view().transform.t;
    let preset = Preset::ALL.into_iter().find(|p| p.transform() == t);
    preset.map_or_else(
        || SharedString::from("—"),
        |p| SharedString::from(transform_ui::preset_name(p)),
    )
}
