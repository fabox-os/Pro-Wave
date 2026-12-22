use super::*;
use crate::testing::{brightness, level_at, peak_hz, render, rms, SR};

fn drums(changes: &[(usize, f32)]) -> Ultrabeat {
    let mut v: Vec<f32> = specs().iter().map(|p| p.default).collect();
    for (i, x) in changes {
        v[*i] = *x;
    }
    Ultrabeat::new(v, SR)
}

fn play(u: &mut Ultrabeat, note: u8, frames: usize) -> Vec<f32> {
    u.note_on(note, 110);
    render(u, frames)
}

#[test]
fn every_voice_of_the_kit_makes_a_sound() {
    assert_eq!(KIT.len(), 25);
    for (voice, drum) in KIT.iter().enumerate() {
        let mut u = drums(&[]);
        let note = if voice == 24 {
            CHROMATIC_ROOT
        } else {
            FIRST_NOTE + voice as u8
        };
        let x = play(&mut u, note, 24_000);
        assert!(rms(&x[..4_800]) > 0.004, "{}: {}", drum.name, rms(&x));
    }
}

#[test]
fn a_kick_is_low_and_a_hat_is_high_and_choked_by_the_pedal_hat() {
    let kick = play(&mut drums(&[]), 36, 14_400);
    let hat = play(&mut drums(&[]), 43, 2_400);
    assert!(
        brightness(&kick, 3_000.0) < 0.1,
        "{}",
        brightness(&kick, 3_000.0)
    );
    assert!(brightness(&hat, 3_000.0) > 0.7);
    // The open hat (voice 12) rings, unless the closed hat (voice 8) cuts it.
    let mut open = drums(&[]);
    let ringing = play(&mut open, 47, 9_600);
    let mut cut = drums(&[]);
    let _ = play(&mut cut, 47, 480);
    cut.note_on(43, 1);
    render(&mut cut, 9_120);
    let after = render(&mut cut, 4_800);
    assert!(rms(&after) < rms(&ringing[4_800..]) * 0.3);
}

#[test]
fn the_chromatic_voice_follows_the_keys() {
    let clean = [
        (voice_param(24, WAVE), 0.0),
        (voice_param(24, PITCH_AMOUNT), 0.0),
        (voice_param(24, DRIVE), 0.0),
    ];
    let low = play(&mut drums(&clean), CHROMATIC_ROOT, 9_600);
    let high = play(&mut drums(&clean), CHROMATIC_ROOT + 12, 9_600);
    let f = peak_hz(&low, 40.0, 100.0);
    assert!((f / 65.4 - 1.0).abs() < 0.03, "{f}");
    assert!((peak_hz(&high, 80.0, 200.0) / f - 2.0).abs() < 0.05);
}

/// The sample frames where a hit starts.
fn onsets(u: &mut Ultrabeat, frames: usize, bpm: f32) -> Vec<usize> {
    let mut out = Vec::new();
    let mut loud = None;
    for i in 0..frames {
        u.clock(&Clock {
            playing: true,
            beat: i as f64 / f64::from(SR) * f64::from(bpm) / 60.0,
            bpm,
            tuning_hz: 440.0,
        });
        if u.render().0.abs() > 0.02 {
            // A hit is heard after at least 100 ms of quiet.
            if loud.is_none_or(|last| i - last > 4_800) {
                out.push(i);
            }
            loud = Some(i);
        }
    }
    out
}

#[test]
fn the_sequencer_plays_the_pattern_on_the_beat() {
    // Only the kick, on every beat at 120 BPM: 0, 0.5, 1.0, 1.5 s.
    let mut changes = vec![(SEQ_ON, 1.0)];
    for voice in 0..VOICE_COUNT {
        for step in 0..STEPS {
            let v = if voice == 0 && step % 4 == 0 {
                127.0
            } else {
                0.0
            };
            changes.push((step_param(voice, step), v));
        }
    }
    let mut u = drums(&changes);
    let hits = onsets(&mut u, 96_000, 120.0);
    assert_eq!(hits.len(), 4, "{hits:?}");
    for (n, at) in hits.iter().enumerate() {
        assert!(at.abs_diff(n * 24_000) < 200, "{hits:?}");
    }
    assert_eq!(u.playing_step(), Some(15));
}

#[test]
fn the_sequencer_stops_with_the_transport_and_when_off() {
    let mut u = drums(&[(SEQ_ON, 1.0)]);
    u.clock(&Clock::default());
    assert!(rms(&render(&mut u, 4_800)) == 0.0);
    let mut off = drums(&[]);
    assert!(onsets(&mut off, 24_000, 120.0).is_empty());
}

#[test]
fn filter_and_tune_change_a_voice() {
    let tune = [
        (voice_param(21, PITCH), 87.0),
        (voice_param(21, DECAY), 2.0),
    ];
    let low = play(&mut drums(&tune), 57, 4_800);
    assert!(level_at(&low, 1_244.5) > 0.02);
    let dark = play(
        &mut drums(&[
            (voice_param(7, FILTER), 0.0),
            (voice_param(7, CUTOFF), 500.0),
        ]),
        43,
        2_400,
    );
    assert!(brightness(&dark, 3_000.0) < 0.3);
}
