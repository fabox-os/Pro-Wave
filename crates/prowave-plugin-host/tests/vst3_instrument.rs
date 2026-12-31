//! Exercises the public, deliberately non-UI experimental instrument API using a synthetic
//! library compiled from the original C fixture, not an installed commercial plug-in.
#![cfg(all(target_os = "linux", target_pointer_width = "64"))]
use prowave_plugin_host::{
    load, scan_file, ExperimentalVst3Instrument, Format, InstrumentBlockError,
    InstrumentControlEvent, InstrumentControlKind, InstrumentNoteEvent, InstrumentNoteKind,
    SongPosition, MAX_INSTRUMENT_CONTROLS, MAX_INSTRUMENT_EVENTS,
};
use std::{path::PathBuf, process::Command};
fn note(kind: InstrumentNoteKind, offset: u32, velocity: f32) -> InstrumentNoteEvent {
    InstrumentNoteEvent {
        kind,
        sample_offset: offset,
        channel: 3,
        pitch: 61,
        velocity,
        note_id: 27,
        live: true,
    }
}
#[test]
fn actual_shared_library_receives_note_on_off_with_sample_offsets_and_preserves_effect_filter() {
    let root = std::env::temp_dir().join(format!("prowave-vst3i-fixture-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("fixture dir");
    let library = root.join("fixture.vst3");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vst3_instrument_fixture.c");
    let status = Command::new("cc")
        .args(["-std=c11", "-shared", "-fPIC", "-O2", "-o"])
        .arg(&library)
        .arg(source)
        .status();
    if matches!(&status,Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        eprintln!("VST3 instrument ABI fixture skipped: no native C compiler");
        return;
    }
    assert!(status.expect("compiler runs").success());
    let found = ExperimentalVst3Instrument::scan(&library).expect("scan instruments");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Instrument ABI Fixture");
    assert!(scan_file(Format::Vst3, &library)
        .expect("effect scan")
        .is_empty());
    assert!(load(&found[0], 48000., 32).is_err());
    let mut synth =
        ExperimentalVst3Instrument::load(&found[0], 48000., 32).expect("load instrument");
    assert_eq!(
        synth.latency_samples(),
        0,
        "fixture reports zero additional latency"
    );
    let pos = SongPosition::default();
    let (mut l, mut r) = ([9.; 16], [9.; 16]);
    synth
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 5, 0.75)],
            &pos,
        )
        .expect("process note on");
    assert_eq!(&l[..5], &[0.; 5]);
    assert_eq!(&l[5..], &[0.75; 11]);
    assert_eq!(&r[5..], &[-0.75; 11]);
    synth
        .process(&mut l, &mut r, &[], &pos)
        .expect("held across blocks");
    assert_eq!(l, [0.75; 16]);
    assert_eq!(
        synth.process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::Off, 16, 0.)],
            &pos
        ),
        Err(InstrumentBlockError::InvalidNote)
    );
    assert_eq!(l, [0.; 16]);
    assert_eq!(
        synth.process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::Off, 0, 0.); MAX_INSTRUMENT_EVENTS + 1],
            &pos
        ),
        Err(InstrumentBlockError::TooManyEvents)
    );
    synth
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::Off, 7, 0.)],
            &pos,
        )
        .expect("process note off");
    assert_eq!(&l[..7], &[0.75; 7]);
    assert_eq!(&l[7..], &[0.; 9]);
    synth
        .process(&mut l, &mut r, &[], &pos)
        .expect("silent after release");
    assert_eq!(l, [0.; 16]);
    assert_eq!(r, [0.; 16]);
    let mut preset = 4u32.to_le_bytes().to_vec();
    preset.extend_from_slice(&0.5f32.to_le_bytes());
    assert!(synth.load_state(&preset));
    assert_eq!(synth.save_state(), Some(preset.clone()));
    let mut restored =
        ExperimentalVst3Instrument::load(&found[0], 48000., 32).expect("new instrument");
    assert!(restored.load_state(&preset));
    restored
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 0, 0.75)],
            &pos,
        )
        .unwrap();
    assert_eq!(l, [0.375; 16]);
    assert_eq!(r, [-0.375; 16]);
    assert_eq!(restored.parameters()[0].name, "Gain");
    restored
        .process_with_parameters(&mut l, &mut r, &[], &[(0, 0.25)], &pos)
        .unwrap();
    assert_eq!(l, [0.1875; 16]);
    assert_eq!(r, [-0.1875; 16]);
    let mut quarter = 4u32.to_le_bytes().to_vec();
    quarter.extend_from_slice(&0.25f32.to_le_bytes());
    assert_eq!(restored.save_state(), Some(quarter));
    drop(restored);
    drop(synth);
    let _ = std::fs::remove_dir_all(root);
}

fn control(kind: InstrumentControlKind, offset: u32, value: f32) -> InstrumentControlEvent {
    InstrumentControlEvent {
        kind,
        sample_offset: offset,
        channel: 3,
        value,
    }
}
#[test]
fn actual_imidimapping_routes_only_declared_controls_at_exact_sample_offsets() {
    let root = std::env::temp_dir().join(format!(
        "prowave-vst3i-mapping-fixture-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("fixture dir");
    let library = root.join("fixture.vst3");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vst3_instrument_fixture.c");
    let status = Command::new("cc")
        .args(["-std=c11", "-shared", "-fPIC", "-O2", "-o"])
        .arg(&library)
        .arg(source)
        .status();
    if matches!(&status,Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        eprintln!("VST3 mapping ABI fixture skipped: no native C compiler");
        return;
    }
    assert!(status.expect("compiler runs").success());
    let info = ExperimentalVst3Instrument::scan(&library).expect("scan instruments");
    let mut synth =
        ExperimentalVst3Instrument::load(&info[0], 48000., 32).expect("load instrument");
    use InstrumentControlKind::{Cc, ChannelPressure, PitchBend};
    assert_eq!(
        synth.parameters().len(),
        1,
        "hidden and readonly params not exposed in editor"
    );
    assert_eq!(synth.midi_assignment(3, Cc(7)), Some(42));
    assert_eq!(synth.midi_assignment(3, PitchBend), Some(42));
    assert_eq!(
        synth.midi_assignment(3, ChannelPressure),
        Some(43),
        "valid hidden MIDI param is routable"
    );
    for (channel, kind) in [
        (0, Cc(7)),
        (3, Cc(8)),
        (3, Cc(9)),
        (3, Cc(127)),
        (3, Cc(200)),
        (16, Cc(7)),
    ] {
        assert_eq!(synth.midi_assignment(channel, kind), None);
    }
    let pos = SongPosition::default();
    let (mut l, mut r) = ([0.; 16], [0.; 16]);
    let wrong = InstrumentControlEvent {
        channel: 0,
        ..control(Cc(7), 6, 0.)
    };
    synth
        .process_with_controls(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 0, 1.)],
            &[
                control(Cc(7), 3, 0.75),
                control(Cc(8), 4, 0.),
                control(Cc(9), 5, 0.),
                wrong,
                control(PitchBend, 7, 0.25),
                control(ChannelPressure, 10, 0.5),
            ],
            &[],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..3], &[1.; 3]);
    assert_eq!(&l[3..7], &[0.75; 4]);
    assert_eq!(&l[7..10], &[0.25; 3]);
    assert_eq!(&l[10..], &[0.125; 6]);
    assert_eq!(r, l.map(|x| -x));
    // Same-frame messages replace the same parameter's point, not the previous sample's hold.
    synth
        .process_with_controls(
            &mut l,
            &mut r,
            &[],
            &[
                control(Cc(7), 4, 0.75),
                control(PitchBend, 4, 0.5),
                control(Cc(7), 5, 1.0),
                control(ChannelPressure, 9, 1.0),
            ],
            &[],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..4], &[0.125; 4]);
    assert_eq!(l[4], 0.25);
    assert_eq!(&l[5..9], &[0.5; 4]);
    assert_eq!(&l[9..], &[1.; 7]);
    synth
        .process_with_controls(
            &mut l,
            &mut r,
            &[],
            &[control(PitchBend, 0, 0.25)],
            &[(0, 0.5)],
            &pos,
        )
        .unwrap();
    assert_eq!(
        l, [0.25; 16],
        "a MIDI move at sample zero wins over block-start regular parameter change"
    );
    for c in [
        control(Cc(200), 0, 0.),
        control(Cc(7), 16, 0.),
        control(Cc(7), 0, f32::NAN),
        InstrumentControlEvent {
            channel: 16,
            ..control(Cc(7), 0, 0.)
        },
    ] {
        assert_eq!(
            synth.process_with_controls(&mut l, &mut r, &[], &[c], &[], &pos),
            Err(InstrumentBlockError::InvalidControl)
        );
        assert_eq!(l, [0.; 16]);
    }
    assert_eq!(
        synth.process_with_controls(
            &mut l,
            &mut r,
            &[],
            &[control(Cc(7), 2, 0.), control(Cc(7), 1, 0.)],
            &[],
            &pos
        ),
        Err(InstrumentBlockError::UnsortedEvents)
    );
    assert_eq!(
        synth.process_with_controls(
            &mut l,
            &mut r,
            &[],
            &[control(Cc(7), 0, 0.); MAX_INSTRUMENT_CONTROLS + 1],
            &[],
            &pos
        ),
        Err(InstrumentBlockError::TooManyEvents)
    );
    synth.process(&mut l, &mut r, &[], &pos).unwrap();
    assert_eq!(l, [0.25; 16], "rejected batches did not reach processor");
    drop(synth);
    // Fill the complete independent controller budget with separated sample positions: each
    // event needs up to two points. The fixed pool must preserve every step without dropping.
    let mut synth =
        ExperimentalVst3Instrument::load(&info[0], 48000., 512).expect("load larger block");
    let mut l = [0.; 512];
    let mut r = [0.; 512];
    let controls = (0..MAX_INSTRUMENT_CONTROLS)
        .map(|i| {
            control(
                Cc(7),
                (i * 2 + 1) as u32,
                if i % 2 == 0 { 0.5 } else { 1.0 },
            )
        })
        .collect::<Vec<_>>();
    synth
        .process_with_controls(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 0, 1.0)],
            &controls,
            &[],
            &pos,
        )
        .unwrap();
    for (frame, x) in l.iter().enumerate() {
        let expected = if frame == 0 || ((frame - 1) / 2) % 2 == 1 {
            1.0
        } else {
            0.5
        };
        assert_eq!(*x, expected, "sample {frame}");
    }
    assert_eq!(r, l.map(|x| -x));
    drop(synth);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn actual_instrument_optional_audio_output_is_explicitly_disabled_and_primary_plays() {
    let root = std::env::temp_dir().join(format!(
        "prowave-vst3i-aux-output-fixture-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("fixture dir");
    let library = root.join("fixture.vst3");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vst3_instrument_fixture.c");
    let status = Command::new("cc")
        .args([
            "-std=c11",
            "-shared",
            "-fPIC",
            "-O2",
            "-DPROWAVE_VST3_TEST_AUX_OUTPUT",
            "-o",
        ])
        .arg(&library)
        .arg(source)
        .status();
    if matches!(&status,Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        eprintln!("VST3 auxiliary output ABI fixture skipped: no native C compiler");
        return;
    }
    assert!(status.expect("compiler runs").success());
    let info = ExperimentalVst3Instrument::scan(&library).expect("scan instruments");
    let mut synth =
        ExperimentalVst3Instrument::load(&info[0], 48000., 32).expect("load main output only");
    let pos = SongPosition::default();
    let (mut l, mut r) = ([9.; 16], [9.; 16]);
    // The independently compiled component rejects activation unless the host explicitly
    // deactivates the 4-channel auxiliary bus. Its processor checks exact buffer count,
    // pointer-array shape and null sample pointers for all inactive channels.
    synth
        .process_with_controls(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 2, 0.5)],
            &[control(InstrumentControlKind::Cc(7), 6, 0.5)],
            &[],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..2], &[0.; 2]);
    assert_eq!(&l[2..6], &[0.5; 4]);
    assert_eq!(&l[6..], &[0.25; 10]);
    assert_eq!(r, l.map(|x| -x));
    synth
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::Off, 6, 0.)],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..6], &[0.25; 6]);
    assert_eq!(&l[6..], &[0.; 10]);
    drop(synth);
    let _ = std::fs::remove_dir_all(root);
}
