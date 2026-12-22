use super::*;

const SR: f32 = 48_000.0;

fn render(kit: &mut AcousticKit, secs: f32) -> Vec<(f32, f32)> {
    (0..(secs * SR) as usize).map(|_| kit.render()).collect()
}

fn energy(x: &[(f32, f32)]) -> f32 {
    x.iter().map(|v| v.0 * v.0 + v.1 * v.1).sum()
}

/// The strongest frequency among `hz` (correlation with a sine and cosine).
fn strength(x: &[(f32, f32)], hz: f32) -> f32 {
    let (mut s, mut c) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let w = std::f32::consts::TAU * hz * i as f32 / SR;
        s += v.0 * w.sin();
        c += v.0 * w.cos();
    }
    (s * s + c * c).sqrt() / x.len() as f32
}

/// Only the close microphones.
fn close_only() -> KitSettings {
    let mut s = KitSettings::default();
    s.mics.overhead_db = -60.0;
    s.mics.room_db = -60.0;
    s.mics.bleed_db = -60.0;
    for p in &mut s.pieces {
        p.damping = 0.0;
    }
    s
}

fn strike(settings: &KitSettings, key: u8, vel: u8, secs: f32) -> Vec<(f32, f32)> {
    let mut kit = AcousticKit::new(settings, SR);
    kit.note_on(key, vel);
    render(&mut kit, secs)
}

#[test]
fn every_drum_key_sounds_and_other_keys_are_silent() {
    let mut kit = AcousticKit::new(&KitSettings::default(), SR);
    for key in 0..128u8 {
        kit.note_on(key, 100);
        let x = render(&mut kit, 0.05);
        if map_key(key).is_some() {
            assert!(energy(&x) > 1e-3, "{key}");
        } else {
            assert!(energy(&x) == 0.0, "{key}");
        }
        kit.all_notes_off();
        render(&mut kit, 4.5);
        assert_eq!(kit.render(), (0.0, 0.0), "quiet after {key}");
    }
}

#[test]
fn the_kick_is_low_the_cymbal_high_and_harder_hits_are_louder_and_brighter() {
    let set = close_only();
    let kick = strike(&set, 36, 100, 0.4);
    assert!(strength(&kick[2_000..], 52.0) > strength(&kick[2_000..], 3_000.0) * 30.0);
    let hat = strike(&set, 42, 100, 0.1);
    let crossings = |x: &[(f32, f32)]| {
        x.windows(2)
            .filter(|w| (w[0].0 <= 0.0) != (w[1].0 <= 0.0))
            .count()
    };
    assert!(crossings(&hat) > crossings(&kick[..4_800]) * 8);
    for key in [36u8, 38, 45, 49, 51] {
        let soft = energy(&strike(&set, key, 30, 0.3));
        let mid = energy(&strike(&set, key, 80, 0.3));
        let hard = energy(&strike(&set, key, 127, 0.3));
        assert!(soft < mid && mid < hard, "{key}: {soft} {mid} {hard}");
    }
    let rate = |v| {
        let x = strike(&set, 38, v, 0.2);
        crossings(&x) as f32
    };
    assert!(rate(127) > rate(20));
}

#[test]
fn repeated_hits_take_turns_and_the_closed_hat_chokes_the_open_one() {
    let mut kit = AcousticKit::new(&close_only(), SR);
    kit.note_on(38, 100);
    let a = render(&mut kit, 0.1);
    kit.all_notes_off();
    render(&mut kit, 1.0);
    kit.note_on(38, 100);
    let b = render(&mut kit, 0.1);
    assert!(a != b, "round robin");
    let mut kit = AcousticKit::new(&close_only(), SR);
    kit.note_on(46, 100);
    render(&mut kit, 0.2);
    let open = energy(&render(&mut kit, 0.1));
    let mut kit = AcousticKit::new(&close_only(), SR);
    kit.note_on(46, 100);
    render(&mut kit, 0.2);
    kit.note_on(44, 1);
    render(&mut kit, 0.0);
    let choked = energy(&render(&mut kit, 0.1));
    assert!(choked < open * 0.4, "{choked} {open}");
}

#[test]
fn tune_and_damping_act_while_it_plays_and_a_model_needs_a_new_kit() {
    let mut set = close_only();
    let level_at = |x: &[(f32, f32)], hz| strength(&x[4_000..], hz);
    let plain = strike(&set, 43, 127, 0.5);
    set.pieces[Piece::FloorTom.index()].tune = 6.0;
    let up = strike(&set, 43, 127, 0.5);
    assert!(level_at(&up, 84.0 * 2f32.powf(0.5)) > level_at(&plain, 84.0 * 2f32.powf(0.5)) * 3.0);
    let mut damped = close_only();
    damped.pieces[Piece::Crash.index()].damping = 0.8;
    let free = strike(&close_only(), 49, 127, 1.5);
    let short = strike(&damped, 49, 127, 1.5);
    assert!(energy(&short[48_000..]) < energy(&free[48_000..]) * 0.01);
    let mut other = close_only();
    other.pieces[Piece::Snare.index()].model = 2;
    assert!(strike(&other, 38, 100, 0.1) != strike(&close_only(), 38, 100, 0.1));
}

#[test]
fn each_microphone_adds_its_own_sound() {
    let base = close_only();
    // The close mic alone follows the pan; the bleed puts the snare in the hi-hat's side.
    let mut s = base;
    s.pieces[Piece::Snare.index()].pan = 1.0;
    let x = strike(&s, 38, 100, 0.2);
    let left: f32 = x.iter().map(|v| v.0.abs()).sum();
    let right: f32 = x.iter().map(|v| v.1.abs()).sum();
    assert!(left < right * 0.01, "{left} {right}");
    s.mics.bleed_db = 0.0;
    let x = strike(&s, 38, 100, 0.2);
    let bled: f32 = x.iter().map(|v| v.0.abs()).sum();
    assert!(bled > right * 0.05, "bleed: {bled} {right}");
    // Overheads arrive after the sound has travelled to them.
    let mut o = base;
    o.mics.close_db = -60.0;
    o.mics.overhead_db = 0.0;
    let x = strike(&o, 38, 100, 0.3);
    let first = x.iter().position(|v| v.0.abs() > 1e-4).unwrap_or(0);
    assert!((100..=300).contains(&first), "arrives at frame {first}");
    o.mics.overhead_height = 1.0;
    let x = strike(&o, 38, 100, 0.3);
    let higher = x.iter().position(|v| v.0.abs() > 1e-4).unwrap_or(0);
    assert!(higher > first + 50, "{higher} {first}");
    // The room rings on after the dry sound has gone, longer when it is larger.
    let mut r = base;
    r.mics.close_db = -60.0;
    r.mics.room_db = 0.0;
    let tail = |size: f32| {
        let mut r = r;
        r.mics.room_size = size;
        let x = strike(&r, 37, 127, 1.2);
        energy(&x[36_000..]) / energy(&x).max(1e-9)
    };
    assert!(tail(1.0) > tail(0.0) * 20.0, "{} {}", tail(1.0), tail(0.0));
    // A muted piece is heard by no microphone.
    let mut m = KitSettings::default();
    m.pieces[Piece::Snare.index()].mute = true;
    assert!(energy(&strike(&m, 38, 100, 0.3)) < 1e-9);
}

#[test]
fn presets_differ_and_hostile_values_are_put_into_range() {
    for (i, a) in KitPreset::ALL.iter().enumerate() {
        for b in &KitPreset::ALL[i + 1..] {
            assert!(a.settings() != b.settings());
        }
        assert_eq!(a.settings(), a.settings().clamped());
    }
    let mut s = KitSettings::default();
    s.pieces[0].model = 200;
    s.pieces[0].tune = f32::NAN;
    s.pieces[0].level_db = 1e9;
    s.mics.room_size = f32::INFINITY;
    s.mics.overhead_db = f32::NAN;
    let c = s.clamped();
    assert_eq!((c.pieces[0].model, c.pieces[0].tune), (2, 0.0));
    assert_eq!((c.pieces[0].level_db, c.mics.room_size), (6.0, 0.4));
    let mut kit = AcousticKit::new(&s, f32::NAN);
    kit.note_on(36, 0);
    assert!(render(&mut kit, 0.2)
        .iter()
        .all(|v| v.0.is_finite() && v.1.is_finite()));
}

#[test]
fn playing_and_changing_the_mix_does_not_allocate() {
    let mut kit = AcousticKit::new(&KitSettings::default(), SR);
    let other = KitPreset::Rock.settings();
    assert_no_alloc::assert_no_alloc(|| {
        for key in 35..=59 {
            kit.note_on(key, 100);
            kit.render();
        }
        kit.set_mics(other.mics);
        kit.set_piece(1, other.pieces[1]);
        for _ in 0..4_800 {
            kit.render();
        }
        kit.all_notes_off();
    });
}
