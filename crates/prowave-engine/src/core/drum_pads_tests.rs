//! The tracks of a Drum Machine's pads, through the whole engine.

use super::*;
use crate::drum_machine::{default_kit, DrumMachine, PadKind, PadSampler, NO_CHANNEL, PADS};
use crate::sample_file::SampleData;
use crate::sampler::{defaults, LoopMode, Sampler, Zone};

const BLOCK: usize = 4_800;

struct Rig {
    core: EngineCore,
    tx: Producer<Command>,
}

fn machine() -> DrumMachine {
    let mut pads = default_kit();
    // Pad 1: a Quick Sampler that loops for as long as its key is held.
    pads[1] = PadKind::Sample.settings();
    let mut zone = Zone::new(Arc::new(SampleData::new(vec![[0.5, 0.5]; 480], 48_000)));
    zone.root_key = 37;
    zone.loop_mode = LoopMode::Continuous;
    let mut samplers: [Option<PadSampler>; PADS] = std::array::from_fn(|_| None);
    samplers[1] = Some(PadSampler {
        sampler: Box::new(Sampler::new(vec![zone], 48_000.0, defaults())),
        key: 37,
    });
    DrumMachine::new(pads, samplers, 48_000.0)
}

/// The channels with pads 0 and 1 on tracks 1 and 2.
fn two_pads() -> [u16; PADS] {
    let mut channels = [NO_CHANNEL; PADS];
    channels[0] = 1;
    channels[1] = 2;
    channels
}

/// The Drum Machine on track 0, the strips of pads 0 and 1 on tracks 1 and 2, and track 3.
fn rig(mixes: [TrackMix; 4]) -> Rig {
    let (tx, rx) = rtrb::RingBuffer::new(64);
    let (gtx, grx) = rtrb::RingBuffer::new(64);
    // The replaced state is kept until the test ends.
    std::mem::forget(grx);
    let core = EngineCore::new(48_000, rx, gtx, Arc::new(Shared::new()));
    let mut rig = Rig { core, tx };
    let song = Song::new(vec![], mixes.to_vec());
    rig.send(Command::SetSong(Box::new(song)));
    rig.send(Command::SetTrackSoundFont {
        track: 0,
        player: Some(Box::new(SfPlayer::drum_machine(machine()))),
    });
    rig.send(Command::SetDrumChannels {
        track: 0,
        channels: two_pads(),
    });
    rig.core.drain_commands();
    rig
}

fn plain() -> [TrackMix; 4] {
    [TrackMix::default(); 4]
}

impl Rig {
    fn send(&mut self, command: Command) {
        assert!(self.tx.push(command).is_ok());
    }

    fn note(&mut self, pitch: u8, track: u16) {
        self.send(Command::NoteOn {
            pitch,
            vel: 127,
            track,
        });
    }

    fn lift(&mut self, pitch: u8, track: u16) {
        self.send(Command::NoteOffTrack { pitch, track });
    }

    /// Plays a block without allocating and returns what each strip put out in it.
    fn peaks(&mut self) -> [f32; 4] {
        let mut out = vec![0.0f32; BLOCK * 2];
        let core = &mut self.core;
        assert_no_alloc::assert_no_alloc(|| core.process(&mut out));
        std::array::from_fn(|t| core.track_pk_l[t].max(core.track_pk_r[t]))
    }
}

#[test]
fn a_pad_is_heard_on_its_own_strip_and_the_others_on_the_drum_machine() {
    let mut rig = rig(plain());
    rig.note(36, 0);
    let p = rig.peaks();
    assert!(p[1] > 0.05 && p[0] == 0.0 && p[2] == 0.0, "{p:?}");
    // The clap has no strip: it stays on the drum machine's track.
    let mut rig = self::rig(plain());
    rig.note(39, 0);
    let p = rig.peaks();
    assert!(p[0] > 0.05 && p[1] == 0.0, "{p:?}");
}

#[test]
fn a_note_of_a_pads_track_plays_that_pad_and_lets_go_of_it() {
    let mut rig = rig(plain());
    // Any key on the kick's track plays the kick, tuned from its own key.
    rig.note(48, 1);
    let p = rig.peaks();
    assert!(p[1] > 0.05 && p[2] == 0.0, "{p:?}");
    // The Quick Sampler loops while its key is held on its own track.
    let mut rig = self::rig(plain());
    rig.note(37, 2);
    for _ in 0..3 {
        assert!(rig.peaks()[2] > 0.05);
    }
    rig.lift(37, 2);
    rig.peaks();
    assert!(rig.peaks()[2] < 1e-4);
    // The sustain pedal of the pad's track holds it.
    rig.send(Command::LiveControl {
        track: 2,
        number: 64,
        value: 127,
    });
    rig.note(37, 2);
    rig.peaks();
    rig.lift(37, 2);
    rig.peaks();
    assert!(rig.peaks()[2] > 0.05, "held by the pedal");
    rig.send(Command::LiveControl {
        track: 2,
        number: 64,
        value: 0,
    });
    rig.peaks();
    assert!(rig.peaks()[2] < 1e-4);
}

#[test]
fn a_muted_pad_track_is_silent_and_so_is_its_send() {
    let mut mixes = plain();
    mixes[1].mute = true;
    let mut rig = rig(mixes);
    let mut sends = [SendSpec::default(); MAX_SENDS];
    sends[0] = SendSpec {
        bus: 2,
        level: 0.7,
        pre: false,
        tap: Default::default(),
    };
    rig.send(Command::SetRoute {
        track: 1,
        route: Route {
            sends,
            ..Route::default()
        },
    });
    rig.send(Command::SetRoute {
        track: 3,
        route: Route {
            bus_in: 2,
            ..Route::default()
        },
    });
    rig.note(36, 0);
    let p = rig.peaks();
    assert!(p[1] == 0.0 && p[3] < 1e-6, "{p:?}");
    // Heard, its send reaches the aux.
    rig.send(Command::SetTrackMix {
        track: 1,
        mix: TrackMix::default(),
    });
    rig.note(36, 0);
    rig.peaks();
    let p = rig.peaks();
    assert!(p[3] > 0.01, "{p:?}");
}

#[test]
fn a_new_drum_machine_keeps_the_pads_strips_and_taking_them_away_lets_notes_go() {
    let mut rig = rig(plain());
    rig.send(Command::SetTrackSoundFont {
        track: 0,
        player: Some(Box::new(SfPlayer::drum_machine(machine()))),
    });
    rig.note(36, 0);
    let p = rig.peaks();
    assert!(p[1] > 0.05 && p[0] == 0.0, "{p:?}");
    // A held note on a pad's track ends when the strips change.
    rig.note(37, 2);
    rig.peaks();
    rig.send(Command::SetDrumChannels {
        track: 0,
        channels: [NO_CHANNEL; PADS],
    });
    // (The kick rings on for a while.)
    for _ in 0..20 {
        rig.peaks();
    }
    let p = rig.peaks();
    assert!(p[0] < 1e-4 && p[2] < 1e-4, "{p:?}");
    // With no strips the machine is heard on its own track again.
    rig.note(36, 0);
    assert!(rig.peaks()[0] > 0.05);
}
