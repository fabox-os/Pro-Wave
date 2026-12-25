//! A window with a menu bar, a pop-up button, a button with a tooltip and a plain thing to
//! click, and what the tests read from it.

use std::time::Duration;

use gpui::{
    div, point, px, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, KeyUpEvent, Keystroke, Modifiers, MouseButton, ParentElement, Pixels, Render,
    StatefulInteractiveElement, Styled, TestAppContext, VisualTestContext, Window,
};
use prowave_ui_kit::{
    Anchoring, Button, MenuBar, MenuBarEvent, MenuButton, MenuEntry, MenuHost, MenuSpec, Target,
};

pub struct Owner {
    pub host: Entity<MenuHost>,
    pub bar: Entity<MenuBar>,
    pub focus: FocusHandle,
    picks: Vec<String>,
    keys: Vec<String>,
    under: usize,
}

/// The entries of the context menu.
pub fn entries() -> Vec<MenuEntry> {
    vec![
        MenuEntry::item("cut", "Cut").shortcut("Ctrl+X"),
        MenuEntry::item("copy", "Copy").shortcut("Ctrl+C"),
        MenuEntry::item("paste", "Paste").enabled(false),
        MenuEntry::separator(),
        MenuEntry::item("grid", "Show Grid").checked(true),
        MenuEntry::submenu("Nothing", vec![MenuEntry::item("no", "No").enabled(false)]),
        MenuEntry::submenu(
            "Zoom",
            vec![
                MenuEntry::item("zoom-in", "Zoom In"),
                MenuEntry::item("zoom-out", "Zoom Out"),
            ],
        ),
    ]
}

fn bar_entries(index: usize, _: &gpui::App) -> Vec<MenuEntry> {
    match index {
        0 => vec![
            MenuEntry::item("save", "Save"),
            MenuEntry::submenu("Recent", vec![MenuEntry::item("song", "Song")]),
        ],
        1 => vec![MenuEntry::item("undo", "Undo")],
        _ => vec![MenuEntry::item("about", "About")],
    }
}

const SNAPS: [&str; 3] = ["Smart", "Bar", "Beat"];

impl Render for Owner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.entity();
        let snap = MenuButton::pop_up("snap", "Bar").width(90.0).on_open(
            move |target: Target, window, cx| {
                let entries = SNAPS
                    .iter()
                    .map(|&s| MenuEntry::item(s, s).checked(s == "Bar"))
                    .collect();
                let spec = MenuSpec::new(entries, Anchoring::Over(target, 1));
                show(&owner, spec, window, cx);
            },
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|owner, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "tab" {
                        window.focus_next(cx);
                    }
                    owner.keys.push(event.keystroke.key.clone());
                }),
            )
            .child(self.bar.clone())
            .child(
                div()
                    .pl(px(300.0))
                    .pt(px(100.0))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(40.0))
                    .child(snap)
                    .child(Button::new("tip").text("Tip").tooltip("What it does"))
                    .child(
                        div()
                            .id("under")
                            .debug_selector(|| "under".to_string())
                            .size(px(40.0))
                            .on_click(cx.listener(|owner, _, _, _| owner.under += 1)),
                    ),
            )
            .child(self.host.clone())
    }
}

fn show(owner: &Entity<Owner>, spec: MenuSpec, window: &mut Window, cx: &mut gpui::App) {
    let picked = owner.clone();
    let host = owner.read(cx).host.clone();
    host.update(cx, |host, cx| {
        host.show(
            spec,
            move |id, _, cx| picked.update(cx, |owner, _| owner.picks.push(id.to_string())),
            window,
            cx,
        );
    });
}

pub fn open(cx: &mut TestAppContext) -> (Entity<Owner>, &mut VisualTestContext) {
    cx.update(prowave_ui_kit::init);
    let (owner, cx) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let bar = cx.new(|_| {
            let titles = ["File", "Edit", "Help"].map(Into::into).to_vec();
            MenuBar::new("App", titles, bar_entries)
        });
        cx.subscribe(&bar, |owner: &mut Owner, _, event, _| {
            let MenuBarEvent::Picked(id) = event;
            owner.picks.push(id.to_string());
        })
        .detach();
        Owner {
            host: cx.new(|_| MenuHost::default()),
            bar,
            focus,
            picks: Vec::new(),
            keys: Vec::new(),
            under: 0,
        }
    });
    cx.run_until_parked();
    (owner, cx)
}

pub fn context_menu(owner: &Entity<Owner>, cx: &mut VisualTestContext, x: f32, y: f32) {
    let spec = MenuSpec::new(entries(), Anchoring::At(point(px(x), px(y))));
    cx.update(|window, cx| show(owner, spec, window, cx));
    cx.run_until_parked();
}

pub fn long_menu(owner: &Entity<Owner>, cx: &mut VisualTestContext, x: f32, y: f32) {
    let entries = (0..40)
        .map(|i| MenuEntry::item(format!("e{i}"), format!("Entry {i}")))
        .collect();
    let spec = MenuSpec::new(entries, Anchoring::At(point(px(x), px(y))));
    cx.update(|window, cx| show(owner, spec, window, cx));
    cx.run_until_parked();
}

pub fn is_open(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> bool {
    owner.read_with(cx, |owner, cx| owner.host.read(cx).menu().is_some())
}

pub fn bar_open(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Option<usize> {
    owner.read_with(cx, |owner, cx| owner.bar.read(cx).open_index())
}

pub fn highlighted(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<String> {
    owner.read_with(cx, |owner, cx| {
        let menu = owner.host.read(cx).menu();
        menu.map_or_else(Vec::new, |m| {
            m.read(cx)
                .highlighted()
                .iter()
                .map(ToString::to_string)
                .collect()
        })
    })
}

pub fn bar_highlighted(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<String> {
    owner.read_with(cx, |owner, cx| {
        let menu = owner.bar.read(cx).menu();
        menu.map_or_else(Vec::new, |m| {
            m.read(cx)
                .highlighted()
                .iter()
                .map(ToString::to_string)
                .collect()
        })
    })
}

pub fn scrolled(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> f32 {
    owner.read_with(cx, |owner, cx| {
        let menu = owner.host.read(cx).menu().expect("open");
        f32::from(menu.read(cx).scrolled_by(0))
    })
}

pub fn picks(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<String> {
    owner.update(cx, |owner, _| std::mem::take(&mut owner.picks))
}

pub fn keys_seen(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<String> {
    owner.update(cx, |owner, _| std::mem::take(&mut owner.keys))
}

pub fn under_clicks(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> usize {
    owner.read_with(cx, |owner, _| owner.under)
}

#[track_caller]
pub fn assert_focus_back(owner: &Entity<Owner>, cx: &mut VisualTestContext) {
    let focus = owner.read_with(cx, |owner, _| owner.focus.clone());
    assert!(
        cx.update(|window, _| focus.is_focused(window)),
        "focus lost"
    );
}

pub fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("nothing drawn called {name}"))
}

pub fn hover(cx: &mut VisualTestContext, name: &'static str) {
    let at = bounds(cx, name).center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
}

pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = bounds(cx, name).center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
}

/// Presses and releases a key; GPUI's own `simulate_keystrokes` never releases.
pub fn key(cx: &mut VisualTestContext, name: &'static str) {
    cx.simulate_keystrokes(name);
    let keystroke = Keystroke::parse(name).expect("a key name");
    cx.simulate_event(KeyUpEvent { keystroke });
}

pub fn pass(cx: &mut VisualTestContext, milliseconds: u64) {
    cx.executor()
        .advance_clock(Duration::from_millis(milliseconds));
    cx.run_until_parked();
}
