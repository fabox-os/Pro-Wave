//! Track and region automation through GPUI's test context: what the egui app's tests of the
//! lanes and of the Automation editor do, with the pointer on the real window, and each gesture
//! one undo step.

mod support;

use gpui::{
    point, px, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    TestAppContext, VisualTestContext,
};
use prowave_document::automation::frac_of;
use prowave_document::model::{AutoMode, AutoPoint, AutoTarget, Insert, Project};
use prowave_engine::FxKind;
use prowave_gpui::shell::Shell;
use prowave_studio::automation_editor::Plot;
use prowave_studio::automation_lanes::{self, LaneKind};
use prowave_studio::session::Session;
use prowave_studio::tracks_area::{row_layout, TrackTool};
use support::lanes::*;
use support::*;

/// The window position of `beat` and `value` on the lane of track `t`.
fn on_lane(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    beat: f64,
    t: usize,
    value: f32,
) -> Point<Pixels> {
    let down = read(shell, cx, |s| {
        let row = row_layout(&s.project, s.ui.tracks.row_h)[t].1;
        let (head, bottom) = automation_lanes::band(&s.project, t, row).expect("a lane");
        let target = s.project.tracks[t].auto.shown;
        let inner = bottom - head - 6.0;
        bottom - 3.0 - frac_of(target, value) * inner
    });
    lane(shell, cx, beat, t, down)
}

fn shown(p: &Project) -> Vec<(f64, f32)> {
    let auto = &p.tracks[0].auto;
    auto.lane(auto.shown)
        .iter()
        .map(|pt| (pt.beat, pt.value))
        .collect()
}

fn points(s: &Session) -> Vec<(f64, f32)> {
    shown(&s.project)
}

fn right_click_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
}

/// Track automation of one track of pan shown, at rows 100 points high.
fn open_lanes(cx: &mut TestAppContext, mut p: Project) -> (Entity<Shell>, &mut VisualTestContext) {
    p.tracks[0].auto.shown = AutoTarget::Pan;
    let (shell, cx) = open_project(cx, p);
    change(&shell, cx, |s| {
        s.ui.auto_lanes.shown = Some(LaneKind::Track);
        s.ui.tracks.row_h = 100.0;
    });
    (shell, cx)
}

fn close_to((beat, value): (f64, f32), want: (f64, f32)) {
    assert!(
        (beat - want.0).abs() < 0.05 && (value - want.1).abs() < 0.04,
        "({beat}, {value}) is not {want:?}"
    );
}

#[gpui::test]
fn a_click_adds_a_point_a_drag_moves_it_and_a_right_click_removes_it(cx: &mut TestAppContext) {
    let (shell, cx) = open_lanes(cx, project(&[&[(1.0, 4.0)]]));
    let at = on_lane(&shell, cx, 2.0, 0, 0.0);
    click_at(cx, at);
    let now = read(&shell, cx, points);
    assert_eq!(now.len(), 1);
    close_to(now[0], (2.0, 0.0));
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].auto.mode),
        AutoMode::Read
    );
    assert_eq!(undo_steps(&shell, cx), 1);

    let to = on_lane(&shell, cx, 3.0, 0, 1.0);
    drag(cx, at, to);
    let now = read(&shell, cx, points);
    assert_eq!(now.len(), 1);
    close_to(now[0], (3.0, 1.0));
    assert_eq!(undo_steps(&shell, cx), 2);
    key(cx, UNDO);
    close_to(read(&shell, cx, points)[0], (2.0, 0.0));
    key(cx, REDO);

    right_click_at(cx, to);
    assert!(read(&shell, cx, points).is_empty());
    // The region under the lane was never touched.
    assert_eq!(bars(&shell, cx, 0), [(1.0, 4.0)]);
    assert!(read(&shell, cx, |s| s.ui.tracks.selected.is_none()));
}

#[gpui::test]
fn a_double_click_on_a_point_removes_it(cx: &mut TestAppContext) {
    let mut p = project(&[&[(1.0, 4.0)]]);
    p.tracks[0].auto.pan = vec![AutoPoint::new(4.0, 0.5)];
    let (shell, cx) = open_lanes(cx, p);
    let at = on_lane(&shell, cx, 4.0, 0, 0.5);
    double_click_at(cx, at);
    assert!(read(&shell, cx, points).is_empty());
}

#[gpui::test]
fn region_lanes_are_edited_in_the_region_under_the_pointer(cx: &mut TestAppContext) {
    // The region starts one beat into the song.
    let (shell, cx) = open_lanes(cx, project(&[&[(1.25, 4.0)]]));
    change(&shell, cx, |s| {
        s.ui.auto_lanes.shown = Some(LaneKind::Region)
    });
    let at = on_lane(&shell, cx, 3.0, 0, 0.0);
    click_at(cx, at);
    let in_region = |s: &Session| {
        let lane = s.project.tracks[0].regions[0].auto.lane(AutoTarget::Pan);
        lane.iter().map(|p| (p.beat, p.value)).collect::<Vec<_>>()
    };
    let now = read(&shell, cx, in_region);
    assert_eq!(now.len(), 1);
    close_to(now[0], (2.0, 0.0));
    assert!(read(&shell, cx, |s| s.project.tracks[0]
        .auto
        .pan
        .is_empty()));
    // Outside every region the lane takes the press and nothing happens.
    let beside = on_lane(&shell, cx, 30.0, 0, 0.0);
    click_at(cx, beside);
    assert_eq!(read(&shell, cx, in_region).len(), 1);
    assert_eq!(undo_steps(&shell, cx), 1);
}

#[gpui::test]
fn the_toolbar_button_and_the_menu_show_and_hide_the_lanes(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[(1.0, 2.0)]]));
    let lanes = |s: &Session| s.ui.auto_lanes.shown;
    click(cx, "automation");
    assert_eq!(read(&shell, cx, lanes), Some(LaneKind::Track));
    assert!(drawn(cx, "auto-choose-0"));
    click(cx, "automation");
    assert_eq!(read(&shell, cx, lanes), None);
    assert!(!drawn(cx, "auto-choose-0"));
}

#[gpui::test]
fn the_list_of_a_lane_chooses_what_it_shows(cx: &mut TestAppContext) {
    let (shell, cx) = open_lanes(cx, project(&[&[(1.0, 2.0)]]));
    click(cx, "auto-choose-0");
    choose(cx, &["Volume"]);
    let target = read(&shell, cx, |s| s.project.tracks[0].auto.shown);
    assert_eq!(target, AutoTarget::Volume);
    // Choosing is not an edit of the song.
    assert_eq!(read(&shell, cx, |s| s.project.tracks[0].auto.pan.len()), 0);
}

#[gpui::test]
fn the_select_tool_takes_a_stretch_moves_and_deletes_it(cx: &mut TestAppContext) {
    let mut p = project(&[&[(1.0, 4.0)]]);
    p.tracks[0].auto.pan = vec![
        AutoPoint::new(2.0, 0.0),
        AutoPoint::new(4.0, 0.0),
        AutoPoint::new(8.0, 0.0),
        AutoPoint::new(14.0, 0.0),
    ];
    let (shell, cx) = open_lanes(cx, p);
    change(&shell, cx, |s| {
        s.ui.tracks.tool = TrackTool::AutomationSelect
    });
    let (from, to) = (
        on_lane(&shell, cx, 3.0, 0, 0.5),
        on_lane(&shell, cx, 9.0, 0, 0.5),
    );
    drag(cx, from, to);
    let range = read(&shell, cx, |s| s.ui.auto_lanes.selection.range());
    let (lane, start, end) = range.expect("a stretch");
    assert_eq!(lane, (0, None));
    assert!((start - 3.0).abs() < 0.05 && (end - 9.0).abs() < 0.05);
    // Dragging inside it moves its points together.
    let (from, to) = (
        on_lane(&shell, cx, 6.0, 0, 0.0),
        on_lane(&shell, cx, 7.0, 0, 0.5),
    );
    drag(cx, from, to);
    let now = read(&shell, cx, points);
    close_to(now[1], (5.0, 0.5));
    close_to(now[2], (9.0, 0.5));
    close_to(now[0], (2.0, 0.0));
    // Delete removes the points of the stretch, not the region.
    key(cx, "delete");
    let now = read(&shell, cx, points);
    assert_eq!(now.len(), 2);
    assert_eq!(bars(&shell, cx, 0), [(1.0, 4.0)]);
}

#[gpui::test]
fn the_curve_tool_bends_a_stretch(cx: &mut TestAppContext) {
    let mut p = project(&[&[(1.0, 4.0)]]);
    p.tracks[0].auto.pan = vec![AutoPoint::new(2.0, -1.0), AutoPoint::new(10.0, 1.0)];
    let (shell, cx) = open_lanes(cx, p);
    change(&shell, cx, |s| {
        s.ui.tracks.tool = TrackTool::AutomationCurve
    });
    let (from, to) = (
        on_lane(&shell, cx, 6.0, 0, 0.0),
        on_lane(&shell, cx, 6.0, 0, 0.6),
    );
    drag(cx, from, to);
    let curve = read(&shell, cx, |s| s.project.tracks[0].auto.pan[0].curve);
    assert!(curve.abs() > 0.2, "{curve}");
    assert_eq!(undo_steps(&shell, cx), 1);
}

#[gpui::test]
fn taking_up_an_automation_tool_shows_the_lanes(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[(1.0, 2.0)]]));
    change(&shell, cx, |s| {
        s.ui.tracks.tool = TrackTool::AutomationCurve
    });
    assert_eq!(
        read(&shell, cx, |s| s.ui.auto_lanes.shown),
        Some(LaneKind::Track)
    );
}

#[gpui::test]
fn a_drag_on_lanes_hidden_under_it_ends_and_is_one_step(cx: &mut TestAppContext) {
    let (shell, cx) = open_lanes(cx, project(&[&[(1.0, 4.0)]]));
    let (from, to) = (
        on_lane(&shell, cx, 2.0, 0, 0.0),
        on_lane(&shell, cx, 4.0, 0, 0.5),
    );
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    change(&shell, cx, |s| s.ui.auto_lanes.shown = None);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(read(&shell, cx, points).len(), 1);
    assert_eq!(undo_steps(&shell, cx), 1);
}

/// The Automation editor on track 0 of `p`, and where its drawing puts beats and values.
fn open_editor(cx: &mut TestAppContext, p: Project) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = open_project(cx, p);
    change(&shell, cx, |s| s.ui.mixer.auto_editor.track = Some(0));
    (shell, cx)
}

fn in_editor(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    beat: f64,
    value: f32,
) -> Point<Pixels> {
    let canvas = bounds(cx, "auto-canvas");
    let (from, span, target) = read(shell, cx, |s| {
        let ed = &s.ui.mixer.auto_editor;
        (ed.from, ed.span, s.project.tracks[0].auto.shown)
    });
    let plot = Plot {
        left: 0.0,
        top: 0.0,
        width: f32::from(canvas.size.width),
        height: f32::from(canvas.size.height),
        from,
        span,
        target,
    };
    let (x, y) = plot.pos(beat, value);
    canvas.origin + point(px(x), px(y))
}

#[gpui::test]
fn a_shift_drag_on_a_diamond_gives_the_stretch_two_handles(cx: &mut TestAppContext) {
    let mut p = Project::empty();
    p.tracks[0].auto.mode = AutoMode::Touch;
    p.tracks[0].auto.volume = vec![AutoPoint::new(0.0, -20.0), AutoPoint::new(8.0, 0.0)];
    let (shell, cx) = open_editor(cx, p);
    let at = in_editor(&shell, cx, 4.0, -10.0);
    let up = at - point(px(0.0), px(30.0));
    let shift = Modifiers {
        shift: true,
        ..Modifiers::none()
    };
    drag_with(cx, at, up, shift);
    let first = read(&shell, cx, |s| s.project.tracks[0].auto.volume[0]);
    let handles = first.handles.expect("two handles");
    assert_eq!(first.curve, 0.0);
    assert!(handles.y1 > 0.34, "the dragged handle went up: {handles:?}");
}

#[gpui::test]
fn the_editor_opens_draws_edits_and_bends_a_lane(cx: &mut TestAppContext) {
    let (shell, cx) = open_editor(cx, Project::empty());
    assert!(drawn(cx, "auto-canvas"));
    let span = |s: &Session| s.ui.mixer.auto_editor.span;
    assert!(read(&shell, cx, span) >= 8.0, "a range was chosen");

    let spot = in_editor(&shell, cx, 4.0, -12.0);
    click_at(cx, spot);
    let volume = |s: &Session| {
        let lane = &s.project.tracks[0].auto.volume;
        lane.iter().map(|p| (p.beat, p.value)).collect::<Vec<_>>()
    };
    let now = read(&shell, cx, volume);
    assert_eq!(now.len(), 1);
    close_to(now[0], (4.0, -12.0));
    assert_eq!(undo_steps(&shell, cx), 1);
    let to = in_editor(&shell, cx, 6.0, -30.0);
    drag(cx, spot, to);
    close_to(read(&shell, cx, volume)[0], (6.0, -30.0));
    assert_eq!(undo_steps(&shell, cx), 2);
    // The diamond between two points bends the stretch.
    let first = in_editor(&shell, cx, 2.0, -6.0);
    click_at(cx, first);
    let diamond = in_editor(&shell, cx, 4.0, -18.0);
    let below = in_editor(&shell, cx, 4.0, -26.0);
    drag(cx, diamond, below);
    let curve = read(&shell, cx, |s| s.project.tracks[0].auto.volume[0].curve);
    assert!(curve.abs() > 0.1, "{curve}");
    // A double-click removes a point.
    double_click_at(cx, first);
    assert_eq!(read(&shell, cx, volume).len(), 1);

    // An effect lane shows too, and Clear Lane empties the one shown.
    change(&shell, cx, |s| {
        let t = &mut s.project.tracks[0];
        t.inserts = vec![Insert::new(FxKind::Limiter)];
        t.auto.shown = AutoTarget::Fx { slot: 0, param: 1 };
    });
    let spot = bounds(cx, "auto-canvas").center();
    click_at(cx, spot);
    let effect = |s: &Session| {
        let target = AutoTarget::Fx { slot: 0, param: 1 };
        s.project.tracks[0].auto.lane(target).len()
    };
    assert_eq!(read(&shell, cx, effect), 1);
    click(cx, "auto-clear");
    assert_eq!(read(&shell, cx, effect), 0);
    // The effect goes away: the editor falls back to the fader.
    change(&shell, cx, |s| s.project.tracks[0].inserts.clear());
    click(cx, "auto-mode");
    choose(cx, &["Touch"]);
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].auto.mode),
        AutoMode::Touch
    );
    assert_eq!(
        read(&shell, cx, |s| s.project.tracks[0].auto.shown),
        AutoTarget::Volume
    );
    assert!(shell.read_with(cx, |shell, cx| shell.menu_host().read(cx).menu().is_none()));
    let spot = in_editor(&shell, cx, 8.0, 0.0);
    click_at(cx, spot);
    assert_eq!(read(&shell, cx, volume).len(), 2, "the fader's lane");
    // A track that goes away closes the editor.
    change(&shell, cx, |s| s.project.tracks.clear());
    assert!(read(&shell, cx, |s| s.ui.mixer.auto_editor.track.is_none()));
    assert!(!drawn(cx, "auto-canvas"));
}

#[gpui::test]
fn the_editors_zoom_and_scroll_buttons_move_its_range(cx: &mut TestAppContext) {
    let (shell, cx) = open_editor(cx, project(&[&[(1.0, 4.0)]]));
    let range = |s: &Session| (s.ui.mixer.auto_editor.from, s.ui.mixer.auto_editor.span);
    let (_, span) = read(&shell, cx, range);
    click(cx, "auto-zoom-in");
    assert_eq!(read(&shell, cx, range), (0.0, span / 2.0));
    click(cx, "auto-forward");
    assert_eq!(read(&shell, cx, range), (span / 4.0, span / 2.0));
    click(cx, "auto-back");
    click(cx, "auto-zoom-out");
    assert_eq!(read(&shell, cx, range), (0.0, span));
}

#[gpui::test]
fn a_press_on_a_lane_under_the_marquee_tool_marks_time(cx: &mut TestAppContext) {
    let (shell, cx) = open_lanes(cx, project(&[&[(1.0, 4.0)]]));
    change(&shell, cx, |s| s.ui.tracks.tool = TrackTool::Marquee);
    let (from, to) = (
        on_lane(&shell, cx, 2.0, 0, 0.0),
        on_lane(&shell, cx, 8.0, 0, 0.0),
    );
    drag(cx, from, to);
    assert!(read(&shell, cx, points).is_empty());
    cx.simulate_event(MouseDownEvent {
        position: from,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 1,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position: from,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 1,
    });
    assert!(read(&shell, cx, points).is_empty());
}
