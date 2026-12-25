//! Menus open: the shell with one of its menus down, and a page of every kind of entry and
//! menu button.

use gpui::{
    div, point, px, AnyView, App, AppContext, Context, Entity, IntoElement, ParentElement, Render,
    Styled, Window,
};
use prowave_ui_kit::{
    dp, Anchoring, MenuBar, MenuButton, MenuEntry, MenuSpec, Metrics, PopupMenu, Preview,
    SlotEvent, Theme, FONT_FAMILY,
};

use crate::shell::{Choice, Layout, Shell, SlotKind, StripKey};

use super::session;

/// The strip the slot menus open on.
const AUDIO: StripKey = StripKey::Track(0);

/// The shell, with `open` run on it before the first picture.
fn shell(
    window: &mut Window,
    cx: &mut App,
    open: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>),
) -> AnyView {
    let shell = cx.new(|cx| Shell::new(session(), cx));
    shell.update(cx, |shell, cx| open(shell, window, cx));
    shell.into()
}

/// The menu bar's menu `index` open, at the entries `path`.
fn bar(window: &mut Window, cx: &mut App, index: usize, path: &[&str]) -> AnyView {
    let shell = cx.new(|cx| Shell::new(session(), cx));
    // Outside an update of the shell: the menu reads it.
    if let Some(bar) = shell.read(cx).menu_bar().cloned() {
        bar.update(cx, |bar, cx| {
            bar.open(index, window, cx);
            if let Some(menu) = bar.menu() {
                menu.update(cx, |menu, cx| menu.expand(path, cx));
            }
        });
    }
    shell.into()
}

pub(super) fn file(window: &mut Window, cx: &mut App) -> AnyView {
    bar(window, cx, 0, &["Import", "MIDI File…"])
}

pub(super) fn view(window: &mut Window, cx: &mut App) -> AnyView {
    bar(window, cx, 6, &["Show Mixer"])
}

/// Where the Audio FX slot of the first mixer strip starts, at its lower left.
fn first_slot(window: &Window, cx: &App) -> gpui::Point<gpui::Pixels> {
    let m = *cx.global::<Metrics>();
    let scale = f32::from(window.rem_size()) / 16.0;
    let size = window.viewport_size();
    let (w, h) = (
        f32::from(size.width) / scale,
        f32::from(size.height) / scale,
    );
    let pane = Layout::new(w, h - m.menu_bar_h, &m).pane_h;
    // The inspector, the row labels and the slot's margin; the toolbar, the input row, a slot.
    let x = m.inspector_w + m.mixer_label_w + 4.0;
    let y = h - pane + m.toolbar_h + 18.0 + m.slot_h;
    point(px(x * scale), px(y * scale))
}

/// The open menu of the shell, at the entries `path`.
fn expand(shell: &Shell, path: &[&str], cx: &mut Context<Shell>) {
    if let Some(menu) = shell.menu_host().read(cx).menu().cloned() {
        menu.update(cx, |menu, cx| menu.expand(path, cx));
    }
}

fn slot(
    window: &mut Window,
    cx: &mut App,
    kind: SlotKind,
    event: fn(gpui::Point<gpui::Pixels>) -> SlotEvent,
    path: &[&str],
) -> AnyView {
    let at = first_slot(window, cx);
    shell(window, cx, |shell, window, cx| {
        shell.slot_event(AUDIO, kind, event(at), window, cx);
        expand(shell, path, cx);
    })
}

pub(super) fn plugins(window: &mut Window, cx: &mut App) -> AnyView {
    let kind = SlotKind::Effect(0);
    let path = ["EQ", "Channel EQ", "Stereo"];
    slot(window, cx, kind, SlotEvent::Menu, &path)
}

pub(super) fn effect_slot(window: &mut Window, cx: &mut App) -> AnyView {
    let at = first_slot(window, cx);
    shell(window, cx, |shell, window, cx| {
        shell.change(
            |s| {
                let eq = prowave_document::model::Insert::new(prowave_engine::FxKind::ChannelEq);
                s.project.tracks[0].inserts.push(eq);
            },
            window,
            cx,
        );
        shell.slot_event(
            AUDIO,
            SlotKind::Effect(0),
            SlotEvent::ContextMenu(at),
            window,
            cx,
        );
        expand(shell, &["Bypass"], cx);
    })
}

pub(super) fn send(window: &mut Window, cx: &mut App) -> AnyView {
    slot(
        window,
        cx,
        SlotKind::Send(0),
        SlotEvent::Menu,
        &["Bus", "Bus 3"],
    )
}

pub(super) fn snap(window: &mut Window, cx: &mut App) -> AnyView {
    shell(window, cx, |shell, window, cx| {
        let target = shell.choice_target(Choice::Snap);
        shell.open_choice(Choice::Snap, target, window, cx);
        expand(shell, &["Division", "1/16"], cx);
    })
}

/// Every kind of entry, a submenu, a list with a choice, the buttons in each state and a menu
/// bar.
pub(super) struct Menus {
    bar: Entity<MenuBar>,
    menus: [Entity<PopupMenu>; 2],
}

fn every_kind() -> Vec<MenuEntry> {
    vec![
        MenuEntry::label("Recent"),
        MenuEntry::item("save", "Save").shortcut("Ctrl+S"),
        MenuEntry::item("as", "Save As…").shortcut("Ctrl+Shift+S"),
        MenuEntry::item("revert", "Revert to Saved").enabled(false),
        MenuEntry::separator(),
        MenuEntry::item("grid", "Show Grid").checked(true),
        MenuEntry::item("ruler", "Show Ruler").checked(false),
        MenuEntry::submenu("Nothing Here", Vec::new()),
        MenuEntry::submenu(
            "Zoom",
            vec![
                MenuEntry::item("in", "Zoom In").shortcut("Ctrl+→"),
                MenuEntry::item("out", "Zoom Out").shortcut("Ctrl+←"),
                MenuEntry::item("fit", "Zoom to Fit").shortcut("Z"),
            ],
        ),
    ]
}

impl Menus {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bar = cx.new(|_| {
            let titles = ["File", "Edit", "Track", "Help"].map(Into::into).to_vec();
            MenuBar::new("Pro Wave", titles, |_, _| Vec::new())
        });
        bar.update(cx, |bar, cx| {
            bar.set_status(Some("Chose: Show Mixer".into()), cx);
        });
        let at = |x: f32, y: f32| Anchoring::At(point(px(x), px(y)));
        let kinds = MenuSpec::new(every_kind(), at(20.0, 60.0));
        let first = cx.new(|cx| PopupMenu::open(kinds, window, cx));
        first.update(cx, |menu, cx| menu.expand(&["Zoom", "Zoom Out"], cx));
        let list = ["Smart", "Bar", "Beat", "Division", "Ticks"]
            .map(|s| MenuEntry::item(s, s).checked(s == "Bar"))
            .to_vec();
        let list = MenuSpec::new(list, at(520.0, 60.0));
        let second = cx.new(|cx| PopupMenu::open(list, window, cx));
        second.update(cx, |menu, cx| menu.expand(&["Beat"], cx));
        Self {
            bar,
            menus: [first, second],
        }
    }
}

impl Render for Menus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        let states = [
            Preview::Live,
            Preview::Hover,
            Preview::Pressed,
            Preview::Focused,
        ];
        let row = |id: &'static str, make: fn((&'static str, usize)) -> MenuButton| {
            let buttons = states
                .iter()
                .enumerate()
                .map(|(i, &state)| make((id, i)).preview(state))
                .chain([make((id, states.len())).disabled(true)]);
            div().flex().gap(dp(16.0)).children(buttons)
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.mixer_bg)
            .font_family(FONT_FAMILY)
            .text_size(dp(11.5))
            .text_color(t.text)
            .child(self.bar.clone())
            .child(
                div()
                    .absolute()
                    .left(dp(20.0))
                    .top(dp(360.0))
                    .flex()
                    .flex_col()
                    .gap(dp(14.0))
                    .child(row("pop-up", |id| {
                        MenuButton::pop_up(id, "No Overlap").width(110.0)
                    }))
                    .child(row("pull-down", |id| {
                        MenuButton::pull_down(id, "Functions")
                    }))
                    .child(row("tool", |id| {
                        MenuButton::pop_up(id, "Pointer")
                            .icon(prowave_ui_kit::Icon::Pointer)
                            .width(34.0)
                    })),
            )
            .children(self.menus.clone())
    }
}
