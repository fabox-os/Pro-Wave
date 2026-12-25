use super::*;
use crate::testing::{brightness, level_at, peak_hz, render, rms, SR};

fn alchemy(changes: &[(usize, f32)], sample: Option<Sample>) -> Alchemy {
    let mut v: Vec<f32> = specs().iter().map(|p| p.default).collect();
    let clean = [
        (UNISON, 1.0),
        (CUTOFF, 20_000.0),
        (FILTER_ENV, 0.0),
        (RESO, 0.0),
        (MSEG_TARGET, 0.0),
        (SUSTAIN, 1.0),
    ];
    for (i, x) in clean.iter().chain(changes) {
        v[*i] = *x;
    }
    Alchemy::new(v, sample, SR)
}

fn tone(hz: f32) -> Sample {
    let data = (0..48_000)
        .map(|i| (i as f32 / SR * hz * std::f32::consts::TAU).sin() * 0.5)
        .collect();
    Sample::new(data, SR, 60).unwrap_or_else(|| panic!("a sample"))
}

fn play(a: &mut Alchemy, note: u8, frames: usize) -> Vec<f32> {
    a.note_on(note, 100);
    render(a, frames)
}

#[test]
fn each_source_sounds_at_the_note() {
    let va = play(&mut alchemy(&[(MIX, 0.0)], None), 69, 24_000);
    assert!((peak_hz(&va, 300.0, 600.0) - 440.0).abs() < 3.0);
    // A 440 Hz file with root C3 played an octave up sounds at 880 Hz.
    let smp = play(&mut alchemy(&[(MIX, 1.0)], Some(tone(440.0))), 72, 24_000);
    assert!((peak_hz(&smp, 600.0, 1_200.0) - 880.0).abs() < 6.0);
}

#[test]
fn grains_keep_the_pitch_and_the_position_picks_the_part_of_the_file() {
    // The first half of the file is 300 Hz, the second 900 Hz.
    let mut data: Vec<f32> = tone(300.0).data.to_vec();
    data.extend(tone(900.0).data.iter());
    let file = Sample::new(data, SR, 60).unwrap_or_else(|| panic!("a sample"));
    let grains = [(MIX, 1.0), (B_MODE, 1.0), (SPRAY, 0.0), (GRAIN_PITCH, 0.0)];
    let at = |p: f32| {
        let mut changes = grains.to_vec();
        changes.push((B_START, p));
        play(&mut alchemy(&changes, Some(file.clone())), 60, 24_000)
    };
    let early = at(0.2);
    let late = at(0.7);
    assert!(level_at(&early, 300.0) > level_at(&early, 900.0) * 5.0);
    assert!(level_at(&late, 900.0) > level_at(&late, 300.0) * 5.0);
}

#[test]
fn the_morph_pad_moves_between_the_corners() {
    let corner = |x: f32, y: f32| {
        play(
            &mut alchemy(&[(MORPH_ON, 1.0), (MORPH_X, x), (MORPH_Y, y)], None),
            45,
            24_000,
        )
    };
    let a = corner(0.0, 0.0);
    let c = corner(0.0, 1.0);
    // Corner C closes the filter to 600 Hz.
    assert!(brightness(&c, 3_000.0) < brightness(&a, 3_000.0) * 0.3);
}

#[test]
fn the_mseg_shapes_the_volume_it_is_sent_to() {
    let mut a = alchemy(
        &[
            (MSEG_TARGET, 3.0),
            (MSEG_DEPTH, -1.0),
            (MSEG_SUSTAIN, 3.0),
            (MSEG_FIRST + 2, 0.5),
            (MSEG_FIRST + 3, 1.0),
            (MSEG_FIRST + 4, 0.5),
            (MSEG_FIRST + 5, 0.0),
        ],
        None,
    );
    let x = play(&mut a, 57, 96_000);
    let part = |from: usize| rms(&x[from..from + 1_200]);
    // Level follows 1 - envelope: full at the start, silent at 0.5 s, full again at 1 s.
    assert!(part(23_400) < part(1_200) * 0.15);
    assert!(part(72_000) > part(23_400) * 5.0);
}

#[test]
fn the_arpeggiator_plays_the_held_notes_in_time() {
    let mut a = alchemy(
        &[
            (MIX, 0.0),
            (ARP_ON, 1.0),
            (ARP_RATE, 1.0),
            (RELEASE, 0.01),
            (WAVE, 3.0),
        ],
        None,
    );
    a.note_on(69, 100);
    a.note_on(81, 100);
    let mut out = Vec::new();
    for i in 0..48_000 {
        a.clock(&Clock {
            playing: true,
            beat: i as f64 / 24_000.0,
            ..Clock::default()
        });
        out.push(a.render().0);
    }
    // At 120 BPM an eighth is 0.25 s: A4, A5, A4, A5.
    let step = |n: usize| peak_hz(&out[n * 12_000 + 600..n * 12_000 + 6_000], 300.0, 1_200.0);
    for (n, hz) in [(0, 440.0), (1, 880.0), (2, 440.0), (3, 880.0)] {
        assert!((step(n) / hz - 1.0).abs() < 0.02, "step {n}: {}", step(n));
    }
    a.note_off(69);
    a.note_off(81);
    render(&mut a, 24_000);
    assert!(rms(&render(&mut a, 4_800)) < 1e-4, "silent with no key");
}
