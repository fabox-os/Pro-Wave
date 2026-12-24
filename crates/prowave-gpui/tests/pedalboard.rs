//! Pedalboard's window, driven as a user drives it.

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use prowave_document::model::Insert;
use prowave_document::project_io;
use prowave_engine::FxKind;
use prowave_fx::pedalboard::{bank_of, idx, slots, SlotSettings, MAX_SLOTS, PEDALS};
use prowave_gpui::shell::Shell;
use support::banks::*;
use support::*;

fn row(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<SlotSettings> {
    slots(&bank(shell, cx)).collect()
}

fn numbers(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<usize> {
    row(shell, cx).iter().map(|s| s.pedal).collect()
}

fn open_board(cx: &mut TestAppContext) -> (Entity<Shell>, u32, &mut VisualTestContext) {
    let (shell, cx) = open(cx);
    let key = open_face(&shell, cx, Insert::new(FxKind::Pedalboard));
    (shell, key, cx)
}

fn press(cx: &mut VisualTestContext, name: &str) {
    click(cx, name);
    cx.run_until_parked();
}

#[gpui::test]
fn the_pedalboard_window_draws_and_changes_nothing_by_looking(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_board(cx);
    for part in [
        "board",
        "add-pedal",
        "pedal-count",
        "pedal0-name",
        "pedal0-on",
        "pedal0-knob0",
        "pedal0-macro0",
        "pedal1-remove",
    ] {
        assert!(drawn(cx, &format!("fx{key}-{part}")), "{part}");
    }
    for param in 0..10 {
        assert!(drawn(cx, &format!("fx{key}-knob{param}")), "{param}");
    }
    assert!(!drawn(cx, &format!("fx{key}-pedal2-name")), "two pedals");
    assert_eq!(insert(&shell, cx), Insert::new(FxKind::Pedalboard));
}

#[gpui::test]
fn pedals_move_and_leave(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_board(cx);
    let first = numbers(&shell, cx);
    let steps = undo_steps(&shell, cx);
    press(cx, &format!("fx{key}-pedal0-right"));
    assert_eq!(numbers(&shell, cx), [first[1], first[0]]);
    press(cx, &format!("fx{key}-pedal1-left"));
    assert_eq!(numbers(&shell, cx), first);
    // The ends stay where they are.
    press(cx, &format!("fx{key}-pedal0-left"));
    press(cx, &format!("fx{key}-pedal1-right"));
    assert_eq!(numbers(&shell, cx), first);
    assert_eq!(undo_steps(&shell, cx), steps + 2);
    press(cx, &format!("fx{key}-pedal0-remove"));
    assert_eq!(numbers(&shell, cx), [first[1]]);
    assert_eq!(undo_steps(&shell, cx), steps + 3);
    cx.simulate_keystrokes(UNDO);
    cx.run_until_parked();
    assert_eq!(numbers(&shell, cx), first);
}

#[gpui::test]
fn a_footswitch_a_knob_and_a_macro_are_kept_in_the_bank(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_board(cx);
    let start = row(&shell, cx);
    let steps = undo_steps(&shell, cx);
    press(cx, &format!("fx{key}-pedal0-on"));
    assert!(!row(&shell, cx)[0].on);
    drag_up(cx, &format!("fx{key}-pedal0-knob0"), 30.0);
    cx.run_until_parked();
    let knob = row(&shell, cx)[0].knobs[0];
    assert!(knob > start[0].knobs[0], "{knob}");
    assert_eq!(knob, (knob * 10.0).round() / 10.0, "in tenths");
    assert_eq!(undo_steps(&shell, cx), steps + 2);

    press(cx, &format!("fx{key}-pedal0-macro0"));
    choose(cx, &["C"]);
    assert_eq!(row(&shell, cx)[0].macros[0], 3);
    assert_eq!(undo_steps(&shell, cx), steps + 3);

    // The window's own Undo steps back through the bank.
    press(cx, &format!("fx{key}-undo"));
    assert_eq!(row(&shell, cx)[0].macros[0], 0);
}

#[gpui::test]
fn a_pedal_is_swapped_and_added_from_the_list_of_all_pedals(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_board(cx);
    press(cx, &format!("fx{key}-pedal0-on"));
    press(cx, &format!("fx{key}-pedal0-name"));
    choose(cx, &[PEDALS[0].name]);
    let now = row(&shell, cx);
    assert_eq!(
        (now[0].pedal, now[0].on),
        (1, false),
        "the footswitch stays"
    );
    assert_eq!(now[0].knobs, PEDALS[0].defaults);
    press(cx, &format!("fx{key}-add-pedal"));
    choose(cx, &[PEDALS[1].name]);
    assert_eq!(numbers(&shell, cx).last(), Some(&2));
    assert!(drawn(cx, &format!("fx{key}-pedal2-name")));
}

#[gpui::test]
fn a_full_row_takes_no_more_and_an_empty_slot_has_no_knobs(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let mut full = vec![SlotSettings::new(1); MAX_SLOTS];
    full[0] = SlotSettings::EMPTY;
    let key = open_face(&shell, cx, with_bank(FxKind::Pedalboard, &bank_of(&full)));
    assert!(drawn(cx, &format!("fx{key}-pedal0-on")));
    assert!(!drawn(cx, &format!("fx{key}-pedal0-knob0")), "empty");
    press(cx, &format!("fx{key}-add-pedal"));
    assert_eq!(row(&shell, cx).len(), MAX_SLOTS);
    let host = shell.read_with(cx, |shell, _| shell.menu_host().clone());
    assert!(
        host.read_with(cx, |h, _| h.menu().is_none()),
        "it is greyed"
    );
}

#[gpui::test]
fn the_macro_knobs_move_their_settings_and_the_row_is_saved(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_board(cx);
    drag_up(cx, &format!("fx{key}-knob{}", idx::MACRO_A + 1), 40.0);
    assert!(param(&shell, cx, idx::MACRO_A + 1) > 5.0);
    press(cx, &format!("fx{key}-pedal0-right"));
    let kept = read(&shell, cx, |s| s.project.tracks[0].inserts.clone());
    let back = read(&shell, cx, |s| {
        let (doc, _) = project_io::to_doc(&s.project);
        let waker = prowave_document::waker::Waker::default();
        let (back, _) = project_io::from_doc(&doc, std::path::Path::new("."), &waker);
        back.tracks[0].inserts.clone()
    });
    assert_eq!(back, kept);
}

#[gpui::test]
fn a_hostile_row_draws_and_takes_no_harm(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let wild = [
        f32::MAX,
        -1.0,
        1e30,
        -1e30,
        99.0,
        3.0,
        200.0,
        -7.0,
        9.0,
        1e9,
        5.0,
    ];
    let key = open_face(&shell, cx, with_bank(FxKind::Pedalboard, &wild));
    press(cx, &format!("fx{key}-pedal0-on"));
    press(cx, &format!("fx{key}-pedal0-right"));
    assert!(row(&shell, cx).iter().all(|s| s.pedal <= PEDALS.len()));
}
