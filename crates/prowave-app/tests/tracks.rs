//! The Tracks area through GPUI's test context: the pointer on the lanes, the ruler and the
//! headers changes the project, and each gesture is one undo step.

mod support;

use gpui::{
    point, px, FileDropEvent, Modifiers, ScrollDelta, ScrollEvent, ScrollSource, TestAppContext,
    TouchPhase,
};
use prowave_studio::session::Session;
use prowave_studio::tracks_area::row_layout;
use support::lanes::*;
use support::*;

fn selection(s: &Session) -> Vec<(usize, usize)> {
    s.ui.tracks.selection()
}

#[gpui::test]
fn a_region_moves_across_tracks_and_undo_takes_it_back(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[(1.0, 2.0)], &[]]));
    let from = middle(&shell, cx, 4.0, 0);
    let to = middle(&shell, cx, 12.0, 1);
    drag(cx, from, to);
    assert_eq!(bars(&shell, cx, 0), []);
    assert_eq!(bars(&shell, cx, 1), [(3.0, 2.0)]);
    assert_eq!(read(&shell, cx, selection), [(1, 0)]);
    assert_eq!(undo_steps(&shell, cx), 1);
    key(cx, UNDO);
    assert_eq!(bars(&shell, cx, 0), [(1.0, 2.0)]);
    assert_eq!(bars(&shell, cx, 1), []);
}

#[gpui::test]
fn an_option_drag_leaves_the_original_and_moves_a_copy(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[(1.0, 2.0)]]));
    let from = middle(&shell, cx, 4.0, 0);
    let to = middle(&shell, cx, 20.0, 0);
    let option = Modifiers {
        alt: true,
        ..Modifiers::none()
    };
    drag_with(cx, from, to, option);
    assert_eq!(bars(&shell, cx, 0), [(1.0, 2.0), (5.0, 2.0)]);
    assert_eq!(undo_steps(&shell, cx), 1);
}

#[gpui::test]
fn the_right_edge_resizes_below_and_loops_above(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[(1.0, 2.0)]]));
    let height = read(&shell, cx, |s| {
        row_layout(&s.project, s.ui.tracks.row_h)[0].1
    });
    let edge = lane(&shell, cx, 8.0, 0, height * 0.8) - point(px(2.0), px(0.0));
    let to = lane(&shell, cx, 12.0, 0, height * 0.8);
    drag(cx, edge, to);
    assert_eq!(bars(&shell, cx, 0), [(1.0, 3.0)]);
    assert_eq!(undo_steps(&shell, cx), 1);

    let handle = lane(&shell, cx, 12.0, 0, height * 0.2) - point(px(2.0), px(0.0));
    let to = lane(&shell, cx, 24.0, 0, height * 0.2);
    drag(cx, handle, to);
    let looped = read(&shell, cx, |s| {
        s.project.tracks[0].regions[0].params.loop_beats
    });
    assert!(looped > 0.0, "{looped}");
    assert_eq!(bars(&shell, cx, 0), [(1.0, 3.0)]);
    assert_eq!(undo_steps(&shell, cx), 2);
}

#[gpui::test]
fn a_click_selects_shift_adds_and_a_box_takes_what_it_touches(cx: &mut TestAppContext) {
    let p = project(&[&[(1.0, 2.0)], &[(5.0, 2.0)], &[(9.0, 2.0)]]);
    let (shell, cx) = open_project(cx, p);
    let first = middle(&shell, cx, 4.0, 0);
    let second = middle(&shell, cx, 20.0, 1);
    click_at(cx, first);
    assert_eq!(read(&shell, cx, selection), [(0, 0)]);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::none()
    };
    click_with(cx, second, shift);
    assert_eq!(read(&shell, cx, selection), [(0, 0), (1, 0)]);

    // The box from an empty stretch of the second lane up over the first region.
    let from = middle(&shell, cx, 12.0, 1);
    let to = middle(&shell, cx, 2.0, 0);
    drag(cx, from, to);
    assert_eq!(read(&shell, cx, selection), [(0, 0)]);
    // A click on an empty lane selects nothing.
    let empty = middle(&shell, cx, 30.0, 2);
    click_at(cx, empty);
    assert_eq!(read(&shell, cx, selection), []);
    assert_eq!(undo_steps(&shell, cx), 0, "selecting is not an edit");
}

#[gpui::test]
fn dragging_the_playhead_follows_the_pointer_and_stops_at_the_start(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[]]));
    let ruler = cx.debug_bounds("ruler").expect("the ruler");
    let ppb = read(&shell, cx, |s| {
        s.ui.tracks.bar_w / s.project.bar_len(0) as f32
    });
    let at = |beat: f32| ruler.origin + point(px(beat * ppb), px(4.0));
    let position = |s: &Session| s.project.position_beats;

    cx.simulate_mouse_down(at(0.0), gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(8.0), gpui::MouseButton::Left, Modifiers::none());
    let followed = read(&shell, cx, position);
    assert!((followed - 8.0).abs() < 0.1, "{followed}");
    let left_of_lanes = at(0.0) - point(px(60.0), px(0.0));
    cx.simulate_mouse_move(left_of_lanes, gpui::MouseButton::Left, Modifiers::none());
    assert_eq!(read(&shell, cx, position), 0.0);
    cx.simulate_mouse_up(left_of_lanes, gpui::MouseButton::Left, Modifiers::none());
}

#[gpui::test]
fn the_ruler_sets_a_cycle_above_and_locates_below(cx: &mut TestAppContext) {
    let mut p = project(&[&[]]);
    (p.cycle, p.cycle_start, p.cycle_end) = (false, 0.0, 4.0);
    let (shell, cx) = open_project(cx, p);
    let ruler = cx.debug_bounds("ruler").expect("the ruler");
    let ppb = read(&shell, cx, |s| {
        s.ui.tracks.bar_w / s.project.bar_len(0) as f32
    });
    let at = |beat: f32, down: f32| ruler.origin + point(px(beat * ppb), px(down));
    drag(cx, at(16.0, 4.0), at(24.0, 4.0));
    let cycle = |s: &Session| {
        let p = &s.project;
        (p.cycle, p.cycle_start, p.cycle_end)
    };
    assert_eq!(read(&shell, cx, cycle), (true, 16.0, 24.0));
    let low = cx.update(|_, cx| cx.global::<prowave_ui_kit::Metrics>().ruler_h) - 3.0;
    click_at(cx, at(8.0, low));
    let position = read(&shell, cx, |s| s.project.position_beats);
    assert!((position - 8.0).abs() < 0.1, "{position}");
}

#[gpui::test]
fn rows_follow_each_tracks_height(cx: &mut TestAppContext) {
    let mut p = project(&[&[], &[], &[]]);
    p.tracks[1].height = 2.0;
    p.tracks[2].height = 0.5;
    let (shell, cx) = open_project(cx, p);
    let row_h = read(&shell, cx, |s| s.ui.tracks.row_h);
    let header = |cx: &mut gpui::VisualTestContext, name: &'static str| {
        let b = cx.debug_bounds(name).expect("a header");
        (f32::from(b.origin.y), f32::from(b.size.height))
    };
    let first = header(cx, "track-header-0");
    let second = header(cx, "track-header-1");
    let third = header(cx, "track-header-2");
    assert_eq!(first.1, row_h);
    assert_eq!(second, (first.0 + row_h, 2.0 * row_h));
    assert_eq!(third, (second.0 + 2.0 * row_h, 0.5 * row_h));
}

#[gpui::test]
fn the_tracks_of_a_folded_folder_take_no_room(cx: &mut TestAppContext) {
    let mut p = project(&[&[], &[], &[]]);
    assert_eq!(p.create_track_stack(&[1], false), Some(1));
    let (shell, cx) = open_project(cx, p);
    let top = |cx: &mut gpui::VisualTestContext| {
        f32::from(
            cx.debug_bounds("track-header-3")
                .expect("a header")
                .origin
                .y,
        )
    };
    let open_at = top(cx);
    click(cx, "fold-1");
    assert!(read(&shell, cx, |s| s.project.tracks[1].folded));
    assert!(!drawn(cx, "track-header-2"), "the wrapped track is hidden");
    let row_h = read(&shell, cx, |s| s.ui.tracks.row_h);
    assert_eq!(top(cx), open_at - row_h);
}

#[gpui::test]
fn track_selection_by_click_shift_and_command(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[], &[], &[], &[]]));
    let number = |cx: &mut gpui::VisualTestContext, i: usize| {
        let name: &'static str = Box::leak(format!("track-header-{i}").into_boxed_str());
        let b = cx.debug_bounds(name).expect("a header");
        b.origin + point(px(8.0), b.size.height / 2.0)
    };
    let picked = |s: &Session| s.ui.tracks.selected_tracks(&s.project);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::none()
    };
    let command = cx.update(|_, cx| Modifiers::secondary_key(cx));
    let at = number(cx, 1);
    click_at(cx, at);
    assert_eq!(read(&shell, cx, picked), [1]);
    let at = number(cx, 3);
    click_with(cx, at, shift);
    assert_eq!(read(&shell, cx, picked), [1, 2, 3]);
    let at = number(cx, 2);
    click_with(cx, at, command);
    assert_eq!(read(&shell, cx, picked), [1, 3]);
    let at = number(cx, 0);
    click_with(cx, at, command);
    assert_eq!(read(&shell, cx, picked), [0, 1, 3]);
    let at = number(cx, 0);
    click_at(cx, at);
    assert_eq!(read(&shell, cx, picked), [0]);
}

#[gpui::test]
fn a_header_dragged_down_reorders_and_its_edge_sets_the_height(cx: &mut TestAppContext) {
    let mut p = project(&[&[], &[], &[]]);
    for (i, name) in ["one", "two", "three"].iter().enumerate() {
        p.tracks[i].name = name.to_string();
    }
    let (shell, cx) = open_project(cx, p);
    let names = |s: &Session| {
        let tracks = s.project.tracks.iter();
        tracks.map(|t| t.name.clone()).collect::<Vec<_>>()
    };
    let first = cx.debug_bounds("track-header-0").expect("a header");
    let last = cx.debug_bounds("track-header-2").expect("a header");
    let from = first.origin + point(px(8.0), first.size.height / 2.0);
    let to = last.origin + point(px(8.0), last.size.height - px(6.0));
    drag(cx, from, to);
    assert_eq!(read(&shell, cx, names), ["two", "three", "one"]);
    assert_eq!(undo_steps(&shell, cx), 1);

    let edge = center(cx, "track-edge-0");
    let twice = point(edge.x, first.origin.y + first.size.height * 2.0);
    drag(cx, edge, twice);
    let height = read(&shell, cx, |s| s.project.tracks[0].height);
    assert!((height - 2.0).abs() < 0.05, "{height}");
    assert_eq!(undo_steps(&shell, cx), 2);
}

#[gpui::test]
fn the_volume_and_pan_of_a_header_are_the_tracks(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[], &[]]));
    drag_up(cx, "pan-1", 30.0);
    let pan = read(&shell, cx, |s| s.project.tracks[1].pan);
    assert!((pan - 0.3).abs() < 1e-3, "{pan}");
    let slider = cx.debug_bounds("volume-1").expect("the slider");
    let from = slider.center();
    drag(cx, from, from - point(slider.size.width / 3.0, px(0.0)));
    let db = read(&shell, cx, |s| s.project.tracks[1].volume_db);
    assert!(db < -3.0, "{db}");
    assert_eq!(read(&shell, cx, |s| s.project.tracks[0].volume_db), 0.0);
    assert_eq!(undo_steps(&shell, cx), 2);
}

#[gpui::test]
fn reverse_region_from_the_menu_tells_the_engine_to_rebuild(cx: &mut TestAppContext) {
    let mut p = prowave_app::scenes::tracks_song().project;
    let audio = p
        .tracks
        .iter()
        .position(|t| t.regions.first().is_some_and(|r| r.audio.is_some()))
        .expect("an audio track");
    p.tracks.swap(0, audio);
    let bar = p.tracks[0].regions[0].start_bar;
    let beat = p.bar_to_beats(f64::from(bar - 1.0)) + 2.0;
    let (shell, cx) = open_project(cx, p);
    let rev = read(&shell, cx, |s| s.project.song_rev);
    let at = middle(&shell, cx, beat, 0);
    cx.simulate_mouse_down(at, gpui::MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, gpui::MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    choose(cx, &["Reverse Region"]);
    assert!(read(&shell, cx, |s| {
        s.project.tracks[0].regions[0].params.reverse
    }));
    assert_ne!(read(&shell, cx, |s| s.project.song_rev), rev);
    assert_eq!(undo_steps(&shell, cx), 1);
}

#[gpui::test]
fn a_file_dropped_on_the_lanes_starts_its_region_there(cx: &mut TestAppContext) {
    // The file is read for its waveform on a thread of its own.
    cx.executor().allow_parking();
    let dir = std::env::temp_dir().join(format!("prowave-app-drop-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let wav = dir.join("take.wav");
    let ramp: Vec<f32> = (0..24_000)
        .flat_map(|i| [(i % 100) as f32 / 200.0; 2])
        .collect();
    prowave_engine::write_wav(&wav, &ramp, 48_000).expect("a file");
    let mut p = project(&[]);
    p.add_track(prowave_document::model::TrackKind::Audio);
    p.selected_track = 0;
    let (shell, cx) = open_project(cx, p);
    let position = middle(&shell, cx, 16.0, 0);
    let paths = gpui::ExternalPaths([wav].into_iter().collect());
    cx.simulate_event(FileDropEvent::Entered { position, paths });
    cx.simulate_event(FileDropEvent::Pending { position });
    cx.simulate_event(FileDropEvent::Submit { position });
    run_for(cx, 3);
    assert_eq!(bars(&shell, cx, 0).len(), 1, "{}", status(&shell, cx));
    assert_eq!(bars(&shell, cx, 0)[0].0, 5.0);
    assert_eq!(undo_steps(&shell, cx), 1);
    drop(shell);
    let _ = std::fs::remove_dir_all(dir);
}

#[gpui::test]
fn the_wheel_scrolls_and_with_a_command_zooms(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[]]));
    let position = middle(&shell, cx, 8.0, 0);
    let wheel = |cx: &mut gpui::VisualTestContext, x: f32, y: f32, modifiers| {
        cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(x), px(y))),
            modifiers,
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::default(),
        });
        cx.run_until_parked();
    };
    let view = |s: &Session| {
        let v = &s.ui.tracks;
        (v.scroll_x, v.scroll_y, v.bar_w)
    };
    let (_, _, width) = read(&shell, cx, view);
    wheel(cx, -120.0, 0.0, Modifiers::none());
    assert_eq!(read(&shell, cx, view), (120.0, 0.0, width));
    let command = cx.update(|_, cx| Modifiers::secondary_key(cx));
    wheel(cx, 0.0, 40.0, command);
    assert!(read(&shell, cx, view).2 > width);
}

#[gpui::test]
fn the_tracks_area_follows_the_metrics(cx: &mut TestAppContext) {
    let (shell, cx) = open_project(cx, project(&[&[(1.0, 2.0)]]));
    let m = cx.update(|_, cx| *cx.global::<prowave_ui_kit::Metrics>());
    let row_h = read(&shell, cx, |s| s.ui.tracks.row_h);
    let ruler = cx.debug_bounds("ruler").expect("the ruler");
    let lanes = cx.debug_bounds("lanes").expect("the lanes");
    let body = cx.debug_bounds("tracks-scroll").expect("the scrolled part");
    let header = cx.debug_bounds("track-header-0").expect("a header");
    assert_eq!(f32::from(ruler.size.height), m.ruler_h + m.marker_h);
    assert_eq!(ruler.bottom(), body.top());
    assert_eq!(ruler.left(), lanes.left(), "a beat lies under its number");
    assert_eq!(header.top(), lanes.top());
    assert_eq!(f32::from(header.size.height), row_h);
    // The column and the splitter after it.
    assert_eq!(f32::from(lanes.left() - header.left()), 240.0 + 1.0);
}

#[gpui::test]
fn an_inactive_alternative_says_what_a_click_does_and_takes_it(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        let p = &mut s.project;
        p.add_track(prowave_document::model::TrackKind::Instrument);
        p.add_midi_region(1, 1.0, 2.0).unwrap();
        assert!(p.new_alternative(1, true));
        p.tracks[1].extra.show_alternatives = true;
    });
    let name = |s: &Session| s.project.alternative_name(1);
    let before = read(&shell, cx, name);
    hover(cx, "alternative-lane-1-0");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert!(drawn(cx, "tooltip"));
    click(cx, "alternative-lane-1-0");
    assert_ne!(read(&shell, cx, name), before, "the click reaches the lane");
}
