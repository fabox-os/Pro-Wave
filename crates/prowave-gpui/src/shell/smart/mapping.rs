//! The mapping view under the knobs: the chosen knob's name and what it moves, over which part
//! of each control's range.

use gpui::{
    div, AppContext, Context, Div, Entity, InteractiveElement, ParentElement, SharedString, Styled,
    Subscription, Window,
};
use prowave_document::smart_layout::{self, Mapping, KNOBS, MAX_MAPS};
use prowave_studio::smart_targets::{self as targets, Scope};
use prowave_studio::{smart_controls, smart_mapping};
use prowave_ui_kit::{
    dp, Anchoring, Button, ButtonLook, DragValue, Icon, MenuButton, MenuSpec, Target, TextField,
    TextFieldEvent,
};

use crate::shell::choices::{say, studio_menu};
use crate::shell::controls::Param;
use crate::shell::{Look, Shell};
use prowave_studio::native_popup::Item;

/// The most characters of a knob's name.
const MAX_NAME: usize = 40;

/// The field of the chosen knob's name, made again when another knob is chosen.
pub(in crate::shell) struct MappingName {
    at: (Scope, usize),
    pub field: Entity<TextField>,
    _events: Subscription,
}

impl Shell {
    /// Keeps the name field of the mapping view on the chosen knob.
    pub(in crate::shell) fn follow_mapping_name(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let smart = &self.session.ui.smart;
        let docked = prowave_studio::editor_pane::docked(
            &self.session.ui,
            prowave_studio::editor_pane::Pane::SmartControls,
        );
        if !docked || !smart.mapping {
            self.mapping_name = None;
            return;
        }
        let scope = smart_controls::scope(&self.session.project, &self.session.ui);
        let at = (scope, smart.knob.min(KNOBS - 1));
        let knob = smart_layout::layout(&self.session.project, scope).knobs[at.1].clone();
        if let Some(name) = self.mapping_name.as_ref().filter(|name| name.at == at) {
            let field = name.field.clone();
            if !field.read(cx).is_editing() && field.read(cx).text() != knob.name {
                field.update(cx, |field, cx| field.set_text(&knob.name, cx));
            }
            return;
        }
        let home = self.focus.clone();
        let hint = knob.maps.first().map_or_else(String::new, |m| {
            targets::label(&self.session.project, scope, m.target).1
        });
        let field = cx.new(|cx| {
            let mut field = TextField::new("knob-name", window, cx)
                .placeholder(hint)
                .limit(MAX_NAME)
                .home(home);
            field.set_text(&knob.name, cx);
            field
        });
        let events = cx.subscribe_in(&field, window, move |shell, _, event, window, cx| {
            let text = match event {
                TextFieldEvent::Changed(text) | TextFieldEvent::Commit { text, .. } => {
                    text.to_string()
                }
                TextFieldEvent::Cancel => return,
            };
            let p = &mut shell.session.project;
            smart_mapping::edit(p, at.0, at.1, |knob| knob.name = text);
            match event {
                TextFieldEvent::Commit { .. } => shell.acted(window, cx),
                // A burst of typing is one undo step.
                _ => shell.settle(window, cx),
            }
        });
        self.mapping_name = Some(MappingName {
            at,
            field,
            _events: events,
        });
    }

    /// Everything knob `i` moves goes back to its default.
    pub(in crate::shell) fn reset_smart_knob(
        &mut self,
        i: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (p, s) = (&mut self.session.project, &self.session.ui);
        let scope = smart_controls::scope(p, s);
        let knob = smart_controls::knobs(p, scope)[i].clone();
        smart_controls::reset(p, scope, &knob);
        self.acted(window, cx);
    }

    /// The controls knob `i` does not move yet, to add one.
    fn open_add_mapping(
        &mut self,
        scope: Scope,
        i: usize,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = &self.session.project;
        let layout = smart_layout::layout(p, scope);
        let items: Vec<Item<prowave_studio::smart_targets::Target>> = targets::available(p, scope)
            .into_iter()
            .filter(|&target| !layout.knobs[i].maps.iter().any(|m| m.target == target))
            .map(|target| {
                let (from, name) = targets::label(p, scope, target);
                Item::action(format!("{from} \u{b7} {name}"), target)
            })
            .collect();
        let menu = studio_menu(items);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Below(target));
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some(target) = menu.action(id) {
                    smart_mapping::add(&mut shell.session.project, scope, i, target);
                    shell.acted(window, cx);
                }
            },
            window,
            cx,
        );
    }
}

/// Changes the chosen knob's mapping, as one undo step.
fn change(
    look: &Look,
    scope: Scope,
    i: usize,
    with: impl Fn(&mut smart_layout::Knob) + 'static,
) -> impl Fn(&mut Window, &mut gpui::App) + 'static {
    look.act(move |s| smart_mapping::edit(&mut s.project, scope, i, &with))
}

fn percent(
    look: &Look,
    what: &str,
    i: usize,
    k: usize,
    value: f32,
    param: Param,
) -> impl gpui::IntoElement {
    let id = SharedString::from(format!("smart-{what}-{i}-{k}"));
    DragValue::new(id, (value * 100.0).round(), 0.0, 100.0, 1.0)
        .step(1.0)
        .width(48.0)
        .label(say(what))
        .format(|v| format!("{v:.0} %"))
        .on_edit(look.edit(param))
}

/// One thing the knob moves.
fn row(look: &Look, scope: Scope, i: usize, k: usize, m: Mapping) -> Div {
    let (from, name) = targets::label(look.project(), scope, m.target);
    let dim = |text| div().text_color(look.theme.text_dim).child(say(text));
    let invert = Button::new(SharedString::from(format!("smart-invert-{k}")))
        .look(ButtonLook::Field)
        .width(13.0)
        .height(13.0)
        .label(say("Invert"))
        .lit(look.theme.button_on);
    let invert = if m.invert {
        invert.icon(Icon::Check, 10.0)
    } else {
        invert
    };
    let invert = look.toggle(invert, m.invert, move |s, on| {
        smart_mapping::edit(&mut s.project, scope, i, |knob| {
            if let Some(m) = knob.maps.get_mut(k) {
                m.invert = on;
            }
        });
    });
    let remove = Button::new(SharedString::from(format!("smart-remove-{k}")))
        .look(ButtonLook::Plain)
        .icon(Icon::Close, 9.0)
        .label(say("Remove"))
        .tooltip(say("Remove"))
        .on_click(change(look, scope, i, move |knob| {
            if k < knob.maps.len() {
                knob.maps.remove(k);
            }
        }));
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .h(dp(22.0))
        .child(
            div()
                .w(dp(220.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(format!("{from} \u{b7} {name}")),
        )
        .child(dim("Min"))
        .child(percent(look, "Min", i, k, m.min, Param::SmartMin(i, k)))
        .child(dim("Max"))
        .child(percent(look, "Max", i, k, m.max, Param::SmartMax(i, k)))
        .child(invert)
        .child(say("Invert"))
        .child(remove)
}

pub(super) fn view(look: &Look, scope: Scope, name: Option<&MappingName>) -> Div {
    let p = look.project();
    let i = look.view().smart.knob.min(KNOBS - 1);
    let layout = smart_layout::layout(p, scope);
    let knob = &layout.knobs[i];
    let learning = look.view().smart.learn.is_some();
    let learn = Button::new("smart-learn")
        .look(ButtonLook::Plain)
        .text(say("Learn"))
        .tooltip(say(
            "Move a control of this strip or of one of its plug-ins to map it to the knob",
        ));
    let learn = look.toggle(learn, learning, move |s, on| {
        s.ui.smart.learn = on.then(|| smart_mapping::begin(&s.project, scope, i));
    });
    let shell = look.shell.clone();
    let add = MenuButton::pull_down("smart-add", say("Add Mapping"))
        .disabled(knob.maps.len() >= MAX_MAPS)
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_add_mapping(scope, i, target, window, cx);
            });
        });
    let clear = Button::new("smart-clear")
        .text(say("Clear"))
        .width(52.0)
        .on_click(change(look, scope, i, |knob| knob.maps.clear()));
    let automatic = Button::new("smart-automatic")
        .text(say("Automatic Mapping"))
        .width(130.0)
        .tooltip(say("Forget your mapping of all eight knobs"))
        .disabled(smart_layout::custom(p, scope).is_none())
        .on_click(look.act(move |s| smart_layout::set_custom(&mut s.project, scope, None)));
    let top = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .h(dp(28.0))
        .child(
            div()
                .font_weight(gpui::FontWeight::BOLD)
                .child(prowave_document::i18n::trf("Knob {}", &[&(i + 1)])),
        )
        .children(name.map(|name| {
            div()
                .debug_selector(|| "knob-name-box".to_string())
                .w(dp(140.0))
                .child(name.field.clone())
        }))
        .child(learn)
        .child(add)
        .child(clear)
        .child(automatic);
    let rows = knob
        .maps
        .iter()
        .enumerate()
        .map(|(k, &m)| row(look, scope, i, k, m));
    div()
        .flex()
        .flex_col()
        .px(dp(10.0))
        .pb(dp(6.0))
        .child(top)
        .children(rows)
        .children(knob.maps.is_empty().then(|| {
            div()
                .text_color(look.theme.text_dim)
                .child(say("This knob moves nothing."))
        }))
}
