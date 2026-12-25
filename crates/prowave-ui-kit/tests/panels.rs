//! The panel host through GPUI's test context, both ways: boxes over the window, and native
//! windows as the test platform opens them.

use gpui::{
    div, px, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, Modifiers,
    MouseButton, ParentElement, Point, Render, Styled, TestAppContext, VisualTestContext, Window,
};
use prowave_ui_kit::{PanelEvent, PanelMode, PanelSpec, Panels, TextField};

/// What a panel shows: a field, and a mark at its far corner.
struct Content {
    field: Entity<TextField>,
}

impl Render for Content {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .items_end()
            .child(div().w(px(150.0)).child(self.field.clone()))
            .child(div().debug_selector(|| "corner".to_string()).size(px(4.0)))
    }
}

struct Owner {
    panels: Entity<Panels>,
    home: FocusHandle,
    events: Vec<PanelEvent>,
    /// The fields of the panels built, in order.
    fields: Vec<Entity<TextField>>,
}

impl Render for Owner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.home)
            .child(self.panels.clone())
    }
}

fn open(cx: &mut TestAppContext, mode: PanelMode) -> (Entity<Owner>, &mut VisualTestContext) {
    cx.update(prowave_ui_kit::init);
    let (owner, cx) = cx.add_window_view(|window, cx| {
        let home = cx.focus_handle();
        window.focus(&home, cx);
        let panels = cx.new(|cx| Panels::new(mode, cx));
        cx.subscribe(&panels, |owner: &mut Owner, _, event, _| {
            owner.events.push(event.clone());
        })
        .detach();
        Owner {
            panels,
            home,
            events: Vec::new(),
            fields: Vec::new(),
        }
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (owner, cx)
}

fn spec(id: &'static str) -> PanelSpec {
    PanelSpec::new(id, id, (300.0, 200.0)).min_size(220.0, 120.0)
}

/// Opens a panel from inside the owner's update, as a menu command does.
fn show(owner: &Entity<Owner>, spec: PanelSpec, cx: &mut VisualTestContext) {
    owner.update_in(cx, |owner, window, cx| {
        let shell = cx.entity();
        let panels = owner.panels.clone();
        panels.update(cx, |panels, cx| {
            panels.open(
                spec,
                move |window, cx| {
                    let field = cx.new(|cx| TextField::new("panel-field", window, cx));
                    // The owner is free to be read while its panel is built.
                    shell.update(cx, |owner, _| owner.fields.push(field.clone()));
                    cx.new(|_| Content { field }).into()
                },
                window,
                cx,
            );
        });
    });
    cx.run_until_parked();
}

fn ids(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<String> {
    owner.read_with(cx, |owner, cx| {
        owner
            .panels
            .read(cx)
            .ids()
            .iter()
            .map(ToString::to_string)
            .collect()
    })
}

fn events(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> Vec<PanelEvent> {
    owner.update(cx, |owner, _| std::mem::take(&mut owner.events))
}

fn at_home(owner: &Entity<Owner>, cx: &mut VisualTestContext) -> bool {
    owner.update_in(cx, |owner, window, _| owner.home.is_focused(window))
}

fn drag(cx: &mut VisualTestContext, from: &'static str, by: (f32, f32)) {
    let from = cx.debug_bounds(from).expect(from).center();
    let to = Point::new(from.x + px(by.0), from.y + px(by.1));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
}

#[gpui::test]
fn a_box_opens_takes_the_focus_and_gives_it_back_on_close(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, PanelMode::Overlay);
    show(&owner, spec("one"), cx);
    let frame = cx.debug_bounds("panel:one").expect("drawn");
    assert_eq!(frame.size, gpui::size(px(300.0), px(222.0)));
    let view = cx.update(|window, _| window.viewport_size());
    assert!((frame.center().x - view.width / 2.0).abs() <= px(1.0));
    assert!(!at_home(&owner, cx));
    // Keys reach what is in the panel.
    cx.simulate_keystrokes("tab");
    cx.simulate_input("abc");
    let field = owner.read_with(cx, |owner, _| owner.fields[0].clone());
    assert_eq!(field.read_with(cx, |f, _| f.text().to_string()), "abc");

    let close = cx.debug_bounds("panel:one:close").expect("close").center();
    cx.simulate_click(close, Modifiers::none());
    assert_eq!(ids(&owner, cx), Vec::<String>::new());
    assert!(cx.debug_bounds("panel:one").is_none());
    assert_eq!(events(&owner, cx), [PanelEvent::Closed("one".into())]);
    assert!(at_home(&owner, cx));
}

#[gpui::test]
fn boxes_stack_move_and_resize(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, PanelMode::Overlay);
    show(&owner, spec("one"), cx);
    show(&owner, spec("two"), cx);
    assert_eq!(ids(&owner, cx), ["one", "two"]);
    let one = cx.debug_bounds("panel:one").expect("one");
    let two = cx.debug_bounds("panel:two").expect("two");
    assert_eq!(two.origin.x - one.origin.x, px(24.0));
    // A press on the back one brings it forward; so does opening it again.
    cx.simulate_click(
        one.origin + gpui::point(px(5.0), px(100.0)),
        Modifiers::none(),
    );
    assert_eq!(ids(&owner, cx), ["two", "one"]);
    show(&owner, spec("two"), cx);
    assert_eq!(ids(&owner, cx), ["one", "two"]);
    assert_eq!(
        owner.read_with(cx, |o, _| o.fields.len()),
        2,
        "not built again"
    );

    drag(cx, "panel:two:title", (-50.0, 30.0));
    let moved = cx.debug_bounds("panel:two").expect("two");
    assert_eq!(moved.origin, two.origin + gpui::point(px(-50.0), px(30.0)));

    let corner = cx.debug_bounds("corner").expect("content");
    drag(cx, "panel:two:resize", (60.0, 40.0));
    let grown = cx.debug_bounds("panel:two").expect("two");
    assert_eq!(grown.size, gpui::size(px(360.0), px(262.0)));
    // The content follows the box.
    let followed = cx.debug_bounds("corner").expect("content");
    assert_eq!(
        followed.origin - corner.origin,
        gpui::point(px(60.0), px(40.0))
    );
    drag(cx, "panel:two:resize", (-900.0, -900.0));
    let size = owner.read_with(cx, |o, cx| o.panels.read(cx).box_size("two"));
    assert_eq!(size, Some((220.0, 120.0)), "no smaller than its least");
    // Closed by its owner: no event.
    owner.update_in(cx, |owner, window, cx| {
        owner
            .panels
            .update(cx, |panels, cx| panels.close("two", window, cx));
    });
    cx.run_until_parked();
    assert_eq!(ids(&owner, cx), ["one"]);
    assert_eq!(events(&owner, cx), []);
}

#[gpui::test]
fn on_the_desktop_a_panel_is_a_window(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, PanelMode::Windows);
    let windows = |cx: &mut VisualTestContext| cx.update(|_, cx| cx.windows().len());
    assert_eq!(windows(cx), 1);
    show(&owner, spec("one"), cx);
    assert_eq!(windows(cx), 2);
    let handle = owner
        .read_with(cx, |o, cx| o.panels.read(cx).window("one"))
        .expect("a window");
    let main = cx.update(|window, _| window.window_handle());
    assert_ne!(handle, main);
    // Opening it again only raises it.
    show(&owner, spec("one"), cx);
    assert_eq!(windows(cx), 2);

    let mut panel = VisualTestContext::from_window(handle, cx);
    let size = panel.update(|window, _| window.viewport_size());
    assert_eq!(size, gpui::size(px(300.0), px(200.0)));
    // Its view has the keys, and follows its window's size.
    let field = owner.read_with(&panel, |o, _| o.fields[0].clone());
    panel.update(|window, _| window.activate_window());
    panel.run_until_parked();
    panel.simulate_keystrokes("tab");
    panel.simulate_input("x");
    assert_eq!(field.read_with(&panel, |f, _| f.text().to_string()), "x");
    let corner = panel.debug_bounds("corner").expect("content");
    assert_eq!(corner.right(), px(300.0));
    panel.simulate_resize(gpui::size(px(420.0), px(260.0)));
    panel.run_until_parked();
    let corner = panel.debug_bounds("corner").expect("content");
    assert_eq!((corner.right(), corner.bottom()), (px(420.0), px(260.0)));

    // Closed by the user, with the window's own button.
    panel.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!(events(&owner, cx), [PanelEvent::Closed("one".into())]);
    assert_eq!(ids(&owner, cx), Vec::<String>::new());
    assert_eq!(windows(cx), 1);
}

#[gpui::test]
fn a_panel_window_closes_from_its_own_content_and_with_its_owner(cx: &mut TestAppContext) {
    let (owner, cx) = open(cx, PanelMode::Windows);
    show(&owner, spec("one"), cx);
    let handle = owner
        .read_with(cx, |o, cx| o.panels.read(cx).window("one"))
        .expect("a window");
    // As a Done button does: the window is busy while it asks to be closed.
    let panels = owner.read_with(cx, |o, _| o.panels.clone());
    handle
        .update(cx, |_, window, cx| {
            panels.update(cx, |panels, cx| panels.close("one", window, cx));
        })
        .expect("open");
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 1);
    assert_eq!(events(&owner, cx), [], "asked for, not the user's close");

    // Closed before the platform opened it: no window stays.
    owner.update_in(cx, |owner, window, cx| {
        owner.panels.update(cx, |panels, cx| {
            panels.open(
                spec("late"),
                |_, cx| cx.new(|_| gpui::Empty).into(),
                window,
                cx,
            );
            panels.close("late", window, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 1);

    // The main window goes, and its panels with it.
    show(&owner, spec("two"), cx);
    assert_eq!(cx.update(|_, cx| cx.windows().len()), 2);
    drop((owner, panels));
    let app = cx.cx.clone();
    cx.update(|window, _| window.remove_window());
    app.run_until_parked();
    assert_eq!(app.read(|cx| cx.windows().len()), 0);
}
