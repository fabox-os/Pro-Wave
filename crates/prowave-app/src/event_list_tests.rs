//! Tests of the Event list.
use super::*;

#[test]
fn a_value_is_dragged_and_an_event_deleted_in_the_list() {
    use crate::ui_test::Harness;
    use egui::PointerButton;
    let mut p = Project::demo();
    let mut s = UiState::new();
    s.tracks.selected = Some((0, 0));
    let mut h = Harness::new(WIDTH, 600.0);
    macro_rules! ui {
        () => {
            |ui: &mut Ui| show(ui, &mut p, &mut s)
        };
    }
    h.settle(ui!());
    let first = events(&p, &s)[0].at.1;
    let Source::Note(k) = first else {
        panic!("the demo's first row is a note");
    };
    let vel = p.tracks[0].regions[0].notes[k].vel;
    let count = p.tracks[0].regions[0].notes.len();
    // The rows start under the tabs, toolbar, filters, header and column titles.
    let row = 26.0 + 28.0 + 52.0 + 26.0 + 20.0 + ROW_H / 2.0;
    let from = pos2(232.0, row);
    h.drag(
        &[from, from + vec2(0.0, 40.0)],
        PointerButton::Primary,
        ui!(),
    );
    assert_eq!(p.tracks[0].regions[0].notes[k].vel, vel - 10);
    let delete = egui::Event::Key {
        key: egui::Key::Delete,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    h.move_to(from, ui!());
    h.frame(vec![delete], ui!());
    assert_eq!(p.tracks[0].regions[0].notes.len(), count - 1);
}

#[test]
fn positions_count_bars_beats_divisions_and_ticks_from_one() {
    assert_eq!(position_parts(0.0, 4.0), ([1, 1, 1], 1));
    // Bar 29, beat 2, division 3, 10 ticks in: Logic shows "29 2 3 11".
    let beats = 28.0 * 4.0 + 1.0 + 0.5 + 10.0 / 960.0;
    assert_eq!(position_parts(beats, 4.0), ([29, 2, 3], 11));
}

#[test]
fn lengths_count_from_zero() {
    assert_eq!(length_parts(0.0, 4.0), [0, 0, 0, 0]);
    // Two divisions and 214 ticks, as in "0 0 2 214".
    let len = (2.0 * 240.0 + 214.0) / 960.0;
    assert_eq!(length_parts(len, 4.0), [0, 0, 2, 214]);
    assert_eq!(length_parts(4.0 + 1.0, 4.0), [1, 1, 0, 0]);
}

#[test]
fn notes_are_named_like_logic() {
    assert_eq!(note_name(60), "C3");
    assert_eq!(note_name(63), "D#3");
    assert_eq!(note_name(0), "C-2");
}

#[test]
fn the_line_sits_between_played_and_coming_notes() {
    let ev = |beats| Event {
        at: ((0, 0), Source::Note(0)),
        chan: 0,
        art: 0,
        beats,
        dim: false,
        control: false,
        value: 0,
        text: String::new(),
        pitch: 60,
        vel: 100,
        len: 1.0,
    };
    let events = [ev(0.0), ev(1.0), ev(1.0), ev(2.0)];
    assert_eq!(playhead_row(&events, -0.5), 0);
    assert_eq!(playhead_row(&events, 0.0), 1);
    assert_eq!(playhead_row(&events, 1.0), 3);
    assert_eq!(playhead_row(&events, 9.0), 4);
}

#[test]
fn the_list_pages_along_with_the_line() {
    // In view: stays.
    assert_eq!(followed_scroll(100.0, 200.0, 400.0, 1000.0), 100.0);
    // Past the bottom: the line goes back near the top.
    assert_eq!(followed_scroll(100.0, 480.0, 400.0, 1000.0), 420.0);
    // Above the view (after a loop): follows up.
    assert!((followed_scroll(500.0, 100.0, 400.0, 1000.0) - 40.0).abs() < 1e-3);
    // Never past the end.
    assert_eq!(followed_scroll(0.0, 2000.0, 400.0, 600.0), 600.0);
}

#[test]
fn faster_notes_move_the_line_faster() {
    let ev = |beats| Event {
        at: ((0, 0), Source::Note(0)),
        chan: 0,
        art: 0,
        beats,
        dim: false,
        control: false,
        value: 0,
        text: String::new(),
        pitch: 60,
        vel: 100,
        len: 0.25,
    };
    let fast: Vec<Event> = (0..32).map(|i| ev(i as f64 * 0.25)).collect();
    let slow: Vec<Event> = (0..32).map(|i| ev(i as f64 * 1.0)).collect();
    assert!(playhead_row(&fast, 2.0) > playhead_row(&slow, 2.0));
}

#[test]
fn a_sysex_message_is_one_row_and_a_bend_keeps_its_14_bits() {
    use crate::model::{Control, CHANNEL_PRESSURE, PITCH_BEND, SYSEX_BYTE};
    let mut p = Project::demo();
    let controls = &mut p.tracks[0].regions[0].controls;
    controls.clear();
    controls.push(Control {
        start: 1.0,
        num: PITCH_BEND,
        val: 12345,
        chan: 0,
    });
    controls.push(Control {
        start: 2.0,
        num: CHANNEL_PRESSURE,
        val: 90,
        chan: 0,
    });
    for b in [0xf0u16, 0x41, 0xf7] {
        controls.push(Control {
            start: 3.0,
            num: SYSEX_BYTE,
            val: b,
            chan: 0,
        });
    }
    let mut s = UiState::new();
    s.tracks.selected = Some((0, 0));
    let ev = events(&p, &s);
    let sysex: Vec<&Event> = ev.iter().filter(|e| e.pitch == SYSEX_BYTE).collect();
    assert_eq!(sysex.len(), 1, "three bytes, one row");
    assert_eq!(sysex[0].text, "F0 41 F7");
    assert_eq!(sysex[0].value, 3, "its number of bytes");
    let bend = ev.iter().find(|e| e.pitch == PITCH_BEND).expect("the bend");
    assert_eq!(bend.value, 12345, "all 14 bits");
    let pressure = ev
        .iter()
        .find(|e| e.pitch == CHANNEL_PRESSURE)
        .expect("the pressure");
    assert_eq!(pressure.value, 90);
}

fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// The middle of row `i`.
fn row_y(i: usize) -> f32 {
    26.0 + 28.0 + 52.0 + 26.0 + 20.0 + ROW_H * (i as f32 + 0.5)
}

#[test]
fn keys_select_copy_paste_and_delete_events() {
    use crate::ui_test::Harness;
    let mut p = Project::demo();
    let mut s = UiState::new();
    s.tracks.selected = Some((0, 0));
    let mut h = Harness::new(WIDTH, 600.0);
    macro_rules! ui {
        () => {
            |ui: &mut Ui| show(ui, &mut p, &mut s)
        };
    }
    h.settle(ui!());
    h.move_to(pos2(120.0, row_y(1)), ui!());
    let count = p.tracks[0].regions[0].notes.len();
    let all = events(&p, &s).iter().filter(|e| !e.dim).count();
    h.modifiers = egui::Modifiers::COMMAND;
    h.frame(vec![key(egui::Key::A, egui::Modifiers::COMMAND)], ui!());
    assert_eq!(s.lists.selected.len(), all);
    h.frame(vec![egui::Event::Copy], ui!());
    assert_eq!(s.lists.clipboard.len(), all);
    h.modifiers = egui::Modifiers::NONE;
    p.position_beats = p.region_start_beats(&p.tracks[0].regions[0]) + 4.0;
    h.frame(vec![egui::Event::Paste("Pro Wave".into())], ui!());
    assert_eq!(p.tracks[0].regions[0].notes.len(), count * 2);
    assert_eq!(s.lists.selected.len(), all, "what was pasted is selected");
    h.frame(vec![key(egui::Key::Delete, egui::Modifiers::NONE)], ui!());
    assert_eq!(p.tracks[0].regions[0].notes.len(), count);
    assert!(s.lists.selected.is_empty());
}

#[test]
fn a_double_click_types_a_value_and_every_tab_draws() {
    use crate::ui_test::Harness;
    let mut p = Project::demo();
    let mut s = UiState::new();
    s.tracks.selected = Some((0, 0));
    let mut h = Harness::new(WIDTH, 600.0);
    macro_rules! ui {
        () => {
            |ui: &mut Ui| show(ui, &mut p, &mut s)
        };
    }
    h.settle(ui!());
    let Source::Note(k) = events(&p, &s)[0].at.1 else {
        panic!("the demo's first row is a note");
    };
    let value_cell = pos2(232.0, row_y(0));
    h.click(value_cell, ui!());
    h.click(value_cell, ui!());
    assert!(s.lists.typing.is_some(), "the second click opens the field");
    h.settle(ui!());
    // The field starts with the value: replace it.
    h.modifiers = egui::Modifiers::COMMAND;
    h.frame(vec![key(egui::Key::A, egui::Modifiers::COMMAND)], ui!());
    h.modifiers = egui::Modifiers::NONE;
    h.frame(vec![egui::Event::Text("33".into())], ui!());
    h.frame(vec![key(egui::Key::Enter, egui::Modifiers::NONE)], ui!());
    assert_eq!(p.tracks[0].regions[0].notes[k].vel, 33);
    assert!(s.lists.typing.is_none());

    for (i, tab) in [ListTab::Markers, ListTab::Tempo, ListTab::Signature]
        .into_iter()
        .enumerate()
    {
        h.click(pos2(WIDTH / 4.0 * (i as f32 + 1.5), 13.0), ui!());
        assert_eq!(s.lists.tab, tab);
        h.settle(ui!());
    }
    s.lists.tab = ListTab::Events;
    (s.lists.time_positions, s.lists.end_positions) = (true, true);
    h.settle(ui!());
}
