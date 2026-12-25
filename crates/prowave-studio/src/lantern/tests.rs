
use super::*;

fn ticks(gap: f64, n: usize) -> VecDeque<f64> {
    (0..n).map(|i| 10.0 + i as f64 * gap).collect()
}

#[test]
fn notes_are_named_as_logic_names_them() {
    assert_eq!(note_name(60), "C3");
    assert_eq!(note_name(61), "C#3");
    assert_eq!(note_name(21), "A-1");
    assert_eq!(note_name(0), "C-2");
    assert_eq!(note_name(127), "G8");
}

#[test]
fn messages_are_described_in_words() {
    let d = |b: &[u8]| describe(b, b.len());
    assert_eq!(d(&[0x90, 60, 100]), "Note On C3 velocity 100, channel 1");
    assert_eq!(d(&[0x90, 60, 0]), "Note Off C3, channel 1");
    assert_eq!(d(&[0x8f, 60, 64]), "Note Off C3 velocity 64, channel 16");
    assert_eq!(
        d(&[0xb2, 64, 127]),
        "Controller 64 Sustain = 127, channel 3"
    );
    assert_eq!(d(&[0xb0, 20, 5]), "Controller 20 = 5, channel 1");
    assert_eq!(d(&[0xc0, 0]), "Program Change 1, channel 1");
    assert_eq!(d(&[0xd0, 77]), "Channel Pressure 77, channel 1");
    assert_eq!(d(&[0xa0, 61, 9]), "Key Pressure C#3 9, channel 1");
    assert_eq!(d(&[0xe0, 0, 64]), "Pitch Bend +0, channel 1");
    assert_eq!(d(&[0xe0, 127, 127]), "Pitch Bend +8191, channel 1");
    assert_eq!(d(&[0xe0, 0, 0]), "Pitch Bend -8192, channel 1");
    assert_eq!(
        describe(&[0xf0, 0x7e, 0x7f], 120),
        "System Exclusive, 120 bytes"
    );
    assert_eq!(d(&[0xf2, 0x00, 0x01]), "Song Position 128");
    assert_eq!(d(&[0xf1, 0x35]), "Time Code Quarter Frame 3");
    assert_eq!(d(&[0xfa]), "Start");
    assert_eq!(d(&[0xfc]), "Stop");
    assert_eq!(d(&[0xff]), "System Reset");
    assert_eq!(d(&[0x40]), "Data byte 40");
    assert_eq!(d(&[]), "");
    // Missing data bytes read as zero instead of failing.
    assert_eq!(d(&[0x90]), "Note Off C-2, channel 1");
}

#[test]
fn the_clock_gives_a_tempo_and_how_steady_it_is() {
    // 20.833 ms between ticks is 120 BPM, and perfectly even has no jitter.
    let (bpm, jitter) = clock_reading(&ticks(60.0 / 120.0 / 24.0, 50)).expect("enough ticks");
    assert!((bpm - 120.0).abs() < 1e-9, "{bpm}");
    assert!(jitter < 1e-9, "{jitter}");
    let (bpm, _) = clock_reading(&ticks(60.0 / 90.0 / 24.0, 20)).expect("enough ticks");
    assert!((bpm - 90.0).abs() < 1e-9, "{bpm}");
    // Alternate ticks 1 ms early and late: a jitter of about 1 ms.
    let mut t = VecDeque::new();
    let mut at = 5.0;
    for i in 0..40 {
        at += 0.020_833 + if i % 2 == 0 { 0.001 } else { -0.001 };
        t.push_back(at);
    }
    let (_, jitter) = clock_reading(&t).expect("enough ticks");
    assert!((jitter - 1.0).abs() < 0.1, "{jitter}");
    // Too few ticks, or none that move, say nothing.
    assert_eq!(clock_reading(&ticks(0.02, 5)), None);
    assert_eq!(clock_reading(&ticks(0.0, 30)), None);
}

#[test]
fn the_log_keeps_messages_and_reads_the_clock_apart() {
    let mut log = Log::default();
    log.add(Dir::Out, "A", &[0x90, 60, 100], 1.0);
    log.add(Dir::In, "B", &[0xb0, 1, 5], 2.0);
    log.add(Dir::In, "B", &[0xfe], 2.5);
    log.add(Dir::In, "B", &[], 2.6);
    for i in 0..30 {
        log.add(Dir::Out, "A", &[0xf8], 3.0 + f64::from(i) * 0.020_833);
    }
    let (entries, clocks) = log.snapshot(3.6);
    // Newest first; ticks, Active Sensing and empty messages are not rows.
    assert_eq!(entries.len(), 2);
    assert_eq!((entries[0].port.as_str(), entries[0].at), ("B", 2.0));
    assert_eq!(entries[1].dir, Dir::Out);
    assert_eq!(clocks.len(), 1);
    assert_eq!((clocks[0].port.as_str(), clocks[0].dir), ("A", Dir::Out));
    assert!((clocks[0].bpm - 120.0).abs() < 0.01, "{}", clocks[0].bpm);
    // A clock that stopped is no longer shown.
    let (_, later) = log.snapshot(9.0);
    assert!(later.is_empty());
}

#[test]
fn the_list_is_bounded_and_a_stopped_clock_starts_over() {
    let mut log = Log::default();
    for i in 0..MAX_ENTRIES + 50 {
        log.add(Dir::In, "A", &[0x90, 60, 100], i as f64);
    }
    let (entries, _) = log.snapshot(0.0);
    assert_eq!(entries.len(), MAX_ENTRIES);
    assert_eq!(entries[0].at, (MAX_ENTRIES + 49) as f64, "the newest stay");
    // A long message keeps its length but not all its bytes.
    let mut sysex = vec![0xf0];
    sysex.extend(std::iter::repeat_n(0x11, 5000));
    sysex.push(0xf7);
    log.add(Dir::Out, "A", &sysex, 1e6);
    let (entries, _) = log.snapshot(0.0);
    assert_eq!((entries[0].bytes.len(), entries[0].len), (MAX_BYTES, 5002));
    // Ticks 5 s apart are two clocks, not one slow one.
    let mut log = Log::default();
    for i in 0..20 {
        log.add(Dir::In, "C", &[0xf8], f64::from(i) * 0.02);
    }
    log.add(Dir::In, "C", &[0xf8], 20.0);
    let (_, clocks) = log.snapshot(20.1);
    assert!(clocks.is_empty(), "one tick after a gap says nothing yet");
    // The ticks of a port are bounded too.
    let mut log = Log::default();
    for i in 0..500 {
        log.add(Dir::In, "C", &[0xf8], f64::from(i) * 0.02);
    }
    assert!(log.ticks.values().all(|t| t.len() <= MAX_TICKS));
}

#[test]
fn the_tracks_sending_to_a_port_are_the_external_midi_tracks_routed_to_it() {
    use crate::model::TrackKind;
    let mut p = Project::empty();
    let a = p.add_track(TrackKind::ExternalMidi);
    p.tracks[a].midi_port = Some("IAC Bus".to_string());
    let b = p.add_track(TrackKind::ExternalMidi);
    p.tracks[b].midi_port = Some("Other".to_string());
    // An instrument track that has a stale port left over does not send there.
    let c = p.add_track(TrackKind::Instrument);
    p.tracks[c].midi_port = Some("IAC Bus".to_string());
    assert_eq!(tracks_sending_to(&p, "IAC Bus"), [p.tracks[a].name.clone()]);
    assert!(tracks_sending_to(&p, "Nowhere").is_empty());
}

#[test]
fn long_port_names_are_cut_to_fit() {
    assert_eq!(short("IAC Driver Bus 1", 40), "IAC Driver Bus 1");
    assert_eq!(short("A very long MIDI port name indeed", 10), "A very lo…");
    assert_eq!(short("é".repeat(50).as_str(), 5).chars().count(), 5);
}
