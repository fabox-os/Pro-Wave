//! The real project note scheduler drives a synthetic VST3 shared library through the new
//! block-instrument track slot. No real plug-in, user music, or sound device is needed.
#![cfg(all(target_os = "linux", target_pointer_width = "64"))]
use prowave_engine::{
    BlockInstrument, Command, Engine, HostPosition, InstrumentEvent, InstrumentSlot, NoteEvent,
    Song, TrackMix, INSTRUMENT_BLOCK,
};
use prowave_plugin_host::{
    ExperimentalVst3Instrument, InstrumentNoteEvent, InstrumentNoteKind, SongPosition,
    MAX_INSTRUMENT_EVENTS,
};
struct Adapter(ExperimentalVst3Instrument, Option<(u32, f32)>);
impl BlockInstrument for Adapter {
    fn set_parameter(&mut self, index: u32, value: f32) {
        self.1 = Some((index, value));
    }
    fn save_state(&mut self) -> Option<Vec<u8>> {
        self.0.save_state()
    }
    fn process(
        &mut self,
        events: &[InstrumentEvent],
        left: &mut [f32],
        right: &mut [f32],
        p: &HostPosition,
    ) {
        let empty = InstrumentNoteEvent {
            kind: InstrumentNoteKind::Off,
            sample_offset: 0,
            channel: 3,
            pitch: 61,
            velocity: 0.,
            note_id: -1,
            live: false,
        };
        let mut notes = [empty; MAX_INSTRUMENT_EVENTS];
        for (dst, e) in notes.iter_mut().zip(events) {
            *dst = InstrumentNoteEvent {
                kind: if e.on {
                    InstrumentNoteKind::On
                } else {
                    InstrumentNoteKind::Off
                },
                sample_offset: e.offset,
                channel: 3,
                pitch: e.pitch,
                velocity: f32::from(e.velocity) / 127.,
                note_id: e.note_id,
                live: e.live,
            };
        }
        let pos = SongPosition {
            playing: p.playing,
            recording: p.recording,
            beat: p.beat,
            seconds: p.seconds,
            tempo: p.tempo,
            sig_num: p.sig_num,
            sig_den: p.sig_den,
            bar_start: p.bar_start,
            bar_number: p.bar_number,
            cycle: p.cycle,
        };
        assert_eq!(
            self.0.process_with_parameters(
                left,
                right,
                &notes[..events.len()],
                self.1.as_slice(),
                &pos
            ),
            Ok(())
        );
        self.1 = None;
    }
}
#[test]
fn actual_track_note_reaches_vst3_instrument_and_master_output() {
    let root = std::env::temp_dir().join(format!("prowave-vst3i-engine-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("fixture.vst3");
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../prowave-plugin-host/tests/vst3_instrument_fixture.c");
    let status = std::process::Command::new("cc")
        .args(["-std=c11", "-shared", "-fPIC", "-O2", "-o"])
        .arg(&path)
        .arg(source)
        .status();
    if matches!(&status,Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        return;
    }
    assert!(status.unwrap().success());
    let info = ExperimentalVst3Instrument::scan(&path).unwrap().remove(0);
    let synth = ExperimentalVst3Instrument::load(&info, 48000., INSTRUMENT_BLOCK).unwrap();
    let mut engine = Engine::offline(48000).unwrap();
    let note = NoteEvent {
        track: 0,
        pitch: 61,
        vel: 100,
        start_beat: 0.001,
        end_beat: 0.004,
    };
    assert!(engine.send(Command::SetSong(Box::new(Song::new(
        vec![note],
        vec![TrackMix::default()]
    )))));
    assert!(engine.send(Command::SetTrackInstrument {
        track: 0,
        instrument: Some(Box::new(InstrumentSlot::new(Box::new(Adapter(
            synth, None
        )))))
    }));
    assert!(engine.send(Command::Play));
    let mut out = [0.0; 512];
    engine.render_offline(&mut out).unwrap();
    assert!(out[..(INSTRUMENT_BLOCK + 23) * 2].iter().all(|v| *v == 0.));
    assert!(out[(INSTRUMENT_BLOCK + 25) * 2] > 0.1);
    assert!(out[(INSTRUMENT_BLOCK + 25) * 2 + 1] < -0.1);
    assert!(out[(INSTRUMENT_BLOCK + 99) * 2..].iter().all(|v| *v == 0.));
    assert!(engine.send(Command::Stop));
    engine.render_offline(&mut out).unwrap();
    assert!(out.iter().all(|v| *v == 0.));
    assert!(engine.send(Command::NoteOn {
        track: 0,
        pitch: 61,
        vel: 100
    }));
    engine.render_offline(&mut out).unwrap();
    let before = out[400].abs();
    assert!(before > 0.1);
    assert!(engine.send(Command::SetTrackInstrumentParameter {
        track: 0,
        index: 0,
        value: 0.25
    }));
    engine.render_offline(&mut out).unwrap();
    assert!((out[400].abs() - before * 0.25).abs() < 0.00001);
    assert!(engine.request_instrument_snapshot(0, 77));
    engine.render_offline(&mut out).unwrap();
    let mut slot = engine.take_instrument_snapshot(77).unwrap().unwrap();
    let mut expected = 4u32.to_le_bytes().to_vec();
    expected.extend_from_slice(&0.25f32.to_le_bytes());
    assert_eq!(slot.save_state(), Some(expected));
    assert!(engine.send(Command::SetTrackInstrument {
        track: 0,
        instrument: Some(slot)
    }));
    engine.render_offline(&mut out).unwrap();
    assert!(out[256..].iter().all(|v| *v == 0.));
    assert!(engine.send(Command::Play));
    engine.render_offline(&mut out).unwrap();
    assert!(engine.request_instrument_snapshot(0, 78));
    engine.render_offline(&mut out).unwrap();
    assert!(matches!(engine.take_instrument_snapshot(78), Some(None)));
    drop(engine);
    let _ = std::fs::remove_dir_all(root);
}
