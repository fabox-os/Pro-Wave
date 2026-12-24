//! The editor's tabs and its bar: menus, tools, Snap and the two zoom sliders.

use gpui::{div, Div, InteractiveElement, ParentElement, Styled};
use prowave_document::i18n::{tr, trf};
use prowave_studio::piano_roll::content::{self, TABS};
use prowave_studio::piano_roll::{Tool, TOOL_NAMES};
use prowave_ui_kit::{dp, Button, ButtonLook, DpStyled, Icon, Slider, Taper};

use super::super::choices::{say, Choice};
use super::super::controls::Param;
use super::super::parts::{caption, spacer, tool, toolbar};
use super::super::Look;
use super::{view_of, PianoMenu, Surface};

/// The message of an editor that is not ported.
pub(super) fn not_available(name: &str) -> String {
    trf("{} is not available in this version yet", &[&tr(name)])
}

/// The row of editors. The Score's tab switches to it for an ordinary region; the others say
/// they are not here.
pub(super) fn tabs(look: &Look) -> Div {
    let t = look.theme;
    let shown = content::shown(look.project(), look.view());
    let (active, ordinary) = (shown.tab(), shown.ordinary());
    let ids = [
        "piano-roll-tab",
        "score-tab",
        "steps-tab",
        "drummer-tab",
        "smart-tempo-tab",
    ];
    let buttons = TABS.iter().zip(ids).enumerate().map(|(i, (name, id))| {
        let button = Button::new(id)
            .look(ButtonLook::Plain)
            .text(say(name))
            .on(i == active)
            .height(22.0);
        let button = if i != active && (i >= 2 || !ordinary) {
            button.ink(t.text_dim)
        } else {
            button
        };
        // The Score is the one editor the region can be switched to, as in the egui app.
        let button = if i < 2 {
            button.on_click(look.on_shell(move |shell, window, cx| {
                if ordinary {
                    shell.session.ui.score_tab = i == 1;
                    shell.acted(window, cx);
                }
            }))
        } else {
            let name: &'static str = name;
            button.on_click(look.on_shell(move |shell, window, cx| {
                shell.unavailable(name, window, cx);
            }))
        };
        div().child(button)
    });
    div()
        .debug_selector(|| "editor-tabs".to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap(dp(2.0))
        .h(dp(look.m.piano_tab_h))
        .bg(t.toolbar)
        .border_b_dp(1.0)
        .border_color(t.split)
        .children(buttons)
}

/// The bar of the Piano Roll of `surface`.
pub(super) fn bar(look: &Look, surface: Surface) -> Div {
    let v = view_of(look.view(), surface);
    let menu = |id: &'static str, title: &str, which: PianoMenu| {
        let shell = look.shell.clone();
        prowave_ui_kit::MenuButton::pull_down(id, say(title)).on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_piano_menu(surface, which, target, window, cx);
            });
        })
    };
    let current = v.tool;
    let icons = [Icon::Pointer, Icon::Pencil, Icon::Brush, Icon::Velocity];
    let ids = [
        "piano-pointer",
        "piano-pencil",
        "piano-brush",
        "piano-velocity",
    ];
    let tools =
        div()
            .flex()
            .flex_shrink_0()
            .gap(dp(2.0))
            .children(Tool::ALL.into_iter().enumerate().map(|(i, t)| {
                let name = TOOL_NAMES[i];
                tool(ids[i], icons[i], name)
                    .on(current == t)
                    .tooltip(say(name))
                    .on_click(look.on_shell(move |shell, window, cx| {
                        super::on_surface(&mut shell.session.ui, surface, |s| s.piano.tool = t);
                        shell.acted(window, cx);
                    }))
            }));
    let zoom = |id: &'static str, label: &'static str, vertical: bool, at: f32| {
        Slider::new(id, at, Taper::linear(0.0, 1.0))
            .width(if vertical { 54.0 } else { 64.0 })
            .label(label)
            .format(super::super::texts::percent)
            .on_edit(look.edit(Param::PianoZoom(surface, vertical)))
    };
    let sliders = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .child(zoom(
            "editor-zoom-v",
            "Vertical Zoom",
            true,
            v.vertical_zoom().clamp(0.0, 1.0),
        ))
        .child(zoom(
            "editor-zoom",
            "Horizontal Zoom",
            false,
            v.horizontal_zoom(),
        ));
    toolbar(look)
        .child(tool("editor-up", Icon::BackUp, "Back").disabled(true))
        .child(menu("editor-edit", "Edit", PianoMenu::Edit))
        .child(menu("editor-functions", "Functions", PianoMenu::Functions))
        .child(menu("editor-view", "View", PianoMenu::View))
        .child(div().w(dp(6.0)))
        .child(tools)
        .child(spacer())
        .child(caption(look, "Snap:"))
        .child(
            look.pop_up("editor-snap", Choice::EditorSnap)
                .width(110.0)
                .label("Snap"),
        )
        .child(sliders)
}
