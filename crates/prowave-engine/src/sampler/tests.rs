use super::*;
use std::sync::Arc;

const SR: f32 = 48_000.0;

/// A sine of `hz` at 48 kHz, `secs` long, as a sample.
fn sine(hz: f32, secs: f32) -> Arc<SampleData> {
    let n = (secs * SR) as usize;
    Arc::new(SampleData::new(
        (0..n)
            .map(|i| {
                let v = (std::f32::consts::TAU * hz * i as f32 / SR).sin() * 0.8;
                [v, v]
            })
            .collect(),
        SR as u32,
    ))
}

/// A sample that is a constant `level`.
fn flat(level: f32, secs: f32) -> Arc<SampleData> {
    Arc::new(SampleData::new(
        vec![[level, level]; (secs * SR) as usize],
        SR as u32,
    ))
}

fn render(s: &mut Sampler, secs: f32) -> Vec<f32> {
    (0..(secs * SR) as usize).map(|_| s.render().0).collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// The frequency (in 1 Hz steps in `lo..hi`) where `x` is strongest.
fn peak_hz(x: &[f32], lo: f32, hi: f32) -> f32 {
    let mut best = (0.0, lo);
    let mut f = lo;
    while f <= hi {
        let (mut re, mut im) = (0f64, 0f64);
        for (i, v) in x.iter().enumerate() {
            let w = f64::from(std::f32::consts::TAU * f * i as f32 / SR);
            re += f64::from(*v) * w.cos();
            im += f64::from(*v) * w.sin();
        }
        let m = (re * re + im * im).sqrt();
        if m > best.0 {
            best = (m, f);
        }
        f += 1.0;
    }
    best.1
}

fn one(zone: Zone) -> Sampler {
    Sampler::new(vec![zone], SR, defaults())
}

#[test]
fn a_note_plays_the_sample_at_its_root_and_other_keys_transpose_it() {
    let mut zone = Zone::new(sine(440.0, 2.0));
    zone.root_key = 69;
    let mut s = one(zone);
    s.note_on(69, 100);
    let x = render(&mut s, 0.5);
    assert!((peak_hz(&x[2_000..], 420.0, 460.0) - 440.0).abs() < 2.0);
    // An octave up plays twice as fast; a fifth down is two thirds.
    let mut s2 = one({
        let mut z = Zone::new(sine(440.0, 2.0));
        z.root_key = 69;
        z
    });
    s2.note_on(81, 100);
    let x = render(&mut s2, 0.5);
    assert!((peak_hz(&x[2_000..], 860.0, 900.0) - 880.0).abs() < 3.0);
    let mut s3 = one({
        let mut z = Zone::new(sine(440.0, 2.0));
        z.root_key = 69;
        z
    });
    s3.note_on(62, 100);
    let x = render(&mut s3, 0.5);
    let want = 440.0 * 2f32.powf(-7.0 / 12.0);
    assert!(
        (peak_hz(&x[2_000..], 270.0, 320.0) - want).abs() < 2.0,
        "want {want}"
    );
}

#[test]
fn a_zone_that_does_not_track_the_keyboard_plays_one_pitch_on_every_key() {
    let mut z = Zone::new(sine(440.0, 2.0));
    z.root_key = 69;
    z.pitch_track = false;
    let mut s = one(z);
    s.note_on(93, 100);
    let x = render(&mut s, 0.5);
    assert!((peak_hz(&x[2_000..], 420.0, 460.0) - 440.0).abs() < 2.0);
}

#[test]
fn tuning_a_zone_in_cents_shifts_the_pitch_and_a_sample_at_another_rate_still_plays_in_tune() {
    let mut zone = Zone::new(sine(440.0, 2.0));
    zone.root_key = 69;
    zone.tune_cents = 100.0; // one semitone up
    let mut s = one(zone);
    s.note_on(69, 100);
    let x = render(&mut s, 0.5);
    let want = 440.0 * 2f32.powf(1.0 / 12.0);
    assert!((peak_hz(&x[2_000..], 440.0, 490.0) - want).abs() < 2.0);
    // A 22.05 kHz recording of 440 Hz plays at 440 Hz on a 48 kHz project.
    let half: Vec<[f32; 2]> = (0..44_100)
        .map(|i| {
            let v = (std::f32::consts::TAU * 440.0 * i as f32 / 22_050.0).sin() * 0.8;
            [v, v]
        })
        .collect();
    let mut z = Zone::new(Arc::new(SampleData::new(half, 22_050)));
    z.root_key = 69;
    let mut s = one(z);
    s.note_on(69, 100);
    let x = render(&mut s, 0.5);
    assert!((peak_hz(&x[2_000..], 420.0, 460.0) - 440.0).abs() < 2.0);
}

#[test]
fn key_and_velocity_ranges_pick_the_zones_and_overlapping_zones_layer() {
    let mut low = Zone::new(flat(0.2, 1.0));
    low.key_low = 0;
    low.key_high = 59;
    let mut high = Zone::new(flat(0.2, 1.0));
    high.key_low = 60;
    high.key_high = 127;
    high.vel_low = 100;
    let mut s = Sampler::new(vec![low, high], SR, defaults());
    let level = |s: &mut Sampler, key, vel| {
        s.all_notes_off();
        render(s, 0.2);
        s.note_on(key, vel);
        rms(&render(s, 0.1))
    };
    assert!(
        level(&mut s, 40, 100) > 0.01,
        "the low zone answers a low key"
    );
    assert!(
        level(&mut s, 70, 120) > 0.01,
        "the high zone answers a hard high key"
    );
    assert!(
        level(&mut s, 70, 60) < 1e-6,
        "no zone answers a soft high key"
    );
    // Two zones on the same key and velocity play together: twice the level.
    let a = Zone::new(flat(0.1, 1.0));
    let mut one_zone = Sampler::new(vec![a.clone()], SR, defaults());
    let mut two_zones = Sampler::new(vec![a.clone(), a], SR, defaults());
    one_zone.note_on(60, 127);
    two_zones.note_on(60, 127);
    let (o, t) = (
        rms(&render(&mut one_zone, 0.1)),
        rms(&render(&mut two_zones, 0.1)),
    );
    assert!((t / o - 2.0).abs() < 0.05, "{t} vs {o}");
}

#[test]
fn velocity_sets_the_level_and_a_zones_volume_and_pan_place_it() {
    let mut s = one(Zone::new(flat(0.5, 1.0)));
    s.note_on(60, 127);
    let hard = rms(&render(&mut s, 0.1));
    let mut s = one(Zone::new(flat(0.5, 1.0)));
    s.note_on(60, 30);
    let soft = rms(&render(&mut s, 0.1));
    assert!(hard > soft * 4.0, "{hard} vs {soft}");
    let mut z = Zone::new(flat(0.5, 1.0));
    z.pan = -1.0;
    z.volume_db = -6.0;
    let mut s = one(z);
    s.note_on(60, 127);
    let (mut l, mut r) = (0f32, 0f32);
    for _ in 0..4_800 {
        let (a, b) = s.render();
        l += a.abs();
        r += b.abs();
    }
    assert!(r < l * 0.01, "panned left: {l} vs {r}");
    let mut full = one(Zone::new(flat(0.5, 1.0)));
    full.note_on(60, 127);
    let (fl, fr) = full.render();
    assert!((fl - fr).abs() < 1e-6, "centre is equal on both sides");
}

#[test]
fn a_plain_sample_ends_and_frees_its_voice_and_a_continuous_loop_goes_on() {
    let mut s = one(Zone::new(sine(440.0, 0.2)));
    s.note_on(60, 100);
    let x = render(&mut s, 0.5);
    assert!(rms(&x[..4_800]) > 0.05);
    assert!(rms(&x[(0.3 * SR) as usize..]) < 1e-6, "it ended");
    assert_eq!(s.active_voices(), 0);
    let mut z = Zone::new(sine(440.0, 0.2));
    z.loop_mode = LoopMode::Continuous;
    let mut s = one(z);
    s.note_on(60, 100);
    let x = render(&mut s, 2.0);
    assert!(
        rms(&x[(1.5 * SR) as usize..]) > 0.05,
        "the loop keeps it going"
    );
    assert_eq!(s.active_voices(), 1);
    // The loop points are honoured: a loop of the second half only.
    let mut z = Zone::new(flat(0.5, 1.0));
    let mut frames = vec![[0.0f32; 2]; 48_000];
    for f in frames.iter_mut().skip(24_000) {
        *f = [0.5, 0.5];
    }
    z.sample = Arc::new(SampleData::new(frames, SR as u32));
    z.loop_mode = LoopMode::Continuous;
    z.loop_start = 24_000;
    z.loop_end = 48_000;
    let mut s = one(z);
    s.note_on(60, 127);
    let x = render(&mut s, 3.0);
    assert!(
        rms(&x[(2.0 * SR) as usize..]) > 0.05,
        "it loops the loud half"
    );
}

#[test]
fn note_off_fades_a_note_but_a_one_shot_plays_on_and_a_sustain_loop_plays_the_tail() {
    let mut z = Zone::new(sine(440.0, 1.0));
    z.release = 0.05;
    z.loop_mode = LoopMode::Continuous;
    let mut s = one(z);
    s.note_on(60, 100);
    render(&mut s, 0.1);
    s.note_off(60);
    let x = render(&mut s, 0.5);
    assert!(
        rms(&x[(0.3 * SR) as usize..]) < 1e-4,
        "released: silent after the release time"
    );
    assert_eq!(s.active_voices(), 0);
    let mut z = Zone::new(sine(440.0, 0.5));
    z.loop_mode = LoopMode::OneShot;
    let mut s = one(z);
    s.note_on(60, 100);
    render(&mut s, 0.05);
    s.note_off(60);
    let x = render(&mut s, 0.2);
    assert!(rms(&x) > 0.05, "a one-shot ignores the key coming up");
    // Sustain: loops while held (a short loop of the first 0.1 s), then plays on to the end.
    let mut z = Zone::new(sine(440.0, 1.0));
    z.loop_mode = LoopMode::Sustain;
    z.loop_start = 0;
    z.loop_end = 4_800;
    z.release = 2.0;
    let mut s = one(z);
    s.note_on(60, 100);
    let held = render(&mut s, 1.5);
    assert!(
        rms(&held[(1.2 * SR) as usize..]) > 0.05,
        "held past the sample's length by the loop"
    );
    s.note_off(60);
    let tail = render(&mut s, 1.0);
    assert!(rms(&tail[..2_400]) > 0.02);
    assert_eq!(
        s.active_voices(),
        0,
        "it played the rest of the sample and ended"
    );
}

#[test]
fn the_envelope_attacks_decays_to_a_sustain_and_the_dials_add_to_it() {
    let mut z = Zone::new(flat(1.0, 3.0));
    z.attack = 0.1;
    z.decay = 0.1;
    z.sustain = 0.5;
    z.loop_mode = LoopMode::Continuous;
    let mut s = Sampler::new(vec![z.clone()], SR, [0.0, 0.0, 60.0]);
    s.note_on(60, 127);
    let x = render(&mut s, 1.0);
    assert!(x[10].abs() < 0.05, "starts at zero ({})", x[10]);
    assert!(
        x[2_400] > 0.3 && x[2_400] < 0.7,
        "half way through the attack ({})",
        x[2_400]
    );
    let held = x[(0.9 * SR) as usize];
    let full = x.iter().cloned().fold(0.0f32, f32::max);
    assert!(
        (held / full - 0.5).abs() < 0.05,
        "sustains at half ({held} of {full})"
    );
    // The Attack dial adds to the zone's own attack: 100 + 400 ms.
    let mut s = Sampler::new(vec![z], SR, [0.0, 400.0, 60.0]);
    s.note_on(60, 127);
    let x = render(&mut s, 0.6);
    assert!(
        x[(0.2 * SR) as usize] < x[(0.45 * SR) as usize],
        "a longer rise"
    );
    // The Level dial scales the output.
    let mut loud = one(Zone::new(flat(0.1, 1.0)));
    let mut quiet = Sampler::new(vec![Zone::new(flat(0.1, 1.0))], SR, [-12.0, 0.0, 60.0]);
    loud.note_on(60, 127);
    quiet.note_on(60, 127);
    let (a, b) = (rms(&render(&mut loud, 0.1)), rms(&render(&mut quiet, 0.1)));
    assert!((a / b - 3.98).abs() < 0.1, "{a} vs {b}");
}

#[test]
fn round_robin_zones_take_turns_for_each_key() {
    let mk = |level: f32, pos: u8| {
        let mut z = Zone::new(flat(level, 0.5));
        z.seq_length = 3;
        z.seq_position = pos;
        z
    };
    let mut s = Sampler::new(vec![mk(0.1, 1), mk(0.2, 2), mk(0.4, 3)], SR, defaults());
    let mut levels = Vec::new();
    for _ in 0..7 {
        s.note_on(60, 127);
        let x = render(&mut s, 0.01);
        levels.push((rms(&x) * 100.0).round() / 100.0);
        s.all_notes_off();
        render(&mut s, 0.3);
    }
    // 0.1, 0.2, 0.4, then round again (the levels are scaled by velocity and the cubic).
    assert!(levels[0] < levels[1] && levels[1] < levels[2], "{levels:?}");
    assert_eq!(levels[0], levels[3]);
    assert_eq!(levels[1], levels[4]);
    assert_eq!(levels[2], levels[5]);
    // Each key has its own count.
    let mut s = Sampler::new(vec![mk(0.1, 1), mk(0.2, 2), mk(0.4, 3)], SR, defaults());
    s.note_on(60, 127);
    let first_60 = rms(&render(&mut s, 0.01));
    s.all_notes_off();
    render(&mut s, 0.3);
    s.note_on(62, 127);
    let first_62 = rms(&render(&mut s, 0.01));
    assert!(
        (first_60 - first_62).abs() < 1e-3,
        "a new key starts at turn one"
    );
}

#[test]
fn a_choke_group_cuts_the_zones_that_are_off_by_it() {
    let mut open = Zone::new(flat(0.3, 3.0));
    open.key_low = 46;
    open.key_high = 46;
    open.off_by = 7;
    open.loop_mode = LoopMode::Continuous;
    let mut closed = Zone::new(flat(0.1, 0.1));
    closed.key_low = 42;
    closed.key_high = 42;
    closed.group = 7;
    let mut s = Sampler::new(vec![open, closed], SR, defaults());
    s.note_on(46, 127);
    assert!(rms(&render(&mut s, 0.2)) > 0.05);
    s.note_on(42, 127);
    render(&mut s, 0.3);
    // The closed hit has ended (0.1 s) and the open one was cut by it.
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn more_notes_than_voices_steal_the_oldest_and_stay_bounded() {
    let mut z = Zone::new(sine(220.0, 5.0));
    z.loop_mode = LoopMode::Continuous;
    let mut s = one(z);
    for k in 30..90u8 {
        s.note_on(k, 127);
        for _ in 0..100 {
            let (l, r) = s.render();
            assert!(l.is_finite() && r.is_finite() && l.abs() <= 4.0);
        }
    }
    assert_eq!(s.active_voices(), VOICES);
}

#[test]
fn broken_zones_and_dials_never_make_nan_or_panic() {
    let mut bad = Zone::new(Arc::new(SampleData::new(Vec::new(), 48_000)));
    bad.key_low = 0;
    let mut loopless = Zone::new(sine(440.0, 0.1));
    loopless.loop_mode = LoopMode::Continuous;
    loopless.loop_start = 100;
    loopless.loop_end = 50; // backwards
    let mut weird = Zone::new(sine(440.0, 0.1));
    weird.tune_cents = f32::NAN;
    weird.volume_db = f32::INFINITY;
    weird.pan = f32::NAN;
    weird.attack = f32::NAN;
    weird.sustain = f32::INFINITY;
    weird.start = 99_999_999;
    weird.end = 5;
    let mut outside = Zone::new(sine(440.0, 0.1));
    outside.end = 99_999_999;
    outside.loop_mode = LoopMode::Sustain;
    outside.loop_end = 99_999_999;
    for bad_dials in [[f32::NAN; PARAMS], [1e30; PARAMS], [-1e30; PARAMS]] {
        let mut s = Sampler::new(
            vec![
                bad.clone(),
                loopless.clone(),
                weird.clone(),
                outside.clone(),
            ],
            f32::NAN,
            bad_dials,
        );
        for k in [0u8, 60, 127, 200] {
            s.note_on(k, if k % 2 == 0 { 0 } else { 255 });
        }
        for _ in 0..20_000 {
            let (l, r) = s.render();
            assert!(l.is_finite() && r.is_finite());
        }
        s.note_off(60);
        s.all_notes_off();
    }
    // No zones: silence.
    let mut empty = Sampler::new(Vec::new(), SR, defaults());
    empty.note_on(60, 100);
    assert_eq!(empty.render(), (0.0, 0.0));
}

#[test]
fn rendering_and_playing_notes_do_not_allocate() {
    let mut z = Zone::new(sine(440.0, 1.0));
    z.loop_mode = LoopMode::Continuous;
    z.seq_length = 2;
    let mut s = one(z);
    assert_no_alloc::assert_no_alloc(|| {
        for k in 40..80u8 {
            s.note_on(k, 100);
        }
        for _ in 0..4_800 {
            s.render();
        }
        s.note_off(50);
        s.all_notes_off();
        s.set_params(defaults());
    });
}

#[test]
fn dials_are_clamped_and_named() {
    assert_eq!(clamp([f32::NAN; PARAMS]), defaults());
    assert_eq!(clamp([99.0, 99_999.0, -5.0]), [12.0, 2000.0, 0.0]);
    assert_eq!(DIALS[dial::RELEASE].name, "Release");
}
