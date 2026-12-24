//! The Smart Controls pane in a test window: the egui app's tests of it, under their names.

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use prowave_document::model::{Insert, Project};
use prowave_document::smart_layout;
use prowave_document::smart_targets::Target;
use prowave_engine::FxKind;
use prowave_gpui::shell::Shell;
use prowave_studio::editor_pane::{self, Pane};
use prowave_studio::smart_targets::Scope;
use support::*;

fn project<T>(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    look: impl Fn(&Project) -> T,
) -> T {
    read(shell, cx, |s| look(&s.project))
}

fn learning(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    read(shell, cx, |s| s.ui.smart.learn.is_some())
}

/// The demo with the pane showing for its first track.
fn smart(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        s.project.selected_track = 0;
        editor_pane::toggle(&mut s.ui, Pane::SmartControls);
    });
    (shell, cx)
}

#[gpui::test]
fn the_entry_and_its_key_show_and_hide_the_pane(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    assert!(!drawn(cx, "smart-knob-0"));
    key(cx, "b");
    assert!(drawn(cx, "smart-knob-0") && drawn(cx, "smart-knob-7"));
    key(cx, "b");
    assert!(!drawn(cx, "smart-knob-0"));
    click(cx, "menubar:View");
    click(cx, "menu:0:Show Smart Controls");
    assert!(drawn(cx, "smart-knob-0"));
    click(cx, "smart-close");
    assert!(!drawn(cx, "smart-knob-0"));
}

/// Dragging the last knob up raises the selected track's fader.
#[gpui::test]
fn dragging_a_knob_moves_the_track(cx: &mut TestAppContext) {
    let (shell, cx) = smart(cx);
    change(&shell, cx, |s| s.project.tracks[0].volume_db = -20.0);
    let before = undo_steps(&shell, cx);
    drag_up(cx, "smart-knob-7", 60.0);
    let level = project(&shell, cx, |p| p.tracks[0].volume_db);
    assert!(level > -8.0, "{level}");
    assert!(read(&shell, cx, |s| s.ui.smart.drag.is_none()));
    assert_eq!(undo_steps(&shell, cx), before + 1);
    // Master: the last knob is the Stereo Out's fader.
    click(cx, "smart-master");
    let master = project(&shell, cx, |p| p.master_vol);
    drag_up(cx, "smart-knob-7", -60.0);
    assert!(project(&shell, cx, |p| p.master_vol) < master);
}

/// A project whose first track has a reverb, with knob 3 of the mapping view chosen.
fn mapping(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = smart(cx);
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts = vec![Insert::new(FxKind::Reverb)];
    });
    click(cx, "smart-mapping");
    click(cx, "smart-cell-2");
    (shell, cx)
}

#[gpui::test]
fn learn_maps_the_next_control_moved_to_the_knob(cx: &mut TestAppContext) {
    let (shell, cx) = mapping(cx);
    click(cx, "smart-learn");
    assert!(learning(&shell, cx), "nothing moved yet");
    // The user turns a control in the effect's window.
    let info = FxKind::Reverb.params()[1];
    change(&shell, cx, |s| {
        let value = &mut s.project.tracks[0].inserts[0].params[1];
        *value = if *value > info.min {
            info.min
        } else {
            info.max
        };
    });
    assert!(!learning(&shell, cx));
    let want = Target::Fx {
        slot: 0,
        kind: FxKind::Reverb,
        param: 1,
    };
    let layout = project(&shell, cx, |p| {
        smart_layout::custom(p, Scope::Track(0)).cloned()
    })
    .expect("an edited mapping");
    assert!(layout.knobs[2].maps.iter().any(|m| m.target == want));
    assert!(!status(&shell, cx).is_empty());
}

#[gpui::test]
fn choosing_another_knob_stops_learning(cx: &mut TestAppContext) {
    let (shell, cx) = mapping(cx);
    click(cx, "smart-learn");
    assert!(learning(&shell, cx));
    click(cx, "smart-cell-1");
    assert!(!learning(&shell, cx));
}

#[gpui::test]
fn the_mapping_view_draws_and_keeps_the_automatic_mapping_until_edited(cx: &mut TestAppContext) {
    let (shell, cx) = smart(cx);
    click(cx, "smart-mapping");
    click(cx, "smart-cell-7");
    assert!(drawn(cx, "knob-name-box") && drawn(cx, "smart-learn"));
    assert!(project(&shell, cx, |p| p.tracks[0].smart.is_none()));
    // An edit makes the mapping the track's own; Automatic takes it back.
    click(cx, "smart-invert-0");
    assert!(project(&shell, cx, |p| p.tracks[0].smart.is_some()));
    click(cx, "smart-automatic");
    assert!(project(&shell, cx, |p| p.tracks[0].smart.is_none()));
}
