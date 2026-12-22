//! The Score tried with a fed pointer: selecting a note and dragging its length.
use super::*;
use crate::model::{Note, Project, Region, Track, TrackKind};
use crate::ui_test::Harness;
use crate::UiState;
use egui::{pos2, vec2, PointerButton, Pos2, Rect, Ui};

fn project() -> Project {
    let mut p = Project::empty();
    p.key = "Cmaj";
    let mut track = Track::new("Keys", TrackKind::Instrument);
    track.regions.push(Region {
        name: "r".into(),
        start_bar: 1.0,
        len_bars: 2.0,
        notes: vec![Note {
            start: 1.0,
            len: 1.0,
            pitch: 72,
            vel: 90,
            ..Note::default()
        }],
        controls: Vec::new(),
        folder: None,
        audio: None,
        params: Default::default(),
        generated: None,
        aria: None,
        ..Default::default()
    });
    p.tracks = vec![track];
    p
}

#[test]
fn a_selected_notes_length_is_dragged_and_the_note_deleted() {
    let (mut p, mut s) = (project(), UiState::new());
    let body = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 320.0));
    let mut h = Harness::new(body.width(), body.height());
    macro_rules! ui {
        () => {
            |ui: &mut Ui| show(ui, &mut p, &mut s, 0, 0, body)
        };
    }
    h.settle(ui!());
    let x = |beat: f32| CLEF_W + 14.0 + 30.0 + BAR_GAP + beat * 56.0;
    // C5 is step 42, five half spaces above the bottom line of the treble staff (step 37).
    let y = STRIP_H + 40.0 + 4.0 * SPACE - 5.0 * HALF;
    let head = pos2(x(1.0), y);
    h.click(head, ui!());
    assert_eq!(s.score.selected, Some(((0, 0), 0)));
    assert_eq!(p.tracks[0].regions[0].notes.len(), 1, "no note added");
    h.settle(ui!());
    let end = pos2(x(2.0), y + 7.5);
    h.drag(&[end, pos2(x(3.6), y + 7.5)], PointerButton::Primary, ui!());
    assert_eq!(p.tracks[0].regions[0].notes[0].len, 2.5);
    let delete = egui::Event::Key {
        key: egui::Key::Delete,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    h.move_to(pos2(400.0, 100.0), ui!());
    h.frame(vec![delete], ui!());
    assert!(p.tracks[0].regions[0].notes.is_empty());
}
