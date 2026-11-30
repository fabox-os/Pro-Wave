//! Cantor sings: a short phrase is rendered from notes and lyrics, as the app will ask for it,
//! and what comes out is checked for what a listener would notice: that it sounds, that it is
//! at the pitch asked for, that it is the same every time, and that it never goes out of range.
#![allow(clippy::unwrap_used)]

use prowave_cantor::anatomy::human::{ArticKey, ArticPatch, BodyMix};
use prowave_cantor::phonetics::english::EnglishG2P;
use prowave_cantor::phonetics::sing::{midi_to_hz, plan_song, SongOptions, SungNote};
use prowave_cantor::phonetics::syllables::lyrics_to_syllables;
use prowave_cantor::voice::human_voice::{oversample_for, HumanVoice, SourcePatch};

const RATE: f64 = 48_000.0;

/// Sings `words` on `midi`, each for `beats` seconds, and returns the samples.
fn sing(words: &str, midi: f64, beats: f64, body: BodyMix) -> Vec<f32> {
    prowave_cantor::init();
    let g2p = EnglishG2P::new();
    let syllables = lyrics_to_syllables(words, &g2p);
    assert!(!syllables.is_empty(), "{words:?} gave no syllables");
    let mut voice = HumanVoice::new(RATE, body.body(), oversample_for(RATE));
    voice.set_source(&SourcePatch {
        f0: Some(midi_to_hz(midi)),
        voiced: Some(true),
        pressure: Some(9.0),
        tension: Some(0.55),
        breathiness: Some(0.1),
        brightness: Some(0.5),
        vibrato_rate: Some(5.5),
        ..Default::default()
    });
    voice.set_articulation(&ArticPatch::default().with(ArticKey::Epilarynx, 0.0), None);
    let notes: Vec<SungNote> = syllables
        .into_iter()
        .map(|syl| SungNote { midi, beats, syl })
        .collect();
    let plan = plan_song(
        &notes,
        &SongOptions {
            body,
            bpm: 60.0,
            t0: 0.0,
            vibrato: 0.0,
        },
    );
    voice.schedule(&plan.gestures);
    let mut out = vec![0f32; ((plan.end + 0.3) * RATE) as usize];
    for block in out.chunks_mut(128) {
        voice.render(block);
    }
    out
}

/// The pitch of `x` by its strongest autocorrelation peak between `lo` and `hi` Hz.
fn pitch(x: &[f32], lo: f64, hi: f64) -> f64 {
    let (min, max) = ((RATE / hi) as usize, (RATE / lo) as usize);
    let mut best = (0.0f64, 0usize);
    for lag in min..=max {
        let c: f64 = x
            .iter()
            .zip(&x[lag..])
            .map(|(a, b)| f64::from(*a) * f64::from(*b))
            .sum();
        if c > best.0 {
            best = (c, lag);
        }
    }
    RATE / best.1 as f64
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

#[test]
fn a_sung_vowel_sounds_at_the_pitch_asked_for() {
    let body = BodyMix::new(0.0, 0.0);
    let out = sing("ah", 57.0, 1.0, body);
    assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 4.0), "out of range");
    let middle = &out[(0.4 * RATE) as usize..(0.9 * RATE) as usize];
    assert!(rms(middle) > 1e-3, "silent: {}", rms(middle));
    // A3 is 220 Hz.
    let f = pitch(middle, 150.0, 330.0);
    let cents = 1200.0 * (f / 220.0).log2();
    assert!(cents.abs() < 40.0, "{f} Hz is {cents} cents from A3");
}

#[test]
fn a_higher_note_is_higher_and_the_same_phrase_is_the_same_every_time() {
    let body = BodyMix::new(0.0, 0.0);
    let low = sing("la", 55.0, 0.8, body);
    let high = sing("la", 67.0, 0.8, body);
    let at = |x: &[f32]| pitch(&x[(0.3 * RATE) as usize..(0.7 * RATE) as usize], 100.0, 600.0);
    assert!(at(&high) > at(&low) * 1.7, "{} vs {}", at(&high), at(&low));
    assert_eq!(sing("la", 55.0, 0.8, body), low, "not deterministic");
}

#[test]
fn every_body_and_every_front_end_make_finite_sound() {
    for (female, child) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.5, 0.5)] {
        let out = sing("hello world", 62.0, 0.5, BodyMix::new(female, child));
        assert!(out.iter().all(|s| s.is_finite()), "{female} {child}");
        assert!(rms(&out) > 1e-4, "{female} {child} is silent");
    }
}
