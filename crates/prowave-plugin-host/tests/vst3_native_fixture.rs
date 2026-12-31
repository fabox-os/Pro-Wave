//! Native platform smoke test using only ProWave's original synthetic ABI fixture.
#![cfg(all(
    target_pointer_width = "64",
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
use prowave_plugin_host::{
    ExperimentalVst3Instrument, InstrumentNoteEvent, InstrumentNoteKind, SongPosition,
};
use std::path::Path;

#[test]
fn native_instrument_fixture_scans_plays_and_restores_state() {
    let Some(path) = option_env!("PROWAVE_VST3I_FIXTURE") else {
        assert!(
            std::env::var_os("PROWAVE_REQUIRE_NATIVE_VST3_FIXTURE").is_none(),
            "native fixture is mandatory in this CI step"
        );
        return;
    };
    let found = ExperimentalVst3Instrument::scan(Path::new(path)).expect("native VST3i scan");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Instrument ABI Fixture");
    let mut instrument =
        ExperimentalVst3Instrument::load(&found[0], 48_000., 64).expect("native VST3i load");
    let mut l = [0.; 64];
    let mut r = [0.; 64];
    let note = InstrumentNoteEvent {
        kind: InstrumentNoteKind::On,
        sample_offset: 7,
        channel: 3,
        pitch: 61,
        velocity: 0.75,
        note_id: 8,
        live: true,
    };
    instrument
        .process(&mut l, &mut r, &[note], &SongPosition::default())
        .expect("native note-on");
    assert_eq!(&l[..7], &[0.; 7]);
    assert_eq!(&l[7..], &[0.75; 57]);
    assert_eq!(&r[7..], &[-0.75; 57]);
    let state = instrument.save_state().expect("native state");
    let mut restored =
        ExperimentalVst3Instrument::load(&found[0], 48_000., 64).expect("new native instance");
    assert!(restored.load_state(&state));
    restored
        .process(&mut l, &mut r, &[note], &SongPosition::default())
        .expect("restored native note-on");
    assert_eq!(&l[7..], &[0.75; 57]);
    assert_eq!(&r[7..], &[-0.75; 57]);
}
