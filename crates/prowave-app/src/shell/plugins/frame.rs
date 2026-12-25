//! A plug-in window as Logic frames it: two header rows (power, settings and their arrows,
//! Compare, Copy, Paste, Undo, Redo; the side chain, the View pop-up and the Link button), the
//! face or the Controls, and the plug-in's name along the foot. The strip's name is the title
//! of the window.

use gpui::{
    div, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled,
};
use prowave_document::hosted_plugins;
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_studio::fxp_common::{side_chain_param, Values};
use prowave_studio::plugin_history::{factory_presets, preset_of};
use prowave_studio::plugin_windows::{LinkMode, PluginWindow};
use prowave_ui_kit::{dp, Button, DpStyled, Icon, MenuButton};

use super::face::{self, Face};
use super::{controls, view_of, Act, View};
use crate::shell::{Look, ShellPanel};

/// The narrowest window the header fits in, in points.
pub(super) const MIN_WIDTH: f32 = 600.0;

/// What a header draws from.
struct Head<'a, 'b> {
    look: &'a Look<'b>,
    key: u32,
    shown: PluginWindow,
    insert: Insert,
}

impl Head<'_, '_> {
    fn id(&self, what: &str) -> SharedString {
        format!("fx{}-{what}", self.key).into()
    }

    /// A button of the header that does `act`.
    fn button(&self, what: &str, act: Act) -> Button {
        let (shell, key) = (self.look.shell.clone(), self.key);
        Button::new(self.id(what)).on_click(move |window, cx| {
            let act = act.clone();
            shell.update(cx, |shell, cx| shell.plugin_act(key, act, window, cx));
        })
    }

    /// A pop-up of the header that opens with `open`.
    fn pop_up(
        &self,
        what: &str,
        text: impl Into<SharedString>,
        open: fn(
            &mut crate::shell::Shell,
            u32,
            prowave_ui_kit::Target,
            &mut gpui::Window,
            &mut Context<crate::shell::Shell>,
        ),
    ) -> MenuButton {
        let (shell, key) = (self.look.shell.clone(), self.key);
        MenuButton::pop_up(self.id(what), text).on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| open(shell, key, target, window, cx));
        })
    }

    fn row(&self) -> gpui::Div {
        let m = self.look.m;
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(dp(m.plugin_row_h))
            .px(dp(10.0))
            .gap(dp(m.plugin_gap))
            .bg(self.look.theme.plugin_header)
    }

    /// What the settings pop-up says.
    fn setting_name(&self) -> String {
        let insert = &self.insert;
        if insert.hosted != 0 {
            let rows = &self.look.view().mixer.plugin_settings;
            let current = rows.get(&insert.hosted).and_then(|r| r.current.clone());
            return current.unwrap_or_else(|| tr("Settings").to_string());
        }
        if let Some(i) = preset_of(insert) {
            if let Some(name) = factory_presets(insert.kind).get(i) {
                return name.to_string();
            }
        }
        if insert.params == insert.kind.defaults() && insert.bank.is_none() {
            tr("Factory Default").to_string()
        } else {
            tr("Settings").to_string()
        }
    }

    /// Power, settings and arrows, then what Logic puts beside them.
    fn first_row(&self) -> gpui::Div {
        let theme = self.look.theme;
        let h = self.look.m.plugin_button_h;
        let insert = &self.insert;
        let power = self
            .button("power", Act::Bypass)
            .icon(Icon::Power, 14.0)
            .width(30.0)
            .height(h)
            .on(!insert.bypass)
            .label(tr("Bypass"))
            .tooltip(tr("Bypass"));
        let setting = self
            .pop_up(
                "setting",
                self.setting_name(),
                |shell, key, under, w, cx| {
                    shell.open_plugin_settings(key, under, w, cx);
                },
            )
            .width(184.0)
            .label(tr("Settings"));
        let hosted = insert.hosted != 0;
        let rows = &self.look.view().mixer.plugin_settings;
        let row = rows.get(&insert.hosted);
        let steps = if hosted {
            // The listing is read when the pop-up opens or an arrow is pressed.
            true
        } else {
            !factory_presets(insert.kind).is_empty()
        };
        let step = |what: &str, icon, way: i8| {
            let act = if hosted {
                Act::Step(way)
            } else {
                let count = factory_presets(insert.kind).len().max(1);
                let now = preset_of(insert);
                let next = match (now, way) {
                    (None, 1) => 0,
                    (None, _) => count - 1,
                    (Some(i), 1) => (i + 1) % count,
                    (Some(i), _) => (i + count - 1) % count,
                };
                Act::Preset(next)
            };
            let tip = if way < 0 {
                tr("Previous Setting")
            } else {
                tr("Next Setting")
            };
            self.button(what, act)
                .icon(icon, 12.0)
                .width(24.0)
                .height(h)
                .disabled(!steps)
                .label(tip)
                .tooltip(tip)
        };
        let mut bar = self.row().child(power).child(setting).child(
            div()
                .flex()
                .gap(dp(2.0))
                .child(step("previous", Icon::ChevronLeft, -1))
                .child(step("next", Icon::ChevronRight, 1)),
        );
        let text_button = |what: &str, text: &str, act: Act| {
            self.button(what, act)
                .text(SharedString::from(text.to_string()))
                .height(h)
        };
        if hosted {
            let saved = row.and_then(|r| r.current.as_ref()).is_some();
            bar = bar
                .child(text_button("save-as", tr("Save As…"), Act::SaveAs).width(72.0))
                .child(
                    text_button("delete", tr("Delete"), Act::Delete)
                        .width(56.0)
                        .disabled(!saved),
                );
        } else {
            let history = &self.shown.history;
            let clip = self.look.view().mixer.plugin_clipboard;
            let paste = clip.is_some_and(|(kind, _)| kind == insert.kind);
            bar = bar
                .child(
                    text_button("compare", tr("Compare"), Act::Compare)
                        .width(68.0)
                        .on(history.comparing())
                        .lit(theme.button_on),
                )
                .child(text_button("copy", tr("Copy"), Act::Copy).width(44.0))
                .child(
                    text_button("paste", tr("Paste"), Act::Paste)
                        .width(44.0)
                        .disabled(!paste),
                )
                .child(
                    text_button("undo", tr("Undo"), Act::Undo)
                        .width(44.0)
                        .disabled(!history.can_undo()),
                )
                .child(
                    text_button("redo", tr("Redo"), Act::Redo)
                        .width(44.0)
                        .disabled(!history.can_redo()),
                );
        }
        bar
    }

    /// The side chain, the View pop-up and the Link button.
    fn second_row(&self, view: View) -> gpui::Div {
        let (theme, m) = (self.look.theme, self.look.m);
        let insert = &self.insert;
        let takes_side = if insert.hosted != 0 {
            hosted_plugins::instance(insert.hosted).is_some_and(|i| i.has_side_chain())
        } else {
            side_chain_param(insert.kind).is_some()
        };
        let side = takes_side.then(|| {
            let bus = match side_chain_param(insert.kind) {
                _ if insert.hosted != 0 => insert.side,
                Some(param) => insert.params[param].round().max(0.0) as u16,
                None => 0,
            };
            let name = match bus {
                0 => tr("Off").to_string(),
                n => prowave_document::i18n::trf("Bus {}", &[&n]),
            };
            div()
                .flex()
                .items_center()
                .gap(dp(6.0))
                .child(div().text_color(theme.text_dim).child(tr("Side Chain")))
                .child(
                    self.pop_up("side", name, |shell, key, under, window, cx| {
                        shell.open_plugin_side(key, under, window, cx);
                    })
                    .width(92.0)
                    .label(tr("Side Chain")),
                )
        });
        let shown = if view == View::Controls {
            tr("Controls")
        } else {
            tr("Editor")
        };
        let link = self.look.view().mixer.plugin_windows.link;
        let lit = match link {
            LinkMode::Off => theme.plugin_button_dim,
            LinkMode::Single => theme.link_single,
            LinkMode::Multi => theme.link_multi,
        };
        let (menu_shell, key) = (self.look.shell.clone(), self.key);
        self.row()
            .border_b_dp(1.0)
            .border_color(theme.split)
            .children(side)
            .child(div().flex_1())
            .child(div().text_color(theme.text_dim).child(tr("View:")))
            .child(
                self.pop_up("view", shown, |shell, key, under, window, cx| {
                    shell.open_plugin_view(key, under, window, cx);
                })
                .width(m.plugin_view_w),
            )
            .child(
                div()
                    .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                        cx.stop_propagation();
                        let at = event.position;
                        menu_shell.update(cx, |shell, cx| {
                            shell.open_plugin_link(key, at, window, cx);
                        });
                    })
                    .child(
                        self.button("link", Act::ToggleLink)
                            .icon(Icon::Link, 14.0)
                            .width(m.plugin_link_w)
                            .height(m.plugin_button_h)
                            .on(link != LinkMode::Off)
                            .lit(lit)
                            .label(tr("Link"))
                            .tooltip(tr("Link")),
                    ),
            )
    }

    /// The name field of Save As, and what went wrong with the settings.
    fn naming_row(&self, panel: &ShellPanel) -> Option<gpui::Div> {
        let rows = &self.look.view().mixer.plugin_settings;
        let row = rows.get(&self.insert.hosted)?;
        let naming = row.naming.as_ref()?;
        let field = panel.fields.get(1)?.0.clone();
        let valid = prowave_document::hosted_plugins::settings::file_name(naming).is_some();
        let save = self
            .button("save", Act::Save(naming.clone()))
            .text(tr("Save"))
            .width(56.0)
            .disabled(!valid);
        let error = row.error.clone();
        Some(
            self.row()
                .child(
                    div()
                        .id(self.id("name"))
                        .debug_selector({
                            let name = self.id("name");
                            move || name.to_string()
                        })
                        .w(dp(230.0))
                        .child(field),
                )
                .child(save)
                .children(error.map(|e| div().text_color(self.look.theme.status).child(e))),
        )
    }

    fn foot(&self) -> gpui::Stateful<gpui::Div> {
        let insert = &self.insert;
        let about = hosted_plugins::info(insert.hosted)
            .map(|i| format!("{} · {}", i.vendor, i.format.name()));
        let dim = self.look.theme.text_dim;
        let error = self
            .look
            .view()
            .mixer
            .plugin_settings
            .get(&insert.hosted)
            .filter(|r| r.naming.is_none())
            .and_then(|r| r.error.clone());
        let name = self.id("foot");
        div()
            .id(name.clone())
            .debug_selector(move || name.to_string())
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap(dp(8.0))
            .h(dp(self.look.m.plugin_foot_h))
            .bg(self.look.theme.plugin_header)
            .child(insert.label())
            .children(about.map(|a| div().text_size(dp(10.0)).text_color(dim).child(a)))
            .children(error.map(|e| div().text_color(self.look.theme.status).child(e)))
    }
}

/// The content of the panel of the window `key`, `size` points large.
pub(super) fn window(
    look: &Look,
    key: u32,
    panel: &ShellPanel,
    (width, height): (f32, f32),
) -> gpui::Div {
    let windows = &look.view().mixer.plugin_windows;
    let Some(shown) = windows.get(key).cloned() else {
        return div();
    };
    let Some(insert) = super::insert_of(look.project(), shown.strip, shown.slot) else {
        return div();
    };
    let preferred = look.view().mixer.preferred_plugin_ui;
    let view = view_of(&insert, &shown, preferred);
    let head = Head {
        look,
        key,
        shown,
        insert,
    };
    let naming = head.naming_row(panel);
    let m = look.m;
    let rows = if naming.is_some() { 3.0 } else { 2.0 };
    let body_h = (height - rows * m.plugin_row_h - 1.0 - m.plugin_foot_h).max(0.0);
    let body = match face::face_of(&head.insert).filter(|_| view == View::Face) {
        Some(def) => {
            let track = prowave_studio::fx_ui::stand_in_track();
            let strip = head.shown.strip;
            let (track, meters, input) = match look.project().tracks.get(strip) {
                Some(t) if strip != prowave_studio::mixer::MASTER_STRIP => {
                    (t, look.meters.reduction(strip), look.meters.input(strip))
                }
                _ => (
                    &track,
                    look.meters.master_reduction(),
                    look.meters.master_input(),
                ),
            };
            let analyzers = &look.view().mixer.eq_analyzers;
            let analyzer = analyzers.get(&(strip, head.shown.slot)).copied();
            let face = Face {
                shell: look.shell.clone(),
                theme: look.theme,
                key,
                strip: super::strip_name(look.project(), strip),
                values: Values {
                    insert: head.insert,
                    track,
                    slot: head.shown.slot,
                    beat: look.project().position_beats,
                },
                accent: face::accent(head.insert.kind, &look.theme),
                reduction: meters,
                tap: &look.view().fx_tap,
                analyzer: analyzer.unwrap_or_default(),
                input,
                memory: look.plugins.memories.of(head.insert.id),
                field: panel.fields.get(2).map(|(field, _)| field.clone()),
            };
            (def.draw)(&face)
        }
        None => controls::view(look, key, panel, (width, body_h)).into_any_element(),
    };
    let pressed = look.shell.clone();
    div()
        .flex()
        .flex_col()
        .size_full()
        .bg(look.theme.plugin_body)
        .capture_any_mouse_down(move |_, _, cx| {
            pressed.update(cx, |shell, _| shell.focus_plugin(key));
        })
        .child(head.first_row())
        .children(naming)
        .child(head.second_row(view))
        .child(
            div()
                .id(("plugin-body", key as usize))
                .debug_selector(move || format!("fx{key}-body"))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body),
        )
        .child(head.foot())
}
