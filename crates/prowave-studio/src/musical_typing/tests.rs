
use super::*;

fn typing() -> MusicalTyping {
    let mut t = MusicalTyping::new();
    t.open = true;
    t
}

fn on(pitch: u8, vel: u8) -> LiveNote {
    LiveNote::On { pitch, vel }
}

#[test]
fn the_home_row_plays_the_white_keys_and_the_row_above_the_black_ones() {
    let semis: Vec<u8> = [
        Key::A,
        Key::S,
        Key::D,
        Key::F,
        Key::G,
        Key::H,
        Key::J,
        Key::K,
        Key::L,
        Key::Semicolon,
        Key::Quote,
    ]
    .into_iter()
    .filter_map(action_of)
    .map(|a| if let Action::Note(s) = a { s } else { 255 })
    .collect();
    // C D E F G A B C D E F: the white keys.
    assert_eq!(semis, vec![0, 2, 4, 5, 7, 9, 11, 12, 14, 16, 17]);
    let blacks: Vec<u8> = [Key::W, Key::E, Key::T, Key::Y, Key::U, Key::O, Key::P]
        .into_iter()
        .filter_map(action_of)
        .map(|a| if let Action::Note(s) = a { s } else { 255 })
        .collect();
    assert_eq!(blacks, vec![1, 3, 6, 8, 10, 13, 15]);
    // Every note key is a different semitone and nothing else is.
    let mut all: Vec<u8> = NOTE_KEYS.iter().map(|(_, s)| *s).collect();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 18);
    assert_eq!(action_of(Key::Q), None);
    assert_eq!(action_of(Key::Space), None, "Space stays the transport's");
    assert_eq!(action_of(Key::Z), Some(Action::OctaveDown));
    assert_eq!(action_of(Key::Tab), Some(Action::Sustain));
}

#[test]
fn a_key_plays_a_note_at_the_octave_and_velocity_and_ends_it_when_it_comes_up() {
    let mut t = typing();
    t.press(Source::Key(Key::A), Action::Note(0));
    // Octave 3 is middle C (60); the default velocity is 93.
    assert_eq!(t.take(), vec![on(60, 93)]);
    t.press(Source::Key(Key::J), Action::Note(11));
    assert_eq!(t.take(), vec![on(71, 93)]);
    t.release(Source::Key(Key::A));
    assert_eq!(t.take(), vec![LiveNote::Off { pitch: 60 }]);
    // A key held down does not start again, and one that was never down ends nothing.
    t.press(Source::Key(Key::J), Action::Note(11));
    t.release(Source::Key(Key::Q));
    assert!(t.take().is_empty());
}

#[test]
fn the_octave_keys_move_the_keyboard_and_a_held_note_ends_on_the_note_it_started() {
    let mut t = typing();
    t.press(Source::Key(Key::A), Action::Note(0));
    t.take();
    t.press(Source::Key(Key::X), Action::OctaveUp);
    t.release(Source::Key(Key::X));
    assert_eq!(t.octave(), 4);
    t.release(Source::Key(Key::A));
    assert_eq!(
        t.take(),
        vec![LiveNote::Off { pitch: 60 }],
        "the note that started is the one that ends"
    );
    t.press(Source::Key(Key::A), Action::Note(0));
    assert_eq!(t.take(), vec![on(72, 93)]);
    for _ in 0..20 {
        t.press(Source::Key(Key::X), Action::OctaveUp);
        t.release(Source::Key(Key::X));
    }
    assert_eq!(t.octave(), MAX_OCTAVE);
    for _ in 0..20 {
        t.press(Source::Key(Key::Z), Action::OctaveDown);
        t.release(Source::Key(Key::Z));
    }
    assert_eq!(t.octave(), MIN_OCTAVE);
    // At the top a key past note 127 plays nothing; at the bottom note 0 is the first.
    t.release(Source::Key(Key::A));
    t.take();
    t.press(Source::Key(Key::A), Action::Note(0));
    assert_eq!(t.take(), vec![on(0, 93)]);
    for _ in 0..20 {
        t.press(Source::Key(Key::X), Action::OctaveUp);
        t.release(Source::Key(Key::X));
    }
    t.take();
    t.press(Source::Key(Key::Quote), Action::Note(17));
    assert_eq!(
        t.take(),
        vec![on(125, 93)],
        "C7 and 17 semitones is still note 125"
    );
    assert_eq!(octave_name(3), "C3");
    assert_eq!(octave_name(-2), "C-2");
}

#[test]
fn the_velocity_keys_step_within_one_to_127() {
    let mut t = typing();
    for _ in 0..30 {
        t.press(Source::Key(Key::V), Action::VelocityUp);
        t.release(Source::Key(Key::V));
    }
    assert_eq!(t.velocity(), 127);
    for _ in 0..30 {
        t.press(Source::Key(Key::C), Action::VelocityDown);
        t.release(Source::Key(Key::C));
    }
    assert_eq!(t.velocity(), 1);
    t.press(Source::Key(Key::V), Action::VelocityUp);
    assert_eq!(t.velocity(), 9);
    t.release(Source::Key(Key::V));
    t.press(Source::Key(Key::A), Action::Note(0));
    assert_eq!(t.take(), vec![on(60, 9)]);
}

#[test]
fn sustain_holds_released_notes_until_it_is_let_go_and_a_note_struck_again_starts_afresh() {
    let mut t = typing();
    t.press(Source::Key(Key::Tab), Action::Sustain);
    assert!(t.sustaining());
    t.press(Source::Key(Key::A), Action::Note(0));
    t.press(Source::Key(Key::S), Action::Note(2));
    t.release(Source::Key(Key::A));
    t.release(Source::Key(Key::S));
    assert_eq!(
        t.take(),
        vec![on(60, 93), on(62, 93)],
        "no note ended: the pedal is down"
    );
    // The held note is struck again: it ends and starts.
    t.press(Source::Key(Key::A), Action::Note(0));
    assert_eq!(t.take(), vec![LiveNote::Off { pitch: 60 }, on(60, 93)]);
    t.release(Source::Key(Key::A));
    assert!(t.take().is_empty());
    t.release(Source::Key(Key::Tab));
    let mut ended: Vec<u8> = t
        .take()
        .into_iter()
        .filter_map(|n| {
            if let LiveNote::Off { pitch } = n {
                Some(pitch)
            } else {
                None
            }
        })
        .collect();
    ended.sort_unstable();
    assert_eq!(ended, vec![60, 62]);
    assert!(!t.sustaining());
    // A note held when the pedal comes up is not cut.
    t.press(Source::Key(Key::Tab), Action::Sustain);
    t.press(Source::Key(Key::D), Action::Note(4));
    t.take();
    t.release(Source::Key(Key::Tab));
    assert!(t.take().is_empty(), "the key is still down");
    t.release(Source::Key(Key::D));
    assert_eq!(t.take(), vec![LiveNote::Off { pitch: 64 }]);
}

#[test]
fn pitch_bend_springs_back_and_both_keys_are_the_centre_and_modulation_sets_its_steps() {
    let mut t = typing();
    t.press(Source::Key(Key::Num2), Action::BendUp);
    assert_eq!(t.take(), vec![LiveNote::Bend { val: 16383 }]);
    t.press(Source::Key(Key::Num1), Action::BendDown);
    assert_eq!(t.take(), vec![LiveNote::Bend { val: 8192 }]);
    t.release(Source::Key(Key::Num2));
    assert_eq!(t.take(), vec![LiveNote::Bend { val: 1 }]);
    t.release(Source::Key(Key::Num1));
    assert_eq!(t.take(), vec![LiveNote::Bend { val: 8192 }]);
    assert_eq!(t.bend(), 8192);
    let mut got = Vec::new();
    for (key, step) in [(Key::Num4, 1), (Key::Num8, 5), (Key::Num3, 0)] {
        t.press(Source::Key(key), Action::Modulation(step));
        t.release(Source::Key(key));
        got.extend(t.take());
    }
    assert_eq!(
        got,
        vec![
            LiveNote::Modulation { val: 25 },
            LiveNote::Modulation { val: 127 },
            LiveNote::Modulation { val: 0 }
        ]
    );
}

#[test]
fn the_mouse_plays_the_same_actions_and_key_and_mouse_on_one_note_keep_it_sounding() {
    let mut t = typing();
    t.press(Source::Mouse(Action::Note(0)), Action::Note(0));
    t.press(Source::Key(Key::A), Action::Note(0));
    assert_eq!(t.take(), vec![on(60, 93), on(60, 93)]);
    t.release(Source::Mouse(Action::Note(0)));
    assert!(t.take().is_empty(), "the key still holds it");
    t.release(Source::Key(Key::A));
    assert_eq!(t.take(), vec![LiveNote::Off { pitch: 60 }]);
}

#[test]
fn releasing_everything_ends_every_note_the_bend_and_the_pedal() {
    let mut t = typing();
    t.press(Source::Key(Key::Tab), Action::Sustain);
    t.press(Source::Key(Key::A), Action::Note(0));
    t.press(Source::Key(Key::S), Action::Note(2));
    t.release(Source::Key(Key::A));
    t.press(Source::Key(Key::Num2), Action::BendUp);
    t.take();
    t.release_all();
    let out = t.take();
    assert!(
        out.contains(&LiveNote::Off { pitch: 60 }) && out.contains(&LiveNote::Off { pitch: 62 }),
        "{out:?}"
    );
    assert!(out.contains(&LiveNote::Bend { val: 8192 }));
    assert!(!t.sustaining());
    assert_eq!(t.bend(), 8192);
    assert!(!t.is_down(Action::Note(2)));
}

#[test]
fn a_drum_kit_moves_the_keyboard_to_its_pads_once() {
    let mut t = MusicalTyping::new();
    assert_eq!(t.octave(), 3);
    t.follow_track(Some(0), false);
    assert_eq!(t.octave(), 3, "a synth keeps C3");
    t.follow_track(Some(1), true);
    assert_eq!(t.octave(), 1, "a drum kit plays from C1");
    t.press(Source::Key(Key::X), Action::OctaveUp);
    t.follow_track(Some(1), true);
    assert_eq!(t.octave(), 2, "the user's choice is kept on the same track");
}
