use super::*;
use prowave_live::{Clip, Command as LiveCommand, Content, Note, Pad, Remix};
use std::sync::Arc;

const RATE: u32 = 48_000;

fn rig() -> (EngineCore, Producer<Command>, rtrb::Consumer<Garbage>) {
    let (tx, rx) = rtrb::RingBuffer::new(64);
    let (gtx, grx) = rtrb::RingBuffer::new(64);
    (
        EngineCore::new(RATE, rx, gtx, Arc::new(Shared::new())),
        tx,
        grx,
    )
}

fn send(tx: &mut Producer<Command>, command: Command) {
    assert!(tx.push(command).is_ok());
}

/// Renders `secs` in blocks, checking that nothing is allocated, and returns the left side.
fn render(e: &mut EngineCore, secs: f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut block = [0.0f32; 512];
    let mut left = (secs * RATE as f32) as usize;
    while left > 0 {
        let frames = left.min(256);
        let part = &mut block[..frames * 2];
        assert_no_alloc::assert_no_alloc(|| e.process(part));
        out.extend(part.chunks(2).map(|f| f[0]));
        left -= frames;
    }
    out
}

fn loudest(samples: &[f32], from: f32, to: f32) -> f32 {
    let at = |s: f32| ((s * RATE as f32) as usize).min(samples.len());
    samples[at(from)..at(to)]
        .iter()
        .fold(0.0, |m, s| m.max(s.abs()))
}

fn launch(row: u16, at: f64, content: Content, beats: f64) -> Command {
    Command::Live(LiveCommand::Launch {
        row,
        at,
        clip: Box::new(Clip::new(content, beats, true)),
    })
}

fn one_note(pitch: u8) -> Content {
    Content::Midi(Arc::from([Note {
        start: 0.0,
        len: 0.5,
        pitch,
        vel: 100,
    }]))
}

/// At 120 BPM a beat is half a second.
#[test]
fn a_loop_of_notes_plays_from_its_beat_on_the_tracks_instrument() {
    let (mut e, mut tx, _bin) = rig();
    let song = Song::new(vec![], vec![TrackMix::default()]);
    send(&mut tx, Command::SetSong(Box::new(song)));
    send(&mut tx, launch(0, 2.0, one_note(69), 2.0));
    send(&mut tx, Command::Play);
    let out = render(&mut e, 3.0);
    assert_eq!(loudest(&out, 0.0, 0.999), 0.0, "not before beat 2");
    assert!(loudest(&out, 1.0, 1.25) > 0.01);
    assert!(loudest(&out, 2.0, 2.25) > 0.01, "again a loop later");
    assert!(loudest(&out, 1.75, 1.99) < 0.01, "quiet between the notes");
}

#[test]
fn a_row_that_plays_loops_leaves_its_regions_unheard_until_released() {
    let (mut e, mut tx, _bin) = rig();
    // A long note of the song on the row's track.
    let note = NoteEvent {
        start_beat: 4.0,
        end_beat: 5.0,
        pitch: 60,
        vel: 100,
        track: 0,
    };
    let song = Song::new(vec![note], vec![TrackMix::default()]);
    send(&mut tx, Command::SetSong(Box::new(song)));
    // A silent loop.
    send(&mut tx, launch(0, 0.0, Content::Midi(Arc::from([])), 4.0));
    send(&mut tx, Command::Play);
    let out = render(&mut e, 2.5);
    assert_eq!(loudest(&out, 0.0, 2.5), 0.0, "the region is left out");
    send(&mut tx, Command::Live(LiveCommand::Release { row: 0 }));
    send(&mut tx, Command::SetPosition { beat: 4.0 });
    assert!(loudest(&render(&mut e, 0.25), 0.0, 0.25) > 0.01);
}

#[test]
fn audio_loops_play_through_the_strip_and_stop_on_the_beat() {
    let (mut e, mut tx, mut bin) = rig();
    let song = Song::new(vec![], vec![TrackMix::default()]);
    send(&mut tx, Command::SetSong(Box::new(song)));
    let frames: Arc<[[f32; 2]]> = vec![[0.5, 0.5]; 4800].into();
    send(&mut tx, launch(0, 0.0, Content::Audio(frames), 1.0));
    send(&mut tx, Command::Play);
    let out = render(&mut e, 0.5);
    assert!(loudest(&out, 0.1, 0.5) > 0.2);
    send(
        &mut tx,
        Command::Live(LiveCommand::Stop { row: 0, at: 2.0 }),
    );
    let out = render(&mut e, 1.0);
    assert!(loudest(&out, 0.0, 0.4) > 0.2, "until beat 2");
    assert_eq!(loudest(&out, 0.51, 1.0), 0.0, "stopped");
    // The loop comes back to be freed off the audio thread.
    render(&mut e, 0.1);
    let mut freed = 0;
    while let Ok(garbage) = bin.pop() {
        freed += usize::from(matches!(garbage, Garbage::LiveClip(_)));
    }
    assert_eq!(freed, 1);
}

#[test]
fn the_remix_pads_change_the_mix_and_let_it_go() {
    let (mut e, mut tx, _bin) = rig();
    send(
        &mut tx,
        Command::SetTestTone {
            hz: 100.0,
            gain: 0.5,
        },
    );
    send(&mut tx, Command::Play);
    let plain = loudest(&render(&mut e, 0.25), 0.1, 0.25);
    assert!(plain > 0.2);
    // The filter far to the right: a high-pass above the tone.
    let filter = Pad {
        on: true,
        x: 0.95,
        y: 0.0,
    };
    let pads = Remix {
        filter,
        ..Remix::default()
    };
    send(&mut tx, Command::Live(LiveCommand::Remix(pads)));
    assert!(loudest(&render(&mut e, 0.25), 0.1, 0.25) < plain * 0.1);
    send(&mut tx, Command::Live(LiveCommand::Remix(Remix::default())));
    assert!(loudest(&render(&mut e, 0.25), 0.1, 0.25) > plain * 0.9);
}
