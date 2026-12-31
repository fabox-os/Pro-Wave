//! Real synthetic CLAP note-input instrument through local and isolated hosts.
#![cfg(all(unix, target_pointer_width = "64"))]
use prowave_plugin_host::{
    load, scan_file, ExperimentalInstrument, Format, InstrumentControlEvent, InstrumentControlKind,
    InstrumentNoteEvent, InstrumentNoteKind, SandboxedInstrument, SongPosition,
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
fn actual_clap_instrument_plays_notes_controls_state_and_survives_child_crash() {
    let Some(path) = option_env!("CLAP_FIXTURE") else {
        assert!(
            std::env::var_os("PROWAVE_REQUIRE_NATIVE_CLAP_FIXTURE").is_none(),
            "required native CLAP fixture unavailable"
        );
        eprintln!("native CLAP fixture unavailable");
        return;
    };
    let path = Path::new(path);
    let found = ExperimentalInstrument::scan(Format::Clap, path).unwrap();
    assert_eq!(found.len(), 6);
    assert_eq!(found[0].id, "org.prowave.test-synth");
    assert_eq!(scan_file(Format::Clap, path).unwrap().len(), 1);
    assert!(load(&found[0], 48000., 64).is_err());
    let mut local = ExperimentalInstrument::load(&found[0], 48000., 64).unwrap();
    let pos = SongPosition::default();
    let (mut l, mut r) = ([0.; 64], [0.; 64]);
    local
        .process_with_controls(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 1, 7, 0.5)],
            &[],
            &[],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..7], &[0.; 7]);
    assert_eq!(&l[7..], &[0.5; 57]);
    assert_eq!(&r[7..], &[-0.5; 57]);
    assert!(local.configure(&[(0, 0.25)]));
    assert_eq!(local.save_state(), Some(0.5f64.to_ne_bytes().to_vec()));
    let executable = std::env::var_os("PROWAVE_TEST_ISOLATED_HOST_PROGRAM");
    let child = executable
        .as_deref()
        .map(Path::new)
        .unwrap_or_else(|| Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host")));
    let mut remote = SandboxedInstrument::load(&found[0], 48000., 64, child).unwrap();
    remote.set_offline(true);
    assert!(remote.load_state(&local.save_state().unwrap()));
    remote
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 2, 4, 0.5)],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..4], &[0.; 4]);
    assert_eq!(&l[4..], &[0.25; 60]);
    let controls = [InstrumentControlEvent {
        kind: InstrumentControlKind::Cc(7),
        sample_offset: 16,
        channel: 3,
        value: 1.,
    }];
    remote
        .process_with_controls(&mut l, &mut r, &[], &controls, &[], &pos)
        .unwrap();
    assert_eq!(&l[..16], &[0.25; 16]);
    assert_eq!(&l[16..], &[0.5; 48]);
    assert_eq!(remote.save_state(), Some(1.0f64.to_ne_bytes().to_vec()));
    remote
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::Off, 2, 8, 0.)],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..8], &[0.5; 8]);
    assert_eq!(&l[8..], &[0.; 56]);
    let mut survivor = SandboxedInstrument::load(&found[0], 48000., 64, child).unwrap();
    survivor.set_offline(true);
    assert!(remote
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 7777, 0, 1.)],
            &pos
        )
        .is_err());
    assert!(remote.crashed());
    assert_eq!(l, [0.; 64]);
    survivor
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 3, 0, 0.5)],
            &pos,
        )
        .unwrap();
    assert_eq!(l, [0.5; 64]);
}

#[test]
fn native_only_clap_channel_pressure_is_sample_accurate_and_not_raw_midi() {
    let Some(path) = option_env!("CLAP_FIXTURE") else {
        assert!(std::env::var_os("PROWAVE_REQUIRE_NATIVE_CLAP_FIXTURE").is_none());
        return;
    };
    let found = ExperimentalInstrument::scan(Format::Clap, Path::new(path)).unwrap();
    let info = found
        .iter()
        .find(|p| p.id == "org.prowave.test-native-synth")
        .unwrap();
    let executable = std::env::var_os("PROWAVE_TEST_ISOLATED_HOST_PROGRAM");
    let child = executable
        .as_deref()
        .map(Path::new)
        .unwrap_or_else(|| Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host")));
    let mut remote = SandboxedInstrument::load(info, 48000., 64, child).unwrap();
    remote.set_offline(true);
    let pos = SongPosition::default();
    let (mut l, mut r) = ([0.; 64], [0.; 64]);
    let control = |kind, sample_offset, channel, value| InstrumentControlEvent {
        kind,
        sample_offset,
        channel,
        value,
    };
    let controls = [
        control(InstrumentControlKind::ChannelPressure, 4, 3, 0.5),
        control(InstrumentControlKind::ChannelPressure, 8, 2, 0.),
        control(InstrumentControlKind::PitchBend, 12, 3, 0.9),
        control(InstrumentControlKind::Cc(7), 16, 3, 1.),
        control(InstrumentControlKind::ChannelPressure, 20, 3, 0.25),
        control(InstrumentControlKind::ChannelPressure, 40, 3, 1.),
    ];
    remote
        .process_with_controls(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 1, 4, 0.5)],
            &controls,
            &[],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..4], &[0.; 4]);
    assert_eq!(&l[4..20], &[0.25; 16]);
    assert_eq!(&l[20..40], &[0.125; 20]);
    assert_eq!(&l[40..], &[0.5; 24]);
    for (l, r) in l.iter().zip(r) {
        assert_eq!(*l, -r);
    }
    remote
        .process_with_controls(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::Off, 1, 8, 0.)],
            &[control(InstrumentControlKind::ChannelPressure, 0, 3, 0.5)],
            &[],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..8], &[0.25; 8]);
    assert_eq!(&l[8..], &[0.; 56]);
}

#[test]
fn multi_output_clap_instrument_folds_independent_stereo_and_mono_buses() {
    let Some(path) = option_env!("CLAP_FIXTURE") else {
        assert!(std::env::var_os("PROWAVE_REQUIRE_NATIVE_CLAP_FIXTURE").is_none());
        return;
    };
    let found = ExperimentalInstrument::scan(Format::Clap, Path::new(path)).unwrap();
    let info = found
        .iter()
        .find(|p| p.id == "org.prowave.test-multi-synth")
        .unwrap();
    let executable = std::env::var_os("PROWAVE_TEST_ISOLATED_HOST_PROGRAM");
    let child = executable
        .as_deref()
        .map(Path::new)
        .unwrap_or_else(|| Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host")));
    for id in [
        "org.prowave.test-bad-layout",
        "org.prowave.test-bad-type",
        "org.prowave.test-bad-id",
    ] {
        let bad = found.iter().find(|p| p.id == id).unwrap();
        assert!(
            ExperimentalInstrument::load(bad, 48000., 64).is_err(),
            "{id}"
        );
        assert!(
            SandboxedInstrument::load(bad, 48000., 64, child).is_err(),
            "{id}"
        );
    }
    let mut remote = SandboxedInstrument::load(info, 48000., 64, child).unwrap();
    remote.set_offline(true);
    let pos = SongPosition::default();
    let (mut l, mut r) = ([123.; 64], [123.; 64]);
    remote
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::On, 1, 4, 0.5)],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..4], &[0.; 4]);
    assert_eq!(&r[..4], &[0.; 4]);
    assert_eq!(&l[4..], &[0.875; 60]); // 0.5 stereo-left + 0.125 mono + 0.25 aux-left.
    assert_eq!(&r[4..], &[-0.25; 60]); // -0.5 stereo-right + 0.125 mono + 0.125 aux-right.
                                       // One invalid aux channel must not poison the valid main and other aux samples.
    remote
        .process_with_controls(&mut l, &mut r, &[], &[], &[(3, 1.)], &pos)
        .unwrap();
    assert_eq!(l, [0.75; 64]);
    assert_eq!(r, [-0.5; 64]);
    // The representable result must survive intermediate float32 overflow/cancellation.
    remote
        .process_with_controls(&mut l, &mut r, &[], &[], &[(3, 0.5)], &pos)
        .unwrap();
    assert_eq!(l, [f32::MAX; 64]);
    assert_eq!(r, [0.; 64]);
    // A genuinely unrepresentable result is silenced, not propagated as infinity.
    remote
        .process_with_controls(&mut l, &mut r, &[], &[], &[(3, 0.75)], &pos)
        .unwrap();
    assert_eq!(l, [0.; 64]);
    assert!(r.iter().all(|sample| sample.is_finite()));
    assert!(remote.configure(&[(3, 0.)]));

    remote
        .process(
            &mut l,
            &mut r,
            &[note(InstrumentNoteKind::Off, 1, 8, 0.)],
            &pos,
        )
        .unwrap();
    assert_eq!(&l[..8], &[0.875; 8]);
    assert_eq!(&r[..8], &[-0.25; 8]);
    assert_eq!(&l[8..], &[0.; 56]);
    assert_eq!(&r[8..], &[0.; 56]);
    remote.process(&mut l, &mut r, &[], &pos).unwrap();
    assert_eq!(l, [0.; 64]);
    assert_eq!(r, [0.; 64]);
}
