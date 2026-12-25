//! Scroll areas, the virtual list and the splitter through GPUI's test context.

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    div, point, px, size, InteractiveElement, IntoElement, Modifiers, ParentElement, ScrollDelta,
    ScrollEvent, ScrollHandle, Styled, TestAppContext, UniformListScrollHandle, VisualTestContext,
};
use prowave_ui_kit::{list_scroll, scroll_area, virtual_list, Grow, ScrollAxes, Splitter};
use support::*;

fn wheel(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>, dx: f32, dy: f32) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
        ..Default::default()
    });
}

/// A 200 by 100 area over content of `width` by `height`, at (300, 300).
fn area(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (ScrollHandle, &mut VisualTestContext) {
    let handle = ScrollHandle::new();
    let kept = handle.clone();
    let (_, cx) = open(cx, 0.0, move |_, cx| {
        div()
            .w(px(200.0))
            .h(px(100.0))
            .child(scroll_area(
                "area",
                &kept,
                ScrollAxes::Both,
                div().flex_shrink_0().w(px(width)).h(px(height)),
                cx,
            ))
            .into_any_element()
    });
    (handle, cx)
}

#[gpui::test]
fn an_area_scrolls_by_wheel_and_by_its_scrollbars(cx: &mut TestAppContext) {
    let (handle, cx) = area(cx, 500.0, 400.0);
    assert_eq!(handle.max_offset(), point(px(300.0), px(300.0)));
    let at = center(cx, "area");
    wheel(cx, at, 0.0, -50.0);
    assert_eq!(handle.offset(), point(px(0.0), px(-50.0)));
    wheel(cx, at, -70.0, 0.0);
    assert_eq!(handle.offset(), point(px(-70.0), px(-50.0)));

    // The vertical thumb is about a quarter of its track, which ends above the other bar;
    // dragged to the end.
    let track = bounds(cx, "area-v");
    let grip = point(track.center().x, track.origin.y + px(20.0));
    drag(cx, grip, &[off(grip, 0.0, 10.0), off(grip, 0.0, 500.0)]);
    assert_eq!(handle.offset().y, px(-300.0));
    assert_eq!(track.size.height, px(100.0 - 11.0));
    drag(cx, off(grip, 0.0, 55.0), &[off(grip, 0.0, -500.0)]);
    assert_eq!(handle.offset().y, px(0.0));
    // Beside the thumb: a view further.
    let beside = point(track.center().x, track.bottom() - px(4.0));
    down(cx, beside);
    up(cx, beside);
    assert_eq!(handle.offset().y, px(-100.0));

    let track = bounds(cx, "area-h");
    let grip = point(track.origin.x + px(40.0), track.center().y);
    drag(cx, grip, &[off(grip, 800.0, 0.0)]);
    assert_eq!(handle.offset().x, px(-300.0));
}

/// Content that has no size of its own given, as a row of strips or a column of names.
#[gpui::test]
fn content_keeps_its_own_size_along_the_way_it_scrolls(cx: &mut TestAppContext) {
    let (across, down) = (ScrollHandle::new(), ScrollHandle::new());
    let kept = (across.clone(), down.clone());
    let (_, cx) = open(cx, 0.0, move |_, cx| {
        let piece = |w: f32, h: f32| div().flex_shrink_0().w(px(w)).h(px(h));
        let row = div()
            .flex()
            .h_full()
            .debug_selector(|| "row".to_string())
            .children((0..5).map(|_| piece(60.0, 10.0)));
        let column = div()
            .flex()
            .flex_col()
            .debug_selector(|| "column".to_string())
            .children((0..9).map(|_| div().flex_shrink_0().h(px(20.0)).child("name")));
        let boxed = || div().w(px(200.0)).h(px(100.0));
        div()
            .flex()
            .gap(px(10.0))
            .child(boxed().child(scroll_area(
                "across",
                &kept.0,
                ScrollAxes::Horizontal,
                row,
                cx,
            )))
            .child(boxed().child(scroll_area(
                "down",
                &kept.1,
                ScrollAxes::Vertical,
                column,
                cx,
            )))
            .into_any_element()
    });
    assert_eq!(across.max_offset(), point(px(100.0), px(0.0)));
    assert_eq!(down.max_offset(), point(px(0.0), px(80.0)));
    // Across the way it scrolls, the content fills the area.
    assert_eq!(bounds(cx, "row").size, size(px(300.0), px(100.0)));
    assert_eq!(bounds(cx, "column").size, size(px(200.0), px(180.0)));
}

#[gpui::test]
fn content_that_fits_has_no_scrollbar_to_catch_a_press(cx: &mut TestAppContext) {
    let (handle, cx) = area(cx, 150.0, 80.0);
    assert_eq!(handle.max_offset(), point(px(0.0), px(0.0)));
    let track = bounds(cx, "area-v");
    let at = point(track.center().x, track.bottom() - px(4.0));
    down(cx, at);
    up(cx, at);
    wheel(cx, at, -20.0, -20.0);
    assert_eq!(handle.offset(), point(px(0.0), px(0.0)));
}

#[gpui::test]
fn a_list_of_a_hundred_thousand_rows_builds_those_in_view(cx: &mut TestAppContext) {
    let handle = UniformListScrollHandle::new();
    let built = Rc::new(RefCell::new(Vec::new()));
    let (kept, seen) = (handle.clone(), built.clone());
    let (owner, cx) = open(cx, 0.0, move |_, _| {
        let seen = seen.clone();
        let rows = move |range: std::ops::Range<usize>, _: &mut gpui::Window, _: &mut gpui::App| {
            seen.borrow_mut().push(range.clone());
            range
                .map(|row| div().h(px(20.0)).child(format!("{row}")).into_any_element())
                .collect()
        };
        div()
            .w(px(200.0))
            .h(px(100.0))
            .child(virtual_list("list", 100_000, &kept, rows))
            .into_any_element()
    });
    let redraw = |cx: &mut VisualTestContext| {
        owner.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    };
    let scroll = list_scroll(&handle);
    built.borrow_mut().clear();
    redraw(cx);
    let widest = built.borrow().iter().map(|r| r.len()).max();
    assert_eq!(widest, Some(5), "{built:?}");
    assert_eq!(scroll.max_offset().y, px(100_000.0 * 20.0 - 100.0));

    handle.scroll_to_item(99_999, gpui::ScrollStrategy::Nearest);
    built.borrow_mut().clear();
    redraw(cx);
    assert!(
        built.borrow().iter().any(|r| r.contains(&99_999)),
        "{built:?}"
    );

    let track = bounds(cx, "list-v");
    let grip = point(track.center().x, track.bottom() - px(8.0));
    drag(cx, grip, &[off(grip, 0.0, -36.0)]);
    let at = -f32::from(scroll.offset().y);
    assert!(at > 900_000.0 && at < 1_300_000.0, "{at}");
}

/// Two panes side by side, the second `value` points wide, in a window.
fn split(cx: &mut TestAppContext) -> (gpui::Entity<Owner>, &mut VisualTestContext) {
    open(cx, 100.0, |owner, cx| {
        let on_edit = Owner::edit(cx);
        div()
            .flex()
            .w(px(400.0))
            .h(px(100.0))
            .child(div().flex_1())
            .child(
                Splitter::new("split", owner.value, 60.0, 240.0, Grow::Left)
                    .default_value(120.0)
                    .on_edit(on_edit),
            )
            .child(div().w(px(owner.value)))
            .into_any_element()
    })
}

#[gpui::test]
fn a_splitter_follows_the_pointer_between_its_limits(cx: &mut TestAppContext) {
    let (owner, cx) = split(cx);
    let at = center(cx, "split");
    down(cx, at);
    move_to(cx, off(at, -30.0, 0.0));
    assert_eq!(
        value(&owner, cx),
        130.0,
        "leftwards makes the right pane wider"
    );
    // Far past the limit and back: the divider stays under the pointer.
    move_to(cx, off(at, -900.0, 0.0));
    assert_eq!(value(&owner, cx), 240.0);
    move_to(cx, off(at, -30.0, 40.0));
    assert_eq!(value(&owner, cx), 130.0);
    move_to(cx, off(at, 900.0, 0.0));
    up(cx, off(at, 900.0, 0.0));
    assert_eq!(value(&owner, cx), 60.0);
    assert_one_gesture(&edits(&owner, cx), 60.0);
    assert_eq!(center(cx, "split").x, at.x + px(40.0));

    let at = center(cx, "split");
    down(cx, at);
    up(cx, at);
    assert_eq!(edits(&owner, cx), [], "a press alone changes nothing");
    second_click(cx, at);
    assert_eq!(value(&owner, cx), 120.0);
}

#[gpui::test]
fn the_arrows_move_a_splitter_the_way_they_point(cx: &mut TestAppContext) {
    let (owner, cx) = split(cx);
    key(cx, "tab");
    key(cx, "left");
    assert_eq!(value(&owner, cx), 110.0);
    key(cx, "right");
    key(cx, "right");
    assert_eq!(value(&owner, cx), 90.0);
    key(cx, "shift-left");
    assert!((value(&owner, cx) - 92.0).abs() < 1e-3);
    key(cx, "home");
    assert_eq!(value(&owner, cx), 60.0);
    key(cx, "end");
    assert_eq!(value(&owner, cx), 240.0);
}

#[gpui::test]
fn a_splitter_reaches_back_over_the_pane_before_it(cx: &mut TestAppContext) {
    let (owner, cx) = split(cx);
    let line = center(cx, "split");
    assert_eq!(bounds(cx, "split").size, size(px(6.0), px(100.0)));
    let beside = off(line, -2.0, 30.0);
    drag(cx, beside, &[off(beside, -10.0, 0.0)]);
    assert_eq!(value(&owner, cx), 110.0);
}
