//! The tools of the Tracks area and the Flex markers through GPUI's test context.

mod support;

use std::sync::{Arc, OnceLock};

use gpui::{Modifiers, TestAppContext, VisualTestContext};
use prowave_document::flex_edit::FlexEdit;
use prowave_document::model::{AudioRegion, Project, Region, Track, TrackKind};
use prowave_engine::{AudioFile, FlexMode, WarpPoint};
use prowave_studio::session::Session;
use prowave_studio::tracks_area::TrackTool;
use support::lanes::*;
use support::*;

fn tool(s: &Session) -> TrackTool {
    s.ui.tracks.tool
}

fn regions(s: &Session) -> usize {
    s.project.tracks[0].regions.len()
}

fn muted(s: &Session) -> bool {
    s.project.tracks[0].regions[0].params.mute
}

fn take(
    shell: &gpui::Entity<prowave_gpui::shell::Shell>,
    cx: &mut VisualTestContext,
    t: TrackTool,
) {
    change(shell, cx, |s| s.ui.tracks.tool = t);
}

#[gpui::test]
fn the_pencil_draws_a_midi_region_by_click_and_drag_in_the_tracks_area(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[]]));
    take(&shell, cx, TrackTool::Pencil);
    let at = middle(&shell, cx, 8.0, 0);
    click_at(cx, at);
    assert_eq!(bars(&shell, cx, 0), [(3.0, 1.0)]);
    let from = middle(&shell, cx, 16.0, 0);
    let to = middle(&shell, cx, 28.0, 0);
    drag(cx, from, to);
    let drawn = bars(&shell, cx, 0);
    assert_eq!(drawn.len(), 2);
    assert!(drawn[1].0 > drawn[0].0, "the drag starts later: {drawn:?}");
    assert!(drawn[1].1 > 2.0, "the drag sets the length: {drawn:?}");
    assert!(read(&shell, cx, |s| s.ui.tracks.pencil_drag.is_none()));
    assert_eq!(undo_steps(&shell, cx), 2);
}

#[gpui::test]
fn a_click_on_a_row_picks_that_tool_and_closes_the_menu(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[]]));
    assert_eq!(read(&shell, cx, tool), TrackTool::Pointer);
    click(cx, "tool");
    choose(cx, &["Fade Tool"]);
    assert_eq!(read(&shell, cx, tool), TrackTool::Fade);
    assert!(!drawn(cx, "menu:0:Fade Tool"), "the menu closes");
}

#[gpui::test]
fn escape_closes_the_tool_menu_without_a_pick(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[]]));
    click(cx, "tool");
    assert!(drawn(cx, "menu:0:Rotate Tool"));
    key(cx, "escape");
    assert!(!drawn(cx, "menu:0:Rotate Tool"));
    assert_eq!(read(&shell, cx, tool), TrackTool::Pointer);
}

#[gpui::test]
fn the_mute_scissors_glue_and_eraser_tools_act_on_the_clicked_region(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[(1.0, 4.0)]]));
    let at = middle(&shell, cx, 8.0, 0);
    take(&shell, cx, TrackTool::Mute);
    click_at(cx, at);
    assert!(read(&shell, cx, muted));
    click_at(cx, at);
    assert!(!read(&shell, cx, muted));

    take(&shell, cx, TrackTool::Scissors);
    click_at(cx, at);
    assert_eq!(bars(&shell, cx, 0), [(1.0, 2.0), (3.0, 2.0)]);

    take(&shell, cx, TrackTool::Glue);
    let first = middle(&shell, cx, 4.0, 0);
    click_at(cx, first);
    assert_eq!(bars(&shell, cx, 0), [(1.0, 4.0)]);

    take(&shell, cx, TrackTool::Eraser);
    click_at(cx, first);
    assert_eq!(read(&shell, cx, regions), 0);
    assert_eq!(undo_steps(&shell, cx), 5);
}

#[gpui::test]
fn the_text_tool_renames_a_region_and_command_swaps_in_its_tool(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[(1.0, 4.0)]]));
    // Command-click mutes while the Pointer stays in hand.
    change(&shell, cx, |s| {
        s.ui.tracks.tools.command_tool = Some(TrackTool::Mute);
    });
    let at = middle(&shell, cx, 8.0, 0);
    let command = cx.update(|_, cx| Modifiers::secondary_key(cx));
    click_with(cx, at, command);
    assert!(read(&shell, cx, muted));
    assert_eq!(read(&shell, cx, tool), TrackTool::Pointer);

    take(&shell, cx, TrackTool::Text);
    click_at(cx, at);
    key(cx, "end");
    cx.simulate_input(" verse");
    key(cx, "enter");
    let name = read(&shell, cx, |s| s.project.tracks[0].regions[0].name.clone());
    assert!(name.ends_with(" verse"), "{name}");
}

/// A project with one audio track: a two-second sound on a two-bar region at bar 1, with
/// Flex Time on and one marker halfway (one second in).
fn project_with_marker() -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    let mut track = Track::new("Audio 1", TrackKind::Audio);
    let file = AudioFile {
        path: "drums.wav".into(),
        sample_rate: 44_100,
        frames: 88_200,
        channels: 2,
    };
    let mut flex = FlexEdit::new(file.clone(), FlexMode::Rhythmic);
    flex.markers = vec![WarpPoint { src: 1.0, dst: 1.0 }];
    track.regions.push(Region {
        name: "drums".into(),
        start_bar: 1.0,
        len_bars: 2.0,
        audio: Some(AudioRegion {
            flex: Some(flex),
            ..AudioRegion::whole(file, Arc::new(OnceLock::new()))
        }),
        ..Default::default()
    });
    p.tracks.push(track);
    p.selected_track = 0;
    p
}

fn markers(s: &Session) -> Vec<WarpPoint> {
    let audio = s.project.tracks[0].regions[0].audio.as_ref();
    audio
        .and_then(|a| a.flex.as_ref())
        .map_or(Vec::new(), |f| f.markers.clone())
}

fn length(s: &Session) -> f64 {
    let audio = s.project.tracks[0].regions[0].audio.as_ref();
    audio
        .and_then(|a| a.flex.as_ref())
        .map_or(0.0, |f| f.length())
}

/// The point of the region `seconds` into a result `length` seconds long, the region being two
/// bars of 4/4.
fn at_second(
    shell: &gpui::Entity<prowave_gpui::shell::Shell>,
    cx: &mut VisualTestContext,
    seconds: f64,
) -> gpui::Point<gpui::Pixels> {
    let length = read(shell, cx, length);
    middle(shell, cx, seconds / length * 8.0, 0)
}

#[gpui::test]
fn a_flex_marker_follows_the_pointer_and_leaves_the_region_alone(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project_with_marker());
    let marker = at_second(&shell, cx, 1.0);
    let to = marker + gpui::point(gpui::px(30.0), gpui::px(0.0));
    drag(cx, marker, to);
    let markers = read(&shell, cx, markers);
    assert_eq!(markers.len(), 1);
    assert_eq!(markers[0].src, 1.0, "the recording moment stays put");
    assert!(markers[0].dst > 1.3, "moved to {} seconds", markers[0].dst);
    assert_eq!(bars(&shell, cx, 0), [(1.0, 2.0)], "the region stays");
    assert_eq!(undo_steps(&shell, cx), 1);
}

#[gpui::test]
fn a_second_drag_and_a_double_click_use_the_result_length(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project_with_marker());
    let by = gpui::point(gpui::px(10.0), gpui::px(0.0));
    let marker = at_second(&shell, cx, 1.0);
    drag(cx, marker, marker + by);
    let first = read(&shell, cx, markers)[0].dst;
    assert!(read(&shell, cx, length) > 2.0);

    // The marker is drawn on the result's scale now: grabbing it there moves it again.
    let at = at_second(&shell, cx, first);
    drag(cx, at, at + by);
    let second = read(&shell, cx, markers)[0].dst;
    assert!(second > first + 0.1, "{second} after {first}");
    assert_eq!(bars(&shell, cx, 0), [(1.0, 2.0)]);

    // A double-click maps by the new length: half a second into the result.
    pass(cx, 1000);
    let spot = at_second(&shell, cx, 0.5);
    double_click_at(cx, spot);
    let found = read(&shell, cx, markers);
    assert!(
        found.iter().any(|m| (m.dst - 0.5).abs() < 0.02),
        "no marker at half a second: {found:?}"
    );
}

#[gpui::test]
fn a_double_click_adds_a_flex_marker_and_another_removes_it(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project_with_marker());
    // A quarter into the region (half a second), away from the marker at one second.
    let empty = at_second(&shell, cx, 0.5);
    double_click_at(cx, empty);
    let found = read(&shell, cx, markers);
    assert_eq!(found.len(), 2, "a marker was added");
    let added = found.iter().find(|m| (m.dst - 0.5).abs() < 0.02);
    let added = added.expect("the new marker at half a second");
    assert_eq!(added.src, added.dst, "nothing is moved by adding it");
    pass(cx, 1000);
    double_click_at(cx, empty);
    assert_eq!(read(&shell, cx, markers).len(), 1, "the marker was removed");
}
