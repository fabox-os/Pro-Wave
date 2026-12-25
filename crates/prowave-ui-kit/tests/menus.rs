//! Menus through GPUI's test context: the keys, the pointer, submenus, the window's edges,
//! closing, and where the keyboard focus goes afterwards.

mod menu_support;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{size, Modifiers, MouseButton, OwnedMenuItem, TestAppContext, VisualTestContext};
use menu_support::*;
use prowave_ui_kit::{bind_menu_keys, system_menus, MenuCommand, MenuEntry, MenuUnavailable};

#[gpui::test]
fn the_keys_walk_a_menu_skipping_what_cannot_be_chosen(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    context_menu(&owner, cx, 100.0, 100.0);
    assert_eq!(highlighted(&owner, cx), [""; 0]);
    key(cx, "down");
    assert_eq!(highlighted(&owner, cx), ["Cut"]);
    // Over the greyed Paste and the separator.
    key(cx, "down");
    key(cx, "down");
    assert_eq!(highlighted(&owner, cx), ["Show Grid"]);
    key(cx, "up");
    assert_eq!(highlighted(&owner, cx), ["Copy"]);
    key(cx, "end");
    assert_eq!(highlighted(&owner, cx), ["Zoom"]);
    key(cx, "down");
    assert_eq!(highlighted(&owner, cx), ["Zoom"], "no way round");
    key(cx, "home");
    assert_eq!(highlighted(&owner, cx), ["Cut"]);
    key(cx, "enter");
    assert_eq!(picks(&owner, cx), ["cut"]);
    assert!(!is_open(&owner, cx));
    assert_focus_back(&owner, cx);
}

#[gpui::test]
fn right_opens_a_submenu_left_and_escape_close_one_level(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    context_menu(&owner, cx, 100.0, 100.0);
    key(cx, "end");
    key(cx, "right");
    assert_eq!(highlighted(&owner, cx), ["Zoom", "Zoom In"]);
    key(cx, "left");
    assert_eq!(highlighted(&owner, cx), ["Zoom"]);
    key(cx, "enter");
    assert_eq!(highlighted(&owner, cx), ["Zoom", "Zoom In"]);
    key(cx, "escape");
    assert_eq!(highlighted(&owner, cx), ["Zoom"]);
    assert!(is_open(&owner, cx));
    key(cx, "escape");
    assert!(!is_open(&owner, cx));
    assert_eq!(picks(&owner, cx), [""; 0]);
    assert_focus_back(&owner, cx);
}

#[gpui::test]
fn typing_jumps_and_no_key_reaches_the_program_under_the_menu(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    context_menu(&owner, cx, 100.0, 100.0);
    key(cx, "z");
    assert_eq!(highlighted(&owner, cx), ["Zoom"]);
    // The next letter adds to what was typed, until a second has passed.
    key(cx, "c");
    assert_eq!(highlighted(&owner, cx), ["Zoom"]);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    key(cx, "c");
    assert_eq!(highlighted(&owner, cx), ["Cut"]);
    key(cx, "o");
    assert_eq!(highlighted(&owner, cx), ["Copy"]);
    key(cx, "tab");
    // Within a second, Space is one more letter typed.
    key(cx, "space");
    assert!(is_open(&owner, cx));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    key(cx, "space");
    assert!(!is_open(&owner, cx));
    assert_eq!(picks(&owner, cx), ["copy"]);
    assert_eq!(keys_seen(&owner, cx), [""; 0]);
    key(cx, "space");
    assert_eq!(keys_seen(&owner, cx), ["space"]);
}

#[gpui::test]
fn the_pointer_picks_and_opens_submenus_after_a_moment(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    context_menu(&owner, cx, 100.0, 100.0);
    hover(cx, "menu:0:Zoom");
    assert!(cx.debug_bounds("menu-panel:1").is_none(), "not at once");
    pass(cx, 200);
    let parent = bounds(cx, "menu-panel:0");
    let child = bounds(cx, "menu-panel:1");
    assert!(child.left() > parent.right() - gpui::px(5.0));
    let row = bounds(cx, "menu:0:Zoom");
    let first = bounds(cx, "menu:1:Zoom In");
    assert!((f32::from(first.top() - row.top())).abs() < 1.0, "lined up");

    // Into the submenu across another row, quicker than the delay: it stays.
    hover(cx, "menu:0:Show Grid");
    hover(cx, "menu:1:Zoom Out");
    pass(cx, 300);
    assert_eq!(highlighted(&owner, cx), ["Zoom", "Zoom Out"]);

    // Resting on another entry closes it.
    hover(cx, "menu:0:Show Grid");
    pass(cx, 200);
    assert!(cx.debug_bounds("menu-panel:1").is_none());
    assert_eq!(highlighted(&owner, cx), ["Show Grid"]);

    hover(cx, "menu:0:Zoom");
    pass(cx, 200);
    click(cx, "menu:1:Zoom In");
    assert_eq!(picks(&owner, cx), ["zoom-in"]);
    assert_focus_back(&owner, cx);
}

#[gpui::test]
fn a_greyed_entry_cannot_be_chosen_nor_a_greyed_submenu_opened(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    context_menu(&owner, cx, 100.0, 100.0);
    click(cx, "menu:0:Paste");
    assert!(is_open(&owner, cx));
    hover(cx, "menu:0:Nothing");
    pass(cx, 300);
    assert!(cx.debug_bounds("menu-panel:1").is_none());
    click(cx, "menu:0:Nothing");
    assert_eq!(highlighted(&owner, cx), [""; 0]);
    assert_eq!(picks(&owner, cx), [""; 0]);
}

#[gpui::test]
fn a_click_outside_closes_and_goes_no_further(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    context_menu(&owner, cx, 20.0, 100.0);
    click(cx, "under");
    assert!(!is_open(&owner, cx));
    assert_eq!(under_clicks(&owner, cx), 0);
    assert_focus_back(&owner, cx);
    click(cx, "under");
    assert_eq!(under_clicks(&owner, cx), 1);
}

#[gpui::test]
fn a_menu_near_the_corner_flips_to_stay_in_the_window(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    cx.simulate_resize(size(gpui::px(800.0), gpui::px(600.0)));
    context_menu(&owner, cx, 780.0, 560.0);
    let menu = bounds(cx, "menu-panel:0");
    assert_inside(menu, 800.0, 600.0);
    assert!(
        menu.right() <= gpui::px(781.0),
        "left of the pointer: {menu:?}"
    );
    assert!(
        menu.bottom() <= gpui::px(561.0),
        "above the pointer: {menu:?}"
    );

    key(cx, "end");
    key(cx, "right");
    let child = bounds(cx, "menu-panel:1");
    assert_inside(child, 800.0, 600.0);
    assert!(child.right() <= menu.left() + gpui::px(5.0), "{child:?}");
}

#[gpui::test]
fn a_menu_taller_than_the_window_scrolls_with_the_keys(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    cx.simulate_resize(size(gpui::px(800.0), gpui::px(400.0)));
    long_menu(&owner, cx, 100.0, 50.0);
    let panel = bounds(cx, "menu-panel:0");
    assert_inside(panel, 800.0, 400.0);
    assert!(f32::from(panel.size.height) > 380.0, "{panel:?}");
    assert!(cx.debug_bounds("menu-down:0").is_some());
    assert!(cx.debug_bounds("menu-up:0").is_none());

    key(cx, "end");
    let last = bounds(cx, "menu:0:Entry 39");
    assert!(last.bottom() <= panel.bottom(), "{last:?} in {panel:?}");
    assert!(cx.debug_bounds("menu-up:0").is_some());
    assert!(cx.debug_bounds("menu-down:0").is_none());

    key(cx, "home");
    assert_eq!(scrolled(&owner, cx), 0.0);
    // The pointer resting on the chevron scrolls.
    hover(cx, "menu-down:0");
    pass(cx, 45);
    pass(cx, 45);
    assert!(scrolled(&owner, cx) > 0.0);
    // And so does the wheel.
    let before = scrolled(&owner, cx);
    wheel(cx, "menu-panel:0", -60.0);
    assert!(scrolled(&owner, cx) > before);
}

#[gpui::test]
fn a_pop_up_opens_over_its_button_and_the_opening_click_picks_nothing(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let button = bounds(cx, "snap");
    click(cx, "snap");
    assert!(
        is_open(&owner, cx),
        "the release over the menu chose nothing"
    );
    let chosen = bounds(cx, "menu:0:Bar");
    assert!((f32::from(chosen.center().y - button.center().y)).abs() < 2.0);
    click(cx, "menu:0:Beat");
    assert_eq!(picks(&owner, cx), ["Beat"]);
    assert!(!is_open(&owner, cx));
    assert_focus_back(&owner, cx);
}

#[gpui::test]
fn press_drag_and_release_picks(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    let button = bounds(cx, "snap").center();
    cx.simulate_mouse_down(button, MouseButton::Left, Modifiers::none());
    let beat = bounds(cx, "menu:0:Beat").center();
    cx.simulate_mouse_move(beat, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(beat, MouseButton::Left, Modifiers::none());
    assert_eq!(picks(&owner, cx), ["Beat"]);
}

#[gpui::test]
fn a_pop_up_opens_with_the_keyboard_and_gives_its_button_the_focus_back(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    // Tab: the pop-up button is the first stop.
    key(cx, "tab");
    key(cx, "enter");
    assert!(is_open(&owner, cx));
    // The chosen "Bar" is lit, so one step down is "Beat".
    key(cx, "down");
    key(cx, "enter");
    assert_eq!(picks(&owner, cx), ["Beat"]);
    assert!(!is_open(&owner, cx));
    // The button has the focus again, so Down opens its menu once more.
    key(cx, "down");
    assert!(is_open(&owner, cx));
}

#[gpui::test]
fn the_menu_bar_opens_switches_under_the_pointer_and_closes(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    click(cx, "menubar:File");
    assert_eq!(bar_open(&owner, cx), Some(0));
    let title = bounds(cx, "menubar:File");
    let panel = bounds(cx, "menu-panel:0");
    assert!((f32::from(panel.top() - title.bottom())).abs() < 1.0);
    hover(cx, "menubar:Edit");
    assert_eq!(bar_open(&owner, cx), Some(1));
    assert!(cx.debug_bounds("menu:0:Undo").is_some());
    assert!(cx.debug_bounds("menu:0:Save").is_none());
    click(cx, "menubar:Edit");
    assert_eq!(bar_open(&owner, cx), None);
    assert_focus_back(&owner, cx);

    // Closed, the pointer alone opens nothing.
    hover(cx, "menubar:File");
    assert_eq!(bar_open(&owner, cx), None);

    click(cx, "menubar:File");
    click(cx, "under");
    assert_eq!(bar_open(&owner, cx), None);
    assert_eq!(under_clicks(&owner, cx), 0);
}

#[gpui::test]
fn left_and_right_go_round_the_menu_bar(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    click(cx, "menubar:File");
    key(cx, "right");
    assert_eq!(bar_open(&owner, cx), Some(1));
    assert_eq!(bar_highlighted(&owner, cx), ["Undo"]);
    key(cx, "right");
    assert_eq!(bar_open(&owner, cx), Some(2));
    key(cx, "right");
    assert_eq!(bar_open(&owner, cx), Some(0), "round to the first");
    key(cx, "left");
    assert_eq!(bar_open(&owner, cx), Some(2));
    key(cx, "left");
    key(cx, "left");
    assert_eq!(bar_open(&owner, cx), Some(0));
    // Into Recent and back: Left leaves the submenu before it leaves the menu.
    key(cx, "end");
    key(cx, "right");
    assert_eq!(bar_highlighted(&owner, cx), ["Recent", "Song"]);
    key(cx, "left");
    assert_eq!(bar_open(&owner, cx), Some(0));
    assert_eq!(bar_highlighted(&owner, cx), ["Recent"]);
    key(cx, "right");
    key(cx, "enter");
    assert_eq!(picks(&owner, cx), ["song"]);
    assert_eq!(bar_open(&owner, cx), None);
    assert_focus_back(&owner, cx);
}

#[gpui::test]
fn a_tooltip_shows_when_the_pointer_rests_and_not_over_an_open_menu(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx);
    hover(cx, "tip");
    assert!(cx.debug_bounds("tooltip").is_none());
    pass(cx, 600);
    assert!(cx.debug_bounds("tooltip").is_some());
    hover(cx, "under");
    assert!(cx.debug_bounds("tooltip").is_none());

    context_menu(&owner, cx, 500.0, 300.0);
    hover(cx, "tip");
    pass(cx, 600);
    assert!(cx.debug_bounds("tooltip").is_none());
}

#[gpui::test]
fn the_system_menu_bar_is_given_the_same_tree(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    let mut tree = entries();
    tree.push(MenuEntry::item("undo", "Undo").accelerator("ctrl-z"));
    tree.push(MenuEntry::item("odd", "Odd").accelerator("hyper-nothing-at-all"));
    let menus = vec![("Edit".into(), tree)];
    let run = Rc::new(Cell::new(0));
    let counted = run.clone();
    cx.update(|_, cx| {
        cx.on_action(move |_: &MenuCommand, _| counted.set(counted.get() + 1));
        bind_menu_keys(&menus, cx);
        cx.set_menus(system_menus(&menus));
    });
    let shown = cx
        .update(|_, cx| cx.get_menus())
        .expect("the test platform keeps them");
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].name.as_ref(), "Edit");
    let lines: Vec<String> = shown[0].items.iter().map(line).collect();
    assert_eq!(
        lines,
        [
            "Cut",
            "Copy",
            "Paste (greyed, unavailable)",
            "-",
            "Show Grid (checked)",
            "> Nothing (greyed)",
            "> Zoom",
            "Undo",
            "Odd",
        ]
    );

    // The accelerator is the menu's to show and run: the window never does.
    key(cx, "ctrl-z");
    assert_eq!(run.get(), 0);
    let bound = cx.update(|_, cx| {
        let keymap = cx.key_bindings();
        let action = MenuCommand { id: "undo".into() };
        let count = keymap.borrow().bindings_for_action(&action).count();
        count
    });
    assert_eq!(bound, 1);
}

fn line(item: &OwnedMenuItem) -> String {
    match item {
        OwnedMenuItem::Separator => "-".to_string(),
        OwnedMenuItem::Submenu(menu) if menu.disabled => format!("> {} (greyed)", menu.name),
        OwnedMenuItem::Submenu(menu) => format!("> {}", menu.name),
        OwnedMenuItem::Action {
            name,
            action,
            checked,
            disabled,
            ..
        } => {
            let unavailable = action.as_any().is::<MenuUnavailable>();
            match (disabled, checked) {
                (true, _) if unavailable => format!("{name} (greyed, unavailable)"),
                (true, _) => format!("{name} (greyed)"),
                (false, true) => format!("{name} (checked)"),
                (false, false) => name.clone(),
            }
        }
        OwnedMenuItem::SystemMenu(menu) => format!("system {}", menu.name),
    }
}

fn assert_inside(bounds: gpui::Bounds<gpui::Pixels>, w: f32, h: f32) {
    assert!(f32::from(bounds.left()) >= 0.0, "{bounds:?}");
    assert!(f32::from(bounds.top()) >= 0.0, "{bounds:?}");
    assert!(f32::from(bounds.right()) <= w, "{bounds:?}");
    assert!(f32::from(bounds.bottom()) <= h, "{bounds:?}");
}

fn wheel(cx: &mut VisualTestContext, name: &'static str, by: f32) {
    let at = bounds(cx, name).center();
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(by))),
        ..Default::default()
    });
    cx.run_until_parked();
}
