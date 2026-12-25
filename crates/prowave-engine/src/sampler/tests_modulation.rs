use std::sync::Arc;

use super::*;

const SR: f32 = 48_000.0;

fn sine(hz: f32, secs: f32) -> Arc<SampleData> {
    let n = (secs * SR) as usize;
    Arc::new(SampleData::new(
        (0..n)
            .map(|i| {
                let v = (std::f32::consts::TAU * hz * i as f32 / SR).sin() * 0.5;
                [v, v]
            })
            .collect(),
        SR as u32,
    ))
}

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

/// Rising zero crossings a second.
fn pitch(x: &[f32]) -> f32 {
    let n = x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    n as f32 * SR / x.len() as f32
}

/// A looping zone of `sample` rooted at middle C.
fn looped(sample: Arc<SampleData>) -> Zone {
    let mut z = Zone::new(sample);
    z.loop_mode = LoopMode::Continuous;
    z
}

fn with(zone: Zone, settings: SamplerSettings) -> Sampler {
    let mut s = Sampler::new(vec![zone], SR, [0.0, 0.0, 10.0]);
    s.set_settings(settings);
    s
}

fn filtered(mode: FilterMode, cutoff: f32, hz: f32, four_pole: bool) -> f32 {
    let mut set = SamplerSettings::default();
    set.filter.on = true;
    set.filter.mode = mode;
    set.filter.cutoff_hz = cutoff;
    set.filter.four_pole = four_pole;
    set.filter.resonance = 0.3;
    let mut s = with(looped(sine(hz, 1.0)), set);
    s.note_on(60, 127);
    let x = render(&mut s, 0.5);
    rms(&x[10_000..])
}

#[test]
fn the_low_high_and_band_pass_keep_their_part_of_the_spectrum() {
    // The sample's RMS through the centre of the equal-power pan.
    let flat = 0.5 / 2.0;
    let lp_low = filtered(FilterMode::LowPass, 1_000.0, 100.0, false);
    let lp_high = filtered(FilterMode::LowPass, 1_000.0, 10_000.0, false);
    assert!((lp_low / flat - 1.0).abs() < 0.1, "{lp_low}");
    assert!(lp_high < flat * 0.02, "{lp_high}");
    let hp_low = filtered(FilterMode::HighPass, 1_000.0, 100.0, false);
    let hp_high = filtered(FilterMode::HighPass, 1_000.0, 10_000.0, false);
    assert!(hp_low < flat * 0.03, "{hp_low}");
    assert!((hp_high / flat - 1.0).abs() < 0.15, "{hp_high}");
    let bp_centre = filtered(FilterMode::BandPass, 1_000.0, 1_000.0, false);
    let bp_far = filtered(FilterMode::BandPass, 1_000.0, 100.0, false);
    assert!(bp_centre > bp_far * 4.0, "{bp_centre} vs {bp_far}");
    let steep = filtered(FilterMode::LowPass, 1_000.0, 4_000.0, true);
    let gentle = filtered(FilterMode::LowPass, 1_000.0, 4_000.0, false);
    assert!(steep < gentle * 0.25, "24 dB: {steep} vs 12 dB: {gentle}");
}

#[test]
fn a_matrix_slot_moves_the_pitch_with_an_lfo_and_the_via_scales_it() {
    let mut set = SamplerSettings::default();
    set.lfos[0] = LfoSettings {
        shape: LfoShape::Square,
        rate_hz: 2.0,
        delay: 0.0,
        fade: 0.0,
        key_sync: true,
    };
    set.matrix[0] = ModSlot {
        source: ModSource::Lfo1,
        via: ModSource::None,
        dest: ModDest::Pitch,
        amount: 0.5, // 12 semitones
    };
    let mut s = with(looped(sine(440.0, 1.0)), set);
    s.note_on(60, 127);
    let x = render(&mut s, 0.5);
    assert!(
        (pitch(&x[1_000..11_000]) - 880.0).abs() < 25.0,
        "up an octave"
    );
    assert!(
        (pitch(&x[13_000..23_000]) - 220.0).abs() < 25.0,
        "down an octave"
    );
    // Via the wheel: nothing until the wheel is up.
    set.matrix[0].via = ModSource::ModWheel;
    let mut s = with(looped(sine(440.0, 1.0)), set);
    s.note_on(60, 127);
    let x = render(&mut s, 0.25);
    assert!((pitch(&x) - 440.0).abs() < 8.0, "wheel down");
    let mut s = with(looped(sine(440.0, 1.0)), set);
    s.controller(1, 127);
    s.note_on(60, 127);
    let x = render(&mut s, 0.25);
    assert!((pitch(&x[1_000..]) - 880.0).abs() < 25.0, "wheel up");
}

#[test]
fn velocity_opens_the_filter_and_key_position_and_random_reach_their_targets() {
    let mut set = SamplerSettings::default();
    set.filter.on = true;
    set.filter.cutoff_hz = 200.0;
    set.matrix[0] = ModSlot {
        source: ModSource::Velocity,
        via: ModSource::None,
        dest: ModDest::Cutoff,
        amount: 1.0, // 6 octaves at full velocity
    };
    let level = |vel: u8| {
        let mut s = with(looped(sine(3_000.0, 1.0)), set);
        s.note_on(60, vel);
        let x = render(&mut s, 0.2);
        // Without the velocity's own effect on the level.
        rms(&x[2_000..]) / (f32::from(vel) / 127.0).powf(1.6)
    };
    assert!(level(127) > level(20) * 3.0, "{} {}", level(127), level(20));
    // Key position pans: high keys to the right, low to the left.
    let mut set = SamplerSettings::default();
    set.matrix[1] = ModSlot {
        source: ModSource::Key,
        via: ModSource::None,
        dest: ModDest::Pan,
        amount: 1.0,
    };
    let sides = |key: u8| {
        let mut z = looped(flat(0.2, 1.0));
        z.pitch_track = false;
        let mut s = with(z, set);
        s.note_on(key, 127);
        let (mut l, mut r) = (0.0, 0.0);
        for _ in 0..4_800 {
            let (a, b) = s.render();
            l += a.abs();
            r += b.abs();
        }
        (l, r)
    };
    let (l, r) = sides(108);
    assert!(r > l * 3.0, "{l} {r}");
    let (l, r) = sides(12);
    assert!(l > r * 3.0, "{l} {r}");
    // Random: the notes of one key are not all the same level.
    let mut set = SamplerSettings::default();
    set.matrix[2] = ModSlot {
        source: ModSource::Random,
        via: ModSource::None,
        dest: ModDest::Volume,
        amount: 0.5,
    };
    let mut s = with(looped(flat(0.1, 1.0)), set);
    let mut levels = Vec::new();
    for _ in 0..4 {
        s.note_on(60, 100);
        levels.push(rms(&render(&mut s, 0.05)));
        s.all_notes_off();
        render(&mut s, 0.5);
    }
    assert!(
        levels.windows(2).any(|w| (w[0] - w[1]).abs() > 0.005),
        "{levels:?}"
    );
}

#[test]
fn envelope_two_sweeps_the_cutoff_down_and_an_lfo_waits_and_fades_in() {
    let mut set = SamplerSettings::default();
    set.filter.on = true;
    set.filter.cutoff_hz = 100.0;
    set.env2 = EnvSettings {
        hold: 0.0,
        attack: 0.0,
        decay: 0.1,
        sustain: 0.0,
        release: 0.1,
    };
    set.matrix[0] = ModSlot {
        source: ModSource::Env2,
        via: ModSource::None,
        dest: ModDest::Cutoff,
        amount: 1.0,
    };
    let mut s = with(looped(sine(2_000.0, 1.0)), set);
    s.note_on(60, 127);
    let x = render(&mut s, 0.6);
    assert!(
        rms(&x[200..3_000]) > rms(&x[20_000..]) * 5.0,
        "the filter closes"
    );
    // A delayed, faded LFO on the level leaves the start alone.
    let mut set = SamplerSettings::default();
    set.lfos[1] = LfoSettings {
        shape: LfoShape::Square,
        rate_hz: 10.0,
        delay: 0.2,
        fade: 0.1,
        key_sync: true,
    };
    set.matrix[0] = ModSlot {
        source: ModSource::Lfo2,
        via: ModSource::None,
        dest: ModDest::Volume,
        amount: 0.5,
    };
    let mut s = with(looped(flat(0.1, 1.0)), set);
    s.note_on(60, 127);
    let x = render(&mut s, 0.8);
    let spread = |x: &[f32]| {
        x.iter().cloned().fold(0.0f32, f32::max) / x.iter().cloned().fold(1.0f32, f32::min)
    };
    assert!(spread(&x[100..9_000]) < 1.05, "quiet during the delay");
    assert!(spread(&x[20_000..30_000]) > 2.0, "then it moves");
}

#[test]
fn sample_start_and_the_other_lfo_shapes_and_lfo_rate_work() {
    // A sample that is silent in its first half.
    let mut frames = vec![[0.0f32; 2]; 48_000];
    for f in frames.iter_mut().skip(16_000) {
        *f = [0.4, 0.4];
    }
    let zone = Zone::new(Arc::new(SampleData::new(frames, SR as u32)));
    let mut set = SamplerSettings::default();
    set.matrix[0] = ModSlot {
        source: ModSource::Velocity,
        via: ModSource::None,
        dest: ModDest::SampleStart,
        amount: 1.0, // half way at full velocity
    };
    let mut s = with(zone, set);
    s.note_on(60, 127);
    assert!(render(&mut s, 0.05)[10] > 0.1, "it starts past the silence");
    for shape in LfoShape::ALL {
        let mut set = SamplerSettings::default();
        set.lfos[0].shape = *shape;
        set.lfos[0].rate_hz = 8.0;
        set.lfos[1].rate_hz = 3.0;
        set.matrix[0] = ModSlot {
            source: ModSource::Lfo1,
            via: ModSource::Lfo2,
            dest: ModDest::Volume,
            amount: 0.5,
        };
        set.matrix[1] = ModSlot {
            source: ModSource::Lfo2,
            via: ModSource::None,
            dest: ModDest::Lfo1Rate,
            amount: 0.3,
        };
        let mut s = with(looped(flat(0.1, 1.0)), set);
        s.note_on(60, 127);
        let x = render(&mut s, 1.0);
        assert!(x.iter().all(|v| v.is_finite()), "{shape:?}");
        let hi = x.iter().cloned().fold(0.0f32, f32::max);
        let lo = x[100..].iter().cloned().fold(1.0f32, f32::min);
        assert!(hi > lo * 1.1, "{shape:?} moves: {lo} {hi}");
    }
}

#[test]
fn the_pedal_holds_notes_the_bend_moves_pitch_and_polyphony_limits_voices() {
    let mut s = with(looped(sine(440.0, 1.0)), SamplerSettings::default());
    s.controller(64, 127);
    s.note_on(60, 127);
    render(&mut s, 0.05);
    s.note_off(60);
    render(&mut s, 0.3);
    assert_eq!(s.active_voices(), 1, "held by the pedal");
    s.controller(64, 0);
    render(&mut s, 0.3);
    assert_eq!(s.active_voices(), 0, "let go with the pedal");
    // The bend: two semitones up at the top, down at the bottom.
    for (value, semis) in [(16_383u16, 2.0f32), (0, -2.0), (8_192, 0.0)] {
        let mut s = with(looped(sine(440.0, 1.0)), SamplerSettings::default());
        s.controller(128, value);
        s.note_on(60, 127);
        let x = render(&mut s, 1.0);
        let want = 440.0 * (semis / 12.0).exp2();
        assert!((pitch(&x) - want).abs() < 4.0, "{value}: {}", pitch(&x));
    }
    let set = SamplerSettings {
        voices: 3,
        ..SamplerSettings::default()
    };
    let mut s = with(looped(sine(440.0, 1.0)), set);
    for key in 40..50 {
        s.note_on(key, 100);
        render(&mut s, 0.01);
    }
    assert_eq!(s.active_voices(), 3);
    s.controller(123, 0);
    render(&mut s, 0.5);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn hostile_settings_are_clamped_and_never_make_nan() {
    let mut set = SamplerSettings::default();
    set.filter.on = true;
    set.filter.cutoff_hz = f32::NAN;
    set.filter.resonance = 1e30;
    set.filter.key_track = -5.0;
    set.env2.attack = f32::INFINITY;
    set.lfos[0].rate_hz = f32::NEG_INFINITY;
    set.matrix = [ModSlot {
        source: ModSource::Env2,
        via: ModSource::Random,
        dest: ModDest::Resonance,
        amount: f32::NAN,
    }; SLOTS];
    set.matrix[0].amount = 1e9;
    set.matrix[0].dest = ModDest::Cutoff;
    set.voices = 0;
    set.bend_range = 255;
    let set = set.clamped();
    assert_eq!((set.voices, set.bend_range), (1, 24));
    assert_eq!(set.filter.cutoff_hz, 20_000.0);
    assert_eq!(set.matrix[0].amount, 1.0);
    let mut zone = looped(sine(440.0, 0.5));
    zone.cutoff_oct = f32::NAN;
    let mut s = with(zone, set);
    s.note_on(127, 127);
    assert!(render(&mut s, 0.5).iter().all(|v| v.is_finite()));
    for n in ModSource::ALL {
        assert_eq!(ModSource::from_name(n.name()), Some(*n));
    }
    for n in ModDest::ALL {
        assert_eq!(ModDest::from_name(n.name()), Some(*n));
    }
}

#[test]
fn filtered_modulated_rendering_does_not_allocate() {
    let mut set = SamplerSettings::default();
    set.filter.on = true;
    set.filter.four_pole = true;
    set.matrix[0] = ModSlot {
        source: ModSource::Lfo1,
        via: ModSource::None,
        dest: ModDest::Cutoff,
        amount: 0.5,
    };
    for (slot, (source, dest)) in [
        (ModSource::Lfo3, ModDest::Pitch),
        (ModSource::Env3, ModDest::Volume),
        (ModSource::Env2, ModDest::Lfo3Rate),
    ]
    .into_iter()
    .enumerate()
    {
        set.matrix[slot + 1] = ModSlot {
            source,
            via: ModSource::None,
            dest,
            amount: 0.2,
        };
    }
    let mut zone = looped(sine(440.0, 1.0));
    zone.cc = Some(CcRange {
        number: 64,
        low: 0,
        high: 127,
    });
    let mut s = with(zone, SamplerSettings::default());
    assert_no_alloc::assert_no_alloc(|| {
        s.set_settings(set);
        for k in 40..80u8 {
            s.note_on(k, 100);
        }
        for _ in 0..4_800 {
            s.render();
        }
        s.controller(1, 64);
        s.controller(64, 127);
        s.note_off(50);
        s.controller(64, 0);
        s.all_notes_off();
    });
}

#[test]
fn the_third_lfo_and_envelope_reach_their_destinations_and_hold() {
    let mut set = SamplerSettings::default();
    set.lfos[2].rate_hz = 6.0;
    set.matrix[0] = ModSlot {
        source: ModSource::Lfo3,
        via: ModSource::None,
        dest: ModDest::Pitch,
        amount: 0.5,
    };
    let mut s = with(looped(sine(440.0, 1.0)), set);
    s.note_on(60, 127);
    let x = render(&mut s, 0.5);
    // An octave of swing (±12 semitones): the pitch of short windows spreads widely.
    let windows: Vec<f32> = x.chunks(1_200).map(pitch).collect();
    let (lo, hi) = windows
        .iter()
        .fold((f32::MAX, 0.0f32), |(l, h), &p| (l.min(p), h.max(p)));
    assert!(lo < 320.0 && hi > 620.0, "{lo} {hi}");

    // Envelope 3 opens to full, holds, then falls to its sustain.
    let mut set = SamplerSettings {
        env3: EnvSettings {
            attack: 0.0,
            hold: 0.2,
            decay: 0.05,
            sustain: 0.0,
            release: 0.1,
        },
        ..SamplerSettings::default()
    };
    set.matrix[0] = ModSlot {
        source: ModSource::Env3,
        via: ModSource::None,
        dest: ModDest::Volume,
        amount: -1.0,
    };
    let mut s = with(looped(sine(440.0, 1.0)), set);
    s.note_on(60, 127);
    let x = render(&mut s, 0.6);
    let held = rms(&x[2_000..8_000]);
    let after = rms(&x[20_000..]);
    // 24 dB quieter while the envelope is at the top.
    assert!(after > held * 10.0, "{held} {after}");
}

#[test]
fn a_zone_switched_by_a_controller_only_sounds_inside_its_range() {
    let pedal = |low, high| {
        let mut z = looped(sine(440.0, 1.0));
        z.cc = Some(CcRange {
            number: 64,
            low,
            high,
        });
        z
    };
    let mut s = Sampler::new(vec![pedal(64, 127)], SR, [0.0, 0.0, 10.0]);
    s.note_on(60, 100);
    assert_eq!(s.active_voices(), 0, "pedal up");
    s.controller(64, 127);
    s.note_on(60, 100);
    assert_eq!(s.active_voices(), 1, "pedal down");
}
