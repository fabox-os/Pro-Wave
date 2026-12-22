//! Controllers and per-note expression heard on the engine's own instruments.

use super::*;
use prowave_instruments::{CONTROL_OUT_CHANNEL, NOTE_OUT_CHANNEL, PITCH_BEND, PRESSURE};
use std::sync::Arc;

const RATE: u32 = 48_000;

struct Rig {
    core: EngineCore,
    tx: Producer<Command>,
}

impl Rig {
    fn new() -> Self {
        let (tx, rx) = rtrb::RingBuffer::new(64);
        let (gtx, grx) = rtrb::RingBuffer::new(64);
        // The replaced state is kept until the test ends.
        std::mem::forget(grx);
        Self {
            core: EngineCore::new(RATE, rx, gtx, Arc::new(Shared::new())),
            tx,
        }
    }

    fn send(&mut self, command: Command) {
        assert!(self.tx.push(command).is_ok());
    }

    /// Renders `secs` of the left side, checking that nothing is allocated.
    fn render(&mut self, secs: f32) -> Vec<f32> {
        let mut out = Vec::with_capacity((secs * RATE as f32) as usize + 256);
        let mut block = [0.0f32; 512];
        while out.len() < (secs * RATE as f32) as usize {
            let core = &mut self.core;
            assert_no_alloc::assert_no_alloc(|| core.process(&mut block));
            out.extend(block.chunks(2).map(|f| f[0]));
        }
        out
    }

    fn live(&mut self, number: u8, value: u16) {
        self.send(Command::LiveControl {
            track: 0,
            number,
            value,
        });
    }

    fn play(&mut self, notes: Vec<NoteEvent>, controls: Vec<ControlEvent>) {
        let song = Song::new(notes, vec![TrackMix::default()]).with_controls(controls);
        self.send(Command::SetSong(Box::new(song)));
        self.send(Command::Play);
    }
}

fn note(pitch: u8, beats: f64) -> NoteEvent {
    NoteEvent {
        start_beat: 0.0,
        end_beat: beats,
        pitch,
        vel: 100,
        track: 0,
    }
}

fn control(beat: f64, number: u8, value: u16) -> ControlEvent {
    ControlEvent {
        beat,
        track: 0,
        number,
        value,
    }
}

/// The controls that start a note on member `chan` with a bend of `semitones`.
fn member_note(pitch: u8, chan: u8, semitones: f32) -> [ControlEvent; 3] {
    let bend = (8192.0 + semitones / 48.0 * 8192.0).round() as u16;
    [
        control(
            0.0,
            NOTE_OUT_CHANNEL,
            u16::from(pitch) << 8 | u16::from(chan),
        ),
        control(0.0, CONTROL_OUT_CHANNEL, u16::from(chan)),
        control(0.0, PITCH_BEND, bend),
    ]
}

/// The level of `x` at `hz`.
fn level(x: &[f32], hz: f32) -> f32 {
    let (mut re, mut im) = (0f64, 0f64);
    for (i, v) in x.iter().enumerate() {
        let w = f64::from(std::f32::consts::TAU * hz * i as f32 / RATE as f32);
        re += f64::from(*v) * w.cos();
        im += f64::from(*v) * w.sin();
    }
    (2.0 * (re * re + im * im).sqrt() / x.len().max(1) as f64) as f32
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

const A4: f32 = 440.0;
const A5: f32 = 880.0;
const E4: f32 = 329.63;

/// Whether A4 bent up an octave sounds at A5 while E4 beside it stays where it was.
fn assert_one_note_bent(x: &[f32]) {
    assert!(level(x, A5) > level(x, A4) * 4.0, "bent: {}", level(x, A5));
    assert!(
        level(x, E4) > level(x, E4 * 2.0) * 2.0,
        "the other note moved"
    );
    assert!(level(x, E4) > 0.005);
}

fn two_notes_one_bent(rig: &mut Rig) {
    let mut controls = member_note(69, 1, 12.0).to_vec();
    controls.extend(member_note(64, 2, 0.0));
    rig.play(vec![note(69, 8.0), note(64, 8.0)], controls);
}

#[test]
fn a_built_in_synth_patch_bends_one_member_note_of_a_chord() {
    let mut rig = Rig::new();
    two_notes_one_bent(&mut rig);
    let x = rig.render(0.6).split_off(9_600);
    assert_one_note_bent(&x);
}

fn sine_player() -> Box<SfPlayer> {
    let Ok(bank) = crate::soundfont::SoundFontBank::load(&crate::soundfont::test_font::sine_font())
    else {
        panic!("the test SoundFont loads");
    };
    let Some(preset) = bank.presets().first().cloned() else {
        panic!("a preset");
    };
    let Ok(player) = SfPlayer::new(&bank, &preset, RATE as f32) else {
        panic!("a player");
    };
    Box::new(player)
}

#[test]
fn a_soundfont_bends_one_member_note_of_a_chord() {
    let mut rig = Rig::new();
    rig.send(Command::SetTrackSoundFont {
        track: 0,
        player: Some(sine_player()),
    });
    two_notes_one_bent(&mut rig);
    let x = rig.render(0.6).split_off(9_600);
    assert_one_note_bent(&x);
}

#[test]
fn an_instrument_bends_one_member_note_while_it_sounds() {
    use prowave_instruments::{create, defaults, Kind};
    let mut rig = Rig::new();
    let es2 = create(Kind::Es2, &defaults(Kind::Es2), None, RATE as f32);
    rig.send(Command::SetTrackSoundFont {
        track: 0,
        player: Some(Box::new(SfPlayer::instrument(es2))),
    });
    // The bend arrives after the note has started.
    let mut controls = member_note(69, 1, 0.0).to_vec();
    controls.push(control(1.0, CONTROL_OUT_CHANNEL, 1));
    controls.push(control(1.0, PITCH_BEND, 10_240));
    rig.play(vec![note(69, 8.0)], controls);
    let x = rig.render(1.2);
    let (before, after) = (&x[4_800..24_000], &x[28_800..]);
    // ES2's lowest oscillator plays an octave down: it moves from 220 Hz to 440 Hz.
    assert!(level(before, A4 / 2.0) > 0.01);
    assert!(level(after, A4 / 2.0) < level(before, A4 / 2.0) / 20.0);
    assert!(level(after, A5 * 2.0) > level(before, A5 * 2.0) * 1.5);
}

#[test]
fn member_pressure_is_heard_and_the_tracks_own_wheel_bends_every_note() {
    let mut rig = Rig::new();
    rig.send(Command::NoteOn {
        pitch: 69,
        vel: 100,
        track: 0,
    });
    let soft = rms(&rig.render(0.3).split_off(4_800));
    // The note was not a member note, so member pressure leaves it alone.
    rig.live(CONTROL_OUT_CHANNEL, 1);
    rig.live(PRESSURE, 127);
    let same = rms(&rig.render(0.2).split_off(4_800));
    assert!((same / soft - 1.0).abs() < 0.2, "{same} {soft}");
    rig.live(NOTE_OUT_CHANNEL, 69 << 8 | 1);
    rig.send(Command::NoteOn {
        pitch: 69,
        vel: 100,
        track: 0,
    });
    rig.send(Command::NoteOffTrack {
        pitch: 64,
        track: 0,
    });
    let hard = rms(&rig.render(0.3).split_off(4_800));
    assert!(hard > soft * 1.6, "{hard} {soft}");
    // The wheel of the track's own channel: two semitones.
    rig.live(PITCH_BEND, 16_383);
    let x = rig.render(0.4).split_off(4_800);
    let b4 = A4 * (2.0f32 / 12.0).exp2();
    assert!(level(&x, b4) > level(&x, A4) * 3.0);
}

#[test]
fn the_sustain_pedal_holds_a_built_in_synth_note() {
    let mut rig = Rig::new();
    // Half a second of note with the pedal down until beat 2.
    rig.play(
        vec![note(69, 1.0)],
        vec![control(0.0, 64, 127), control(2.0, 64, 0)],
    );
    let x = rig.render(2.0);
    assert!(rms(&x[36_000..43_200]) > 0.01, "held past its end");
    assert!(rms(&x[72_000..]) < 0.001, "let go with the pedal");

    let mut rig = Rig::new();
    rig.live(64, 127);
    rig.send(Command::NoteOn {
        pitch: 69,
        vel: 100,
        track: 0,
    });
    rig.send(Command::NoteOff { pitch: 69 });
    assert!(rms(&rig.render(0.5).split_off(14_400)) > 0.01);
    rig.live(64, 0);
    assert!(rms(&rig.render(1.0).split_off(36_000)) < 0.001);
}

#[test]
fn volume_and_expression_controllers_turn_a_built_in_synth_down() {
    let mut rig = Rig::new();
    rig.send(Command::NoteOn {
        pitch: 69,
        vel: 100,
        track: 0,
    });
    let full = rms(&rig.render(0.3).split_off(4_800));
    rig.live(11, 64);
    let less = rms(&rig.render(0.3).split_off(4_800));
    assert!((less / full - 0.254).abs() < 0.05, "{less} {full}");
    rig.live(7, 0);
    assert_eq!(rms(&rig.render(0.2).split_off(4_800)), 0.0);
}

#[test]
fn the_sampler_electric_piano_and_deepwater_bend_a_member_note() {
    use crate::sampler::{defaults, SampleData, Sampler, Zone};
    let secs = |hz: f32| {
        let frames = (0..RATE)
            .map(|i| {
                let v = (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin() * 0.5;
                [v, v]
            })
            .collect();
        Arc::new(SampleData::new(frames, RATE))
    };
    let mut zone = Zone::new(secs(A4));
    zone.root_key = 69;
    let players = [
        SfPlayer::sampler(Sampler::new(vec![zone], RATE as f32, defaults())),
        SfPlayer::electric_piano(crate::epiano::defaults(), RATE as f32),
    ];
    for player in players {
        let mut rig = Rig::new();
        rig.send(Command::SetTrackSoundFont {
            track: 0,
            player: Some(Box::new(player)),
        });
        rig.play(vec![note(69, 8.0)], member_note(69, 3, 12.0).to_vec());
        let x = rig.render(0.5).split_off(4_800);
        assert!(level(&x, A5) > level(&x, A4) * 3.0, "{}", level(&x, A5));
    }
    let (mut deep, errors) = crate::deepwater::Deepwater::new(&Default::default(), RATE);
    assert!(errors.is_empty(), "{errors:?}");
    deep.note_on(33, 100);
    let render = |d: &mut crate::deepwater::Deepwater| -> Vec<f32> {
        (0..24_000).map(|_| d.render().0).collect()
    };
    let before = render(&mut deep);
    deep.express(
        33,
        prowave_instruments::NoteExpression {
            bend: 12.0,
            ..Default::default()
        },
    );
    let after = render(&mut deep);
    assert!(level(&before, 55.0) > level(&before, 110.0));
    assert!(level(&after, 110.0) > level(&after, 55.0) * 3.0);
}
