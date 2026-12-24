//! The Atmos windows and the width ring of a stereo pan in a test window: the egui app's
//! tests of them, under their names.

mod support;

use gpui::{point, px, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext};
use prowave_engine::spatial::Role;
use support::*;

#[gpui::test]
fn the_menu_opens_the_room_and_the_panner_of_the_selected_track(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        s.project
            .add_track(prowave_document::model::TrackKind::Audio);
        s.project.selected_track = 1;
        s.project.atmos.on = true;
        s.project.tracks[1].params.spatial.role = Role::Object;
    });
    click(cx, "menubar:Mix");
    click(cx, "menu:0:Dolby Atmos…");
    click(cx, "menubar:Mix");
    click(cx, "menu:0:3D Object Panner…");
    let view = read(&shell, cx, |s| {
        let atmos = &s.ui.file_menu.atmos;
        (atmos.is_open(), atmos.panner)
    });
    assert_eq!(view, (true, Some(1)));
    assert!(drawn(cx, "room-top") && drawn(cx, "position-z"));
}

/// A drag in the panner's top view moves the object, as one undo step.
#[gpui::test]
fn a_drag_in_the_top_view_moves_the_track(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        s.project.selected_track = 0;
        s.project.atmos.on = true;
        s.project.tracks[0].params.spatial.role = Role::Object;
        s.ui.file_menu.atmos.panner = Some(0);
    });
    let place = |shell: &gpui::Entity<prowave_gpui::shell::Shell>,
                 cx: &mut gpui::VisualTestContext| {
        read(shell, cx, |s| {
            let spatial = s.project.tracks[0].params.spatial;
            (spatial.position[0], spatial.position[1])
        })
    };
    let before = (place(&shell, cx), undo_steps(&shell, cx));
    let from = center(cx, "room-top");
    let to = point(from.x + px(60.0), from.y - px(40.0));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let after = place(&shell, cx);
    assert!(
        after.0 > 0.2 && after.1 > 0.1,
        "{:?} to {after:?}",
        before.0
    );
    assert_eq!(undo_steps(&shell, cx), before.1 + 1);
}

#[gpui::test]
fn dragging_the_ring_changes_the_width_and_a_double_click_restores_it(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        s.project.selected_track = 0;
        s.project.tracks[0].stereo_width = Some(1.0);
    });
    let width = |shell: &gpui::Entity<prowave_gpui::shell::Shell>,
                 cx: &mut gpui::VisualTestContext| {
        read(shell, cx, |s| s.project.tracks[0].stereo_width)
    };
    let bounds = cx.debug_bounds("mixer-t0-width").expect("the ring");
    // The pan knob sits on the middle of the ring: hold the ring by its top edge.
    let at = point(bounds.center().x, bounds.top() + px(2.0));
    let drag = |cx: &mut gpui::VisualTestContext, down: f32| {
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        for part in 1..=4 {
            let to = point(at.x, at.y + px(down * part as f32 / 4.0));
            cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        }
        let to = point(at.x, at.y + px(down));
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    };
    drag(cx, 80.0);
    assert!(width(&shell, cx) < Some(1.0), "{:?}", width(&shell, cx));
    cx.simulate_event(MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_event(MouseUpEvent {
        position: at,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.run_until_parked();
    assert_eq!(width(&shell, cx), Some(1.0));
    drag(cx, 160.0);
    assert!(width(&shell, cx) < Some(0.0), "{:?}", width(&shell, cx));
}
