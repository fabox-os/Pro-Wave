use super::*;
use crate::model::TrackKind;
use crate::ui_test::Harness;
use egui::{Event, Key, Modifiers, PointerButton, Pos2};

/// The track alone: a bar is 20 points from x = 300.
fn frame(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let header = Rect::from_min_size(Pos2::ZERO, vec2(300.0, HEIGHT));
    let lane = Rect::from_min_size(pos2(300.0, 0.0), vec2(700.0, HEIGHT));
    let x_of = |b: f64| 300.0 + b as f32 * 20.0;
    let bar_of = |x: f32| f64::from((x - 300.0) / 20.0).max(0.0);
    show(ui, p, s, header, lane, x_of, bar_of);
}

#[test]
fn sections_are_added_dragged_resized_and_deleted_with_the_pointer() {
    let (mut p, mut s) = (Project::empty(), UiState::new());
    p.tracks.clear();
    p.add_track(TrackKind::Instrument);
    let mut h = Harness::new(1000.0, 200.0);
    h.settle(|ui| frame(ui, &mut p, &mut s));
    // "+" twice: an intro and a verse of eight bars.
    for _ in 0..2 {
        h.click(pos2(282.0, 12.0), |ui| frame(ui, &mut p, &mut s));
    }
    assert_eq!(
        names_of(&p),
        format!("{}@0 {}@8 ", tr("Intro"), tr("Verse"))
    );
    h.settle(|ui| frame(ui, &mut p, &mut s));
    // Drag the intro onto the middle of the verse: they change places.
    h.drag(
        &[pos2(380.0, 12.0), pos2(440.0, 12.0), pos2(540.0, 12.0)],
        PointerButton::Primary,
        |ui| frame(ui, &mut p, &mut s),
    );
    assert_eq!(
        names_of(&p),
        format!("{}@0 {}@8 ", tr("Verse"), tr("Intro"))
    );
    assert_eq!(s.arrangement.selected, Some(1), "the dragged one");
    // Drag the right edge of the last one in by four bars.
    h.settle(|ui| frame(ui, &mut p, &mut s));
    h.drag(
        &[pos2(618.0, 12.0), pos2(580.0, 12.0), pos2(540.0, 12.0)],
        PointerButton::Primary,
        |ui| frame(ui, &mut p, &mut s),
    );
    assert_eq!(p.arrangement[1].len_bars, 4);
    // Delete empties the selected section first, then removes it.
    p.add_midi_region(0, 1.0, 2.0).unwrap();
    h.settle(|ui| frame(ui, &mut p, &mut s));
    h.click(pos2(340.0, 12.0), |ui| frame(ui, &mut p, &mut s));
    let delete = || {
        vec![Event::Key {
            key: Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    };
    h.frame(delete(), |ui| frame(ui, &mut p, &mut s));
    assert!(p.tracks[0].regions.is_empty());
    assert_eq!(p.arrangement.len(), 2);
    h.frame(delete(), |ui| frame(ui, &mut p, &mut s));
    assert_eq!(names_of(&p), format!("{}@0 ", tr("Intro")));
}

fn names_of(p: &Project) -> String {
    p.arrangement
        .iter()
        .map(|s| format!("{}@{} ", s.name, s.start_bar))
        .collect()
}
