//! Sample pads (each a Quick Sampler), choking, and the allocation check of the whole machine.

use std::sync::Arc;

use super::*;
use crate::sampler::{defaults, LoopMode, Zone};

const SR: f32 = 48_000.0;

/// Half a second at 0.5.
fn tone() -> Arc<SampleData> {
    Arc::new(SampleData::new(vec![[0.5, 0.5]; 24_000], SR as u32))
}

fn sampler(zones: Vec<Zone>, key: u8) -> Option<PadSampler> {
    Some(PadSampler {
        sampler: Box::new(Sampler::new(zones, SR, defaults())),
        key,
    })
}

fn zone(key: u8) -> Zone {
    let mut z = Zone::new(tone());
    z.root_key = key;
    z
}

/// A machine whose pad 1 (key 37) is a Quick Sampler with `zones`.
fn machine(zones: Vec<Zone>, edit: impl FnOnce(&mut PadSettings)) -> DrumMachine {
    let mut pads = default_kit();
    pads[1] = PadKind::Sample.settings();
    edit(&mut pads[1]);
    let mut samplers: [Option<PadSampler>; PADS] = std::array::from_fn(|_| None);
    samplers[1] = sampler(zones, 37);
    DrumMachine::new(pads, samplers, SR)
}

/// How long the machine sounds after a note on `key`, in seconds.
fn length(m: &mut DrumMachine, key: u8) -> f32 {
    m.note_on(key, 127);
    seconds(m)
}

fn seconds(m: &mut DrumMachine) -> f32 {
    let mut last = 0;
    for i in 0..48_000 {
        if m.render().0.abs() > 1e-3 {
            last = i;
        }
    }
    last as f32 / SR
}

#[test]
fn a_sample_pad_plays_its_quick_sampler_and_tune_moves_it() {
    let len = length(&mut machine(vec![zone(37)], |_| {}), 37);
    assert!((len - 0.5).abs() < 0.02, "plays its 0.5 s once ({len})");
    // An octave up plays twice as fast: half as long.
    let len = length(&mut machine(vec![zone(37)], |s| s.tune = 12.0), 37);
    assert!((len - 0.25).abs() < 0.02, "{len}");
    // A live change of Tune works on the next hit.
    let mut m = machine(vec![zone(37)], |_| {});
    let mut s = m.pads()[1];
    s.tune = 12.0;
    m.set_pad(1, s);
    assert!((length(&mut m, 37) - 0.25).abs() < 0.02);
    assert_eq!(m.active_voices(), 0);
}

#[test]
fn a_sample_pad_with_no_quick_sampler_is_silent_and_takes_no_voice() {
    let mut pads = default_kit();
    pads[1] = PadKind::Sample.settings();
    let mut m = DrumMachine::new(pads, std::array::from_fn(|_| None), SR);
    m.note_on(37, 127);
    assert_eq!(m.active_voices(), 0);
}

#[test]
fn the_pads_key_is_the_sound_as_it_is_and_the_pads_keyboard_pitches_it() {
    // The pad plays at the key its sample is rooted on; its own keyboard reaches other keys.
    let mut m = machine(vec![zone(37)], |_| {});
    m.pad_note_on(1, 49, 127);
    let up = seconds(&mut m);
    assert!((up - 0.25).abs() < 0.02, "{up}");
}

#[test]
fn a_gated_quick_sampler_stops_with_the_key() {
    let mut z = zone(37);
    z.loop_mode = LoopMode::Continuous;
    (z.loop_start, z.loop_end) = (0, 24_000);
    let mut m = machine(vec![z], |_| {});
    m.note_on(37, 127);
    for _ in 0..48_000 {
        m.render();
    }
    assert_eq!(m.active_voices(), 1, "it loops while the key is held");
    m.note_off(37);
    for _ in 0..4_800 {
        m.render();
    }
    assert_eq!(m.active_voices(), 0);
}

#[test]
fn a_choke_group_cuts_a_quick_sampler_and_is_cut_by_one() {
    // Pad 1 in the hats' group: a closed hat cuts it.
    let mut m = machine(vec![zone(37)], |s| s.choke = 1);
    let mut channels = [NO_CHANNEL; PADS];
    channels[1] = 5;
    m.set_channels(channels);
    m.note_on(37, 127);
    for _ in 0..2_400 {
        m.render();
    }
    m.note_on(42, 127);
    let mut last = 0;
    for i in 0..24_000 {
        m.render();
        if m.channel_frames().any(|(_, l, _)| l.abs() > 1e-3) {
            last = i;
        }
    }
    assert!(last < 1_200, "cut within a few milliseconds ({last})");
    // And it cuts a ringing open hat.
    let mut m = machine(vec![zone(37)], |s| s.choke = 1);
    m.note_on(46, 127);
    for _ in 0..2_400 {
        m.render();
    }
    m.note_on(37, 127);
    for _ in 0..4_800 {
        m.render();
    }
    assert_eq!(m.active_voices(), 1, "only the sample is left");
}

#[test]
fn rendering_hitting_and_tuning_pads_do_not_allocate() {
    let mut m = machine(vec![zone(37)], |s| s.choke = 1);
    let mut channels = [NO_CHANNEL; PADS];
    channels[0] = 3;
    channels[1] = 4;
    assert_no_alloc::assert_no_alloc(|| {
        m.set_channels(channels);
        for key in 36..52u8 {
            m.note_on(key, 100);
        }
        for _ in 0..4_800 {
            m.render();
            for _ in m.channel_frames() {}
        }
        m.set_pad(2, PadKind::Clap.settings());
        m.set_pad_sampler(1, defaults(), Default::default());
        m.pad_note_on(1, 50, 90);
        m.pad_note_off(1, 50);
        m.pad_controller(1, 64, 127);
        m.controller(128, 9_000);
        m.note_off(36);
        m.all_notes_off();
        m.render();
    });
}
