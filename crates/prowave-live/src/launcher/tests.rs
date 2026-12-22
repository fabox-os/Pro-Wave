use super::*;

/// 100 frames a beat.
const FRAME: f64 = 0.01;

/// Runs the launcher from beat `from` to `to`, with what it played and at which beat.
fn run(l: &mut Launcher, from: f64, to: f64) -> Vec<(f64, Event)> {
    let mut out = Vec::new();
    let frames = ((to - from) / FRAME).round() as usize;
    for i in 0..frames {
        let beat = from + i as f64 * FRAME;
        l.tick(beat, FRAME, &mut |e| out.push((beat, e)));
    }
    out
}

fn midi(beats: f64, looping: bool, notes: &[(f64, f64, u8)]) -> Box<Clip> {
    let notes: Vec<Note> = notes
        .iter()
        .map(|&(start, len, pitch)| Note {
            start,
            len,
            pitch,
            vel: 90,
        })
        .collect();
    Box::new(Clip::new(Content::Midi(notes.into()), beats, looping))
}

fn ons(events: &[(f64, Event)]) -> Vec<(f64, u8)> {
    events
        .iter()
        .filter_map(|(beat, e)| match e {
            Event::NoteOn { pitch, .. } => Some(((beat * 100.0).round() / 100.0, *pitch)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_loop_starts_on_its_beat_and_repeats_until_stopped() {
    let mut l = Launcher::new(4);
    l.apply(Command::Launch {
        row: 1,
        at: 4.0,
        clip: midi(2.0, true, &[(0.0, 0.5, 60), (1.0, 0.5, 62), (5.0, 1.0, 99)]),
    });
    assert!(!l.owns(1), "the regions play until the loop starts");
    let events = run(&mut l, 0.0, 9.0);
    assert!(l.owns(1));
    assert_eq!(
        ons(&events),
        [(4.0, 60), (5.0, 62), (6.0, 60), (7.0, 62), (8.0, 60)]
    );
    l.apply(Command::Stop { row: 1, at: 10.0 });
    let events = run(&mut l, 9.0, 14.0);
    assert_eq!(ons(&events), [(9.0, 62)], "nothing from the stop on");
    assert!(
        events.contains(&(10.0, Event::Silence { row: 1 })) || {
            events
                .iter()
                .any(|(b, e)| (b - 10.0).abs() < 0.02 && *e == Event::Silence { row: 1 })
        }
    );
    assert!(l.owns(1), "a stopped row stays with the grid");
    assert!(l.take_retired().is_some(), "the loop is handed back");
    l.apply(Command::Release { row: 1 });
    assert!(!l.owns(1));
}

#[test]
fn a_note_ends_at_the_queued_stop_and_another_loop_takes_over() {
    let mut l = Launcher::new(1);
    l.apply(Command::Launch {
        row: 0,
        at: 0.0,
        clip: midi(4.0, true, &[(3.0, 4.0, 60)]),
    });
    run(&mut l, 0.0, 1.0);
    l.apply(Command::Stop { row: 0, at: 4.0 });
    let events = run(&mut l, 1.0, 3.5);
    let end = events.iter().find_map(|(_, e)| match e {
        Event::NoteOn { end_beat, .. } => Some(*end_beat),
        _ => None,
    });
    assert_eq!(end, Some(4.0));
    // A launch replaces the queued stop.
    l.apply(Command::Launch {
        row: 0,
        at: 4.0,
        clip: midi(1.0, true, &[(0.0, 0.5, 72)]),
    });
    assert_eq!(ons(&run(&mut l, 3.5, 5.5)), [(4.0, 72), (5.0, 72)]);
}

#[test]
fn a_loop_played_once_ends_by_itself() {
    let mut l = Launcher::new(1);
    l.apply(Command::Launch {
        row: 0,
        at: 1.0,
        clip: midi(1.0, false, &[(0.0, 4.0, 60)]),
    });
    let events = run(&mut l, 0.0, 5.0);
    assert_eq!(ons(&events), [(1.0, 60)]);
    assert!(matches!(
        events.iter().find(|(_, e)| matches!(e, Event::NoteOn { .. })),
        Some((_, Event::NoteOn { end_beat, .. })) if *end_beat == 2.0
    ));
    assert!(l.take_retired().is_some());
}

#[test]
fn a_jump_of_the_playhead_keeps_the_loop_on_the_grid() {
    let mut l = Launcher::new(1);
    l.apply(Command::Launch {
        row: 0,
        at: 8.0,
        clip: midi(2.0, true, &[(0.0, 0.5, 60), (1.0, 0.5, 62)]),
    });
    run(&mut l, 8.0, 9.5);
    // Back to the start of the song, then far ahead.
    assert_eq!(ons(&run(&mut l, 0.0, 2.0)), [(0.0, 60), (1.0, 62)]);
    assert_eq!(ons(&run(&mut l, 101.0, 102.5)), [(101.0, 62), (102.0, 60)]);
}

#[test]
fn audio_plays_at_the_loops_length_with_faded_edges() {
    // A ramp from 0 to 1 over a two beat loop.
    let frames: Vec<[f32; 2]> = (0..1000).map(|i| [i as f32 / 1000.0, 1.0]).collect();
    let clip = Clip::new(Content::Audio(frames.into()), 2.0, true);
    let mut l = Launcher::new(1);
    l.apply(Command::Launch {
        row: 0,
        at: 0.0,
        clip: Box::new(clip),
    });
    let events = run(&mut l, 0.0, 4.0);
    let sample = |beat: f64| {
        events
            .iter()
            .find_map(|(b, e)| match e {
                Event::Audio { left, right, .. } if (b - beat).abs() < FRAME / 2.0 => {
                    Some((*left, *right))
                }
                _ => None,
            })
            .unwrap_or((f32::NAN, f32::NAN))
    };
    assert_eq!(sample(0.0).1, 0.0, "faded in");
    assert_eq!(sample(1.0).1, 1.0);
    assert!((sample(1.0).0 - 0.5).abs() < 1e-3, "half way through");
    assert!((sample(3.0).0 - 0.5).abs() < 1e-3, "and again");
    l.apply(Command::Stop { row: 0, at: 6.0 });
    let events = run(&mut l, 4.0, 7.0);
    let last = events.iter().rev().find_map(|(b, e)| match e {
        Event::Audio { right, .. } => Some((*b, *right)),
        _ => None,
    });
    let (beat, level) = last.unwrap_or((0.0, 1.0));
    assert!(beat < 6.0 && level < 0.05, "faded out: {level} at {beat}");
}

#[test]
fn a_swapped_loop_keeps_its_place() {
    let mut l = Launcher::new(1);
    l.apply(Command::Launch {
        row: 0,
        at: 0.0,
        clip: midi(4.0, true, &[(0.0, 0.5, 60), (2.0, 0.5, 62)]),
    });
    run(&mut l, 0.0, 1.0);
    l.apply(Command::Swap {
        row: 0,
        clip: midi(4.0, true, &[(0.0, 0.5, 70), (2.0, 0.5, 72)]),
    });
    assert_eq!(ons(&run(&mut l, 1.0, 5.0)), [(2.0, 72), (4.0, 70)]);
    assert!(l.take_retired().is_some());
}
