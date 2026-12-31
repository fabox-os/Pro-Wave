//! Real isolated native VST3 instrument integration, including deliberate child crash. The
//! fixture is compiled only where a native C toolchain exists by build.rs.
#![cfg(all(any(unix, windows), target_pointer_width = "64"))]
use prowave_plugin_host::{
    ExperimentalVst3Instrument, InstrumentNoteEvent, InstrumentNoteKind, SandboxedVst3Instrument,
    SongPosition,
};
use std::path::Path;
fn note(kind: InstrumentNoteKind, id: i32, offset: u32, velocity: f32) -> InstrumentNoteEvent {
    InstrumentNoteEvent {
        kind,
        sample_offset: offset,
        channel: 3,
        pitch: 61,
        velocity,
        note_id: id,
        live: true,
    }
}
#[test]
fn isolated_vst3_instrument_notes_state_parameters_and_crash_are_real() {
    let Some(fixture) = option_env!("PROWAVE_VST3I_FIXTURE") else {
        assert!(
            std::env::var_os("PROWAVE_REQUIRE_NATIVE_VST3_FIXTURE").is_none(),
            "required native VST3 fixture unavailable"
        );
        eprintln!("native VST3 fixture unavailable");
        return;
    };
    let info = ExperimentalVst3Instrument::scan(Path::new(fixture))
        .unwrap()
        .remove(0);
    let executable = std::env::var_os("PROWAVE_TEST_ISOLATED_HOST_PROGRAM");
    let child = executable
        .as_deref()
        .map(Path::new)
        .unwrap_or_else(|| Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host")));
    let mut synth = SandboxedVst3Instrument::load(&info, 48000., 64, child).unwrap();
    synth.set_offline(true);
    assert_eq!(synth.parameters()[0].name, "Gain");
    assert_eq!(synth.latency_samples(), 0);
    let mut l = [0.; 64];
    let mut r = [0.; 64];
    let pos = SongPosition::default();
    synth
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 1, 7, 0.5)],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..7], &[0.; 7]);
    assert_eq!(&l[7..], &[0.5; 57]);
    assert_eq!(&r[7..], &[-0.5; 57]);
    synth
        .process_with_parameters(&mut l, &mut r, &[], &[(0, 0.25)], &pos)
        .unwrap();
    assert_eq!(l, [0.125; 64]);
    let mut expected = 4u32.to_le_bytes().to_vec();
    expected.extend_from_slice(&0.25f32.to_le_bytes());
    assert_eq!(synth.save_state(), Some(expected.clone()));
    synth
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::Off, 1, 11, 0.)],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..11], &[0.125; 11]);
    assert_eq!(&l[11..], &[0.; 53]);
    let mut restored = SandboxedVst3Instrument::load(&info, 48000., 64, child).unwrap();
    restored.set_offline(true);
    assert!(restored.load_state(&expected));
    restored
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 2, 0, 0.5)],
            &pos,
        )
        .unwrap();
    assert_eq!(l, [0.125; 64]);
    // Fixture deliberately aborts only its subprocess for this reserved test note ID.
    let started = std::time::Instant::now();
    assert!(synth
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 7777, 0, 1.)],
            &pos
        )
        .is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(3));
    assert!(synth.crashed());
    assert_eq!(l, [0.; 64]);
    assert_eq!(r, [0.; 64]);
    assert!(synth.process(&mut l, &mut r, &[], &pos).is_err());
    assert_eq!(l, [0.; 64]);
    // The host and the independently isolated second instrument are still running.
    restored.process(&mut l, &mut r, &[], &pos).unwrap();
    assert_eq!(l, [0.125; 64]);
    use prowave_plugin_host::{InstrumentControlEvent, InstrumentControlKind};
    let controls = [
        InstrumentControlEvent {
            kind: InstrumentControlKind::Cc(7),
            sample_offset: 16,
            channel: 3,
            value: 0.8,
        },
        InstrumentControlEvent {
            kind: InstrumentControlKind::PitchBend,
            sample_offset: 32,
            channel: 3,
            value: 0.4,
        },
        InstrumentControlEvent {
            kind: InstrumentControlKind::ChannelPressure,
            sample_offset: 48,
            channel: 3,
            value: 0.5,
        },
    ];
    restored
        .process_with_controls(&mut l, &mut r, &[], &controls, &[], &pos)
        .unwrap();
    for (range, expected) in [(0..16, 0.125), (16..32, 0.4), (32..48, 0.2), (48..64, 0.1)] {
        assert!(l[range.clone()]
            .iter()
            .all(|v| (*v - expected).abs() < 0.00001));
        assert!(r[range].iter().all(|v| (*v + expected).abs() < 0.00001));
    }
    let mut hanging = SandboxedVst3Instrument::load(&info, 48000., 64, child).unwrap();
    let started = std::time::Instant::now();
    assert!(hanging
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 7778, 0, 1.)],
            &pos
        )
        .is_err());
    assert!(started.elapsed() < std::time::Duration::from_millis(150));
    assert!(hanging.crashed());
    assert_eq!(l, [0.; 64]);
}
