//! The loop of a sample pad, and the level meters of the pads.

use std::sync::Arc;

use super::*;

const SR: f32 = 48_000.0;

/// 4800 frames: the first half 0.5, the second half -0.25.
fn sample() -> Arc<SampleData> {
    let frames = (0..4_800)
        .map(|i| {
            let v = if i < 2_400 { 0.5 } else { -0.25 };
            [v, v]
        })
        .collect();
    Arc::new(SampleData::new(frames, 48_000))
}

fn machine(edit: impl FnOnce(&mut PadSettings)) -> DrumMachine {
    let mut pads = default_kit();
    pads[0] = PadKind::Sample.settings();
    edit(&mut pads[0]);
    let mut samples: [Option<Arc<SampleData>>; PADS] = std::array::from_fn(|_| None);
    samples[0] = Some(sample());
    DrumMachine::new(pads, samples, SR)
}

fn run(m: &mut DrumMachine, frames: usize) -> Vec<f32> {
    (0..frames).map(|_| m.render().0).collect()
}

/// The sign of the output at `at`.
fn sign(x: &[f32], at: usize) -> f32 {
    x[at].signum()
}

#[test]
fn a_gated_pad_loops_while_its_key_is_held_and_fades_when_it_is_let_go() {
    let mut m = machine(|s| {
        (s.gate, s.looped, s.loop_start, s.loop_end) = (true, true, 0.25, 0.75);
        s.release_ms = 10.0;
    });
    m.note_on(36, 127);
    let x = run(&mut m, 48_000);
    // The loop is frames 1200 to 3600: 1200 positive, then 1200 negative, over and over.
    for lap in 0..15 {
        let base = 1_200 + lap * 2_400;
        assert_eq!(sign(&x, base + 600), 1.0, "lap {lap}");
        assert_eq!(sign(&x, base + 1_800), -1.0, "lap {lap}");
    }
    assert_eq!(m.active_voices(), 1, "it goes on");
    m.note_off(36);
    run(&mut m, 4_800);
    assert_eq!(m.active_voices(), 0, "and stops after the release");
}

#[test]
fn a_loop_plays_backwards_when_the_pad_is_reversed() {
    let mut m = machine(|s| {
        (s.gate, s.looped, s.reverse) = (true, true, true);
        (s.loop_start, s.loop_end) = (0.0, 0.5);
    });
    m.note_on(36, 127);
    let x = run(&mut m, 24_000);
    // Backwards: the second half (negative) once, then the loop, the first half (positive).
    assert_eq!(sign(&x, 1_200), -1.0);
    assert!(
        x[2_500..].iter().all(|v| *v > 0.0),
        "only the loop after it"
    );
}

#[test]
fn a_one_shot_does_not_loop_and_a_live_change_turns_the_loop_off() {
    let mut m = machine(|s| (s.looped, s.loop_start, s.loop_end) = (true, 0.25, 0.75));
    m.note_on(36, 127);
    run(&mut m, 6_000);
    assert_eq!(m.active_voices(), 0, "a One Shot plays once");
    let mut m = machine(|s| (s.gate, s.looped) = (true, true));
    m.note_on(36, 127);
    run(&mut m, 12_000);
    assert_eq!(m.active_voices(), 1);
    let mut st = m.pads()[0];
    st.looped = false;
    m.set_pad(0, st);
    run(&mut m, 4_801);
    assert_eq!(m.active_voices(), 0, "past the end, it is over");
    // A loop of nothing is no loop: the settings are put right.
    let mut st = PadKind::Sample.settings();
    (st.loop_start, st.loop_end) = (0.8, 0.2);
    assert_eq!(st.clamped().loop_end, 1.0);
    st.loop_start = f32::NAN;
    assert_eq!(st.clamped().loop_start, 0.0);
}

#[test]
fn the_meters_hold_each_pads_peak_after_its_fader() {
    let meters = Arc::new(PadMeters::default());
    let mut m = machine(|s| (s.level_db, s.gate, s.looped) = (-6.0206, true, true));
    m.set_meters(meters.clone());
    m.note_on(36, 127);
    assert_no_alloc::assert_no_alloc(|| {
        for _ in 0..2_000 {
            m.render();
        }
    });
    let (l, r) = meters.take(0);
    // 0.5 by the fader (-6 dB) by the pan law at the centre (-3 dB).
    assert!(
        (l - 0.177).abs() < 0.01 && (r - 0.177).abs() < 0.01,
        "{l} {r}"
    );
    assert_eq!(meters.take(0), (0.0, 0.0), "taken");
    assert_eq!(meters.take(1), (0.0, 0.0));
    assert_eq!(meters.take(99), (0.0, 0.0));
    // A muted pad shows nothing.
    let mut st = m.pads()[0];
    st.mute = true;
    m.set_pad(0, st);
    m.note_on(36, 127);
    for _ in 0..600 {
        m.render();
    }
    meters.take(0);
    for _ in 0..600 {
        m.render();
    }
    assert_eq!(meters.take(0), (0.0, 0.0));
}
