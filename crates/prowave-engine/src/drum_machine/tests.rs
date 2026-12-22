use std::f32::consts::TAU;

use super::*;

const SR: f32 = 48_000.0;

fn kit() -> DrumMachine {
    DrumMachine::new(default_kit(), std::array::from_fn(|_| None), SR)
}

fn render(m: &mut DrumMachine, secs: f32) -> Vec<f32> {
    (0..(secs * SR) as usize).map(|_| m.render().0).collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// How long until the output stays under 1e-3, in seconds (0 for silence from the start).
fn length(x: &[f32]) -> f32 {
    x.iter()
        .rposition(|v| v.abs() > 1e-3)
        .map_or(0.0, |i| i as f32 / SR)
}

/// The level of `x` at `hz`.
fn bin(x: &[f32], hz: f32) -> f32 {
    let (mut re, mut im) = (0f64, 0f64);
    for (i, v) in x.iter().enumerate() {
        let w = f64::from(TAU * hz * i as f32 / SR);
        re += f64::from(*v) * w.cos();
        im += f64::from(*v) * w.sin();
    }
    ((re * re + im * im).sqrt() / x.len() as f64) as f32
}

/// The first difference weighs the highs: its level over the plain level.
fn brightness(x: &[f32]) -> f32 {
    let d: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
    rms(&d) / rms(x).max(1e-9)
}

fn hit(kind: PadKind, f: impl Fn(&mut PadSettings)) -> Vec<f32> {
    let mut pads = default_kit();
    pads[0] = kind.settings();
    f(&mut pads[0]);
    let mut m = DrumMachine::new(pads, std::array::from_fn(|_| None), SR);
    m.note_on(36, 127);
    render(&mut m, 6.0)
}

#[test]
fn it_is_silent_until_a_pad_is_hit_and_only_the_48_keys_are_pads() {
    let mut m = kit();
    assert!(render(&mut m, 0.1).iter().all(|x| *x == 0.0));
    for key in [0u8, 35, 84, 127] {
        m.note_on(key, 127);
        assert_eq!(m.active_voices(), 0, "key {key}");
    }
    for key in 36..=51u8 {
        m.note_on(key, 127);
    }
    assert_eq!(m.active_voices(), 16);
    assert_eq!(
        (pad_of(36), pad_of(83), pad_of(84), key_of(0), key_of(47)),
        (Some(0), Some(47), None, 36, 83)
    );
    // Drums ignore the key coming up.
    m.note_off(36);
    assert_eq!(m.active_voices(), 16);
}

#[test]
fn every_synthesized_drum_sounds_decays_to_silence_and_has_head_room() {
    for kind in PadKind::ALL
        .into_iter()
        .filter(|k| !matches!(k, PadKind::Sample | PadKind::Empty))
    {
        let x = hit(kind, |_| {});
        let peak = x.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.15 && peak < 1.5, "{kind:?} peaks at {peak}");
        assert!(x.iter().all(|v| v.is_finite()), "{kind:?}");
        let len = length(&x);
        assert!(len > 0.01 && len < 5.0, "{kind:?} lasts {len} s");
        assert!(rms(&x[(5.5 * SR) as usize..]) < 1e-3, "{kind:?} has ended");
        // No DC left behind.
        let mean = x.iter().sum::<f32>() / x.len() as f32;
        assert!(mean.abs() < 0.01, "{kind:?} DC {mean}");
    }
}

#[test]
fn the_kick_is_low_falls_in_pitch_and_tune_moves_it_an_octave() {
    let x = hit(PadKind::Kick, |_| {});
    let low = [40.0, 50.0, 60.0, 80.0]
        .iter()
        .map(|f| bin(&x[2_400..24_000], *f))
        .fold(0.0, f32::max);
    let high = bin(&x[2_400..24_000], 2_000.0);
    assert!(low > high * 20.0, "mostly low: {low} vs {high}");
    let up = hit(PadKind::Kick, |s| s.tune = 12.0);
    let at = |x: &[f32], lo: f32, hi: f32| {
        (lo as i32..hi as i32)
            .step_by(2)
            .map(|f| (bin(&x[4_800..24_000], f as f32), f))
            .fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a })
            .1
    };
    let (base, octave) = (at(&x, 30.0, 90.0), at(&up, 60.0, 180.0));
    assert!(octave as f32 > base as f32 * 1.7, "{base} -> {octave}");
}

#[test]
fn hats_and_snares_are_bright_and_a_kick_is_not_and_open_rings_longer_than_closed() {
    let kick = brightness(&hit(PadKind::Kick, |_| {}));
    let snare = brightness(&hit(PadKind::Snare, |_| {}));
    let hat = brightness(&hit(PadKind::ClosedHat, |_| {}));
    assert!(hat > snare && snare > kick * 3.0, "{kick} {snare} {hat}");
    let closed = length(&hit(PadKind::ClosedHat, |_| {}));
    let open = length(&hit(PadKind::OpenHat, |_| {}));
    assert!(open > closed * 3.0, "{open} vs {closed}");
    // The snare's Tone mixes in more noise: brighter.
    let dull = brightness(&hit(PadKind::Snare, |s| s.tone = 0.0));
    let snappy = brightness(&hit(PadKind::Snare, |s| s.tone = 1.0));
    assert!(snappy > dull * 1.3, "{dull} vs {snappy}");
}

#[test]
fn decay_stretches_a_drum_velocity_and_level_scale_it_and_pan_places_it() {
    let short = length(&hit(PadKind::Tom, |s| s.decay = 0.5));
    let long = length(&hit(PadKind::Tom, |s| s.decay = 2.0));
    assert!(long > short * 2.5, "{long} vs {short}");
    let level = |vel: u8, db: f32| {
        let mut pads = default_kit();
        pads[0].level_db = db;
        let mut m = DrumMachine::new(pads, std::array::from_fn(|_| None), SR);
        m.note_on(36, vel);
        rms(&render(&mut m, 0.3))
    };
    assert!(level(127, 0.0) > level(40, 0.0) * 3.0);
    assert!((level(127, 0.0) / level(127, -6.0) - 2.0).abs() < 0.1);
    let mut pads = default_kit();
    pads[2].pan = 1.0;
    let mut m = DrumMachine::new(pads, std::array::from_fn(|_| None), SR);
    m.note_on(38, 127);
    let (mut l, mut r) = (0f32, 0f32);
    for _ in 0..9_600 {
        let (a, b) = m.render();
        l += a.abs();
        r += b.abs();
    }
    assert!(l < r * 0.01, "panned right: {l} vs {r}");
}

#[test]
fn a_closed_hat_chokes_an_open_one_and_other_groups_are_left_alone() {
    let mut m = kit(); // 42 closed and 46 open are both in choke group 1
    m.note_on(46, 127);
    render(&mut m, 0.1);
    assert!(m.active_voices() >= 1);
    m.note_on(42, 127);
    render(&mut m, 0.3);
    // The open hat was cut within a few milliseconds; the closed one rings only 35 ms.
    assert_eq!(m.active_voices(), 0);
    // A kick (no group) is not cut by a hat.
    let mut m = kit();
    m.note_on(36, 127);
    render(&mut m, 0.05);
    m.note_on(42, 127);
    render(&mut m, 0.1);
    assert!(m.active_voices() >= 1, "the kick still rings");
    // Without a group the open hat rings on.
    let mut pads = default_kit();
    pads[6].choke = 0;
    pads[10].choke = 0;
    let mut m = DrumMachine::new(pads, std::array::from_fn(|_| None), SR);
    m.note_on(46, 127);
    render(&mut m, 0.05);
    m.note_on(42, 127);
    render(&mut m, 0.15);
    assert!(m.active_voices() >= 1);
}

fn click_sample(frames: usize) -> Arc<SampleData> {
    let v: Vec<[f32; 2]> = (0..frames)
        .map(|i| if i < 200 { [0.6, 0.6] } else { [0.3, 0.3] })
        .collect();
    Arc::new(SampleData::new(v, 48_000))
}

#[test]
fn a_sample_pad_plays_its_sample_once_tune_decay_and_tone_shape_it_and_no_sample_is_silent() {
    let mut pads = default_kit();
    pads[1] = PadKind::Sample.settings();
    let mut samples: [Option<Arc<SampleData>>; PADS] = std::array::from_fn(|_| None);
    samples[1] = Some(click_sample(24_000));
    let mut m = DrumMachine::new(pads, samples.clone(), SR);
    m.note_on(37, 127);
    let x = render(&mut m, 1.0);
    assert!(rms(&x[..4_800]) > 0.1);
    let len = length(&x);
    assert!((len - 0.5).abs() < 0.02, "plays its 0.5 s once ({len})");
    assert_eq!(m.active_voices(), 0);
    // An octave up plays twice as fast: half as long.
    pads[1].tune = 12.0;
    let mut m = DrumMachine::new(pads, samples.clone(), SR);
    m.note_on(37, 127);
    assert!((length(&render(&mut m, 1.0)) - 0.25).abs() < 0.02);
    // Decay below 1 plays only that part of it.
    pads[1].tune = 0.0;
    pads[1].decay = 0.4;
    let mut m = DrumMachine::new(pads, samples.clone(), SR);
    m.note_on(37, 127);
    assert!((length(&render(&mut m, 1.0)) - 0.2).abs() < 0.02);
    // A dark Tone takes the highs out of it.
    pads[1].decay = 1.0;
    let bright = {
        let mut m = DrumMachine::new(pads, samples.clone(), SR);
        m.note_on(37, 127);
        brightness(&render(&mut m, 0.5))
    };
    pads[1].tone = 0.1;
    let dark = {
        let mut m = DrumMachine::new(pads, samples.clone(), SR);
        m.note_on(37, 127);
        brightness(&render(&mut m, 0.5))
    };
    assert!(dark < bright, "{dark} vs {bright}");
    // A sample pad with no sample plays nothing.
    let mut m = DrumMachine::new(pads, std::array::from_fn(|_| None), SR);
    m.note_on(37, 127);
    assert_eq!(m.active_voices(), 0);
}

#[test]
fn more_hits_than_voices_steal_the_oldest_and_stay_bounded() {
    let mut m = kit();
    for i in 0..60u32 {
        m.note_on(36 + (i % 16) as u8, 127);
        for _ in 0..50 {
            let (l, r) = m.render();
            assert!(l.is_finite() && r.is_finite() && l.abs() <= 4.0);
        }
    }
    assert!(m.active_voices() <= VOICES);
    // All notes off fades everything out.
    m.all_notes_off();
    let x = render(&mut m, 0.3);
    assert!(rms(&x[(0.25 * SR) as usize..]) < 1e-3);
    assert_eq!(m.active_voices(), 0);
}

#[test]
fn settings_are_clamped_and_hostile_ones_never_make_nan() {
    let wild = PadSettings {
        kind: PadKind::Snare,
        tune: f32::NAN,
        decay: f32::INFINITY,
        tone: -9.0,
        level_db: 1e30,
        pan: f32::NAN,
        choke: 200,
        ..PadKind::Snare.settings()
    }
    .clamped();
    assert_eq!(
        (
            wild.tune,
            wild.decay,
            wild.tone,
            wild.level_db,
            wild.pan,
            wild.choke
        ),
        (0.0, 1.0, 0.0, 6.0, 0.0, MAX_CHOKE)
    );
    for kind in PadKind::ALL {
        let mut pads = [kind.settings(); PADS];
        for p in pads.iter_mut() {
            p.tune = f32::NAN;
            p.decay = -5.0;
            p.level_db = f32::NEG_INFINITY;
        }
        let mut m = DrumMachine::new(pads, std::array::from_fn(|_| None), f32::NAN);
        for key in 30..60u8 {
            m.note_on(key, if key % 2 == 0 { 0 } else { 255 });
        }
        for _ in 0..20_000 {
            let (l, r) = m.render();
            assert!(l.is_finite() && r.is_finite());
        }
    }
    // set_pad takes new settings (clamped) and ignores a pad that is not there.
    let mut m = kit();
    let mut s = PadKind::Cowbell.settings();
    s.tune = 99.0;
    m.set_pad(3, s);
    m.set_pad(99, s);
    assert_eq!(
        (m.pads()[3].kind, m.pads()[3].tune),
        (PadKind::Cowbell, 12.0)
    );
}

#[test]
fn the_default_kit_is_the_general_midi_layout_and_kinds_have_names() {
    let kit = default_kit();
    assert_eq!(kit[0].kind, PadKind::Kick);
    assert_eq!(kit[2].kind, PadKind::Snare);
    assert_eq!(kit[3].kind, PadKind::Clap);
    assert_eq!(
        (kit[6].kind, kit[10].kind),
        (PadKind::ClosedHat, PadKind::OpenHat)
    );
    assert_eq!(
        (kit[13].kind, kit[15].kind),
        (PadKind::Cymbal, PadKind::Cymbal)
    );
    assert_eq!(kit[6].choke, kit[10].choke);
    assert!(kit[6].choke > 0);
    for k in PadKind::ALL {
        assert_eq!(PadKind::from_name(k.name()), Some(k));
    }
    assert_eq!(PadKind::from_name("  kick "), Some(PadKind::Kick));
    assert_eq!(PadKind::from_name("tuba"), None);
}

#[test]
fn rendering_hitting_and_tuning_pads_do_not_allocate() {
    let mut pads = default_kit();
    pads[1] = PadKind::Sample.settings();
    let mut samples: [Option<Arc<SampleData>>; PADS] = std::array::from_fn(|_| None);
    samples[1] = Some(click_sample(4_800));
    let mut m = DrumMachine::new(pads, samples, SR);
    assert_no_alloc::assert_no_alloc(|| {
        for key in 36..52u8 {
            m.note_on(key, 100);
        }
        for _ in 0..4_800 {
            m.render();
        }
        m.set_pad(2, PadKind::Clap.settings());
        m.note_off(36);
        m.all_notes_off();
    });
}
