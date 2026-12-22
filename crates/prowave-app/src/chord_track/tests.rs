use super::*;
use crate::ui_test::Harness;
use egui::{Event, Key, Modifiers, PointerButton, Pos2};

/// The track alone: a bar is 80 points from x = 300.
fn frame(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let header = Rect::from_min_size(Pos2::ZERO, vec2(300.0, HEIGHT));
    let lane = Rect::from_min_size(pos2(300.0, 0.0), vec2(700.0, HEIGHT));
    let x_of = |b: f64| 300.0 + b as f32 * 20.0;
    let beat_of = |x: f32| f64::from((x - 300.0) / 20.0).max(0.0);
    show(ui, p, s, header, lane, x_of, beat_of, &|b: f64| b.round());
}

fn key(key: Key) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]
}

#[test]
fn chords_are_added_moved_resized_and_deleted_with_the_pointer() {
    let (mut p, mut s) = (Project::empty(), UiState::new());
    p.key = "Gmaj";
    let mut h = Harness::new(1000.0, 200.0);
    h.settle(|ui| frame(ui, &mut p, &mut s));

    // A double-click in the second bar: the key's chord, for that bar.
    let at = pos2(410.0, 12.0);
    h.click(at, |ui| frame(ui, &mut p, &mut s));
    h.click(at, |ui| frame(ui, &mut p, &mut s));
    assert_eq!(p.chords.len(), 1);
    assert_eq!((p.chords[0].beat, p.chords[0].len), (4.0, 4.0));
    assert_eq!(p.chords[0].name(false), "G");
    assert_eq!(s.chords.editing, Some(0), "its editor opens");
    s.chords.editing = None;
    h.settle(|ui| frame(ui, &mut p, &mut s));

    // Drag its middle two beats to the right.
    h.drag(
        &[pos2(420.0, 12.0), pos2(440.0, 12.0), pos2(460.0, 12.0)],
        PointerButton::Primary,
        |ui| frame(ui, &mut p, &mut s),
    );
    assert_eq!(p.chords[0].beat, 6.0);
    // Drag its right edge out by a bar.
    h.settle(|ui| frame(ui, &mut p, &mut s));
    h.drag(
        &[pos2(498.0, 12.0), pos2(530.0, 12.0), pos2(580.0, 12.0)],
        PointerButton::Primary,
        |ui| frame(ui, &mut p, &mut s),
    );
    assert_eq!((p.chords[0].beat, p.chords[0].len), (6.0, 8.0));

    h.settle(|ui| frame(ui, &mut p, &mut s));
    h.click(pos2(470.0, 12.0), |ui| frame(ui, &mut p, &mut s));
    assert_eq!(s.chords.selected, Some(0));
    h.frame(key(Key::Delete), |ui| frame(ui, &mut p, &mut s));
    assert!(p.chords.is_empty());
}

#[test]
fn the_plus_button_adds_a_chord_at_the_playheads_bar() {
    let (mut p, mut s) = (Project::empty(), UiState::new());
    p.position_beats = 9.0;
    let mut h = Harness::new(1000.0, 200.0);
    h.settle(|ui| frame(ui, &mut p, &mut s));
    h.click(pos2(282.0, 12.0), |ui| frame(ui, &mut p, &mut s));
    assert_eq!(p.chords.len(), 1);
    assert_eq!(p.chords[0].beat, 8.0);
}
