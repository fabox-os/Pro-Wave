//! Tideway on simple signals: silence, pitch, length, changing factors and formants.

use prowave_stretch::{tideway_stretch, Tideway, TidewaySettings, TidewaySource};
use std::f64::consts::TAU;

const RATE: u32 = 44_100;

fn sine(hz: f64, secs: f64) -> Vec<f32> {
    let n = (f64::from(RATE) * secs) as usize;
    (0..n)
        .map(|i| (0.5 * (TAU * hz * i as f64 / f64::from(RATE)).sin()) as f32)
        .collect()
}

/// The loudest frequency of `x` (mono) between 50 Hz and 5 kHz, by Goertzel at 1 Hz steps.
fn loudest_hz(x: &[f32]) -> f64 {
    let x = &x[x.len() / 4..3 * x.len() / 4];
    let power = |hz: f64| {
        let k = 2.0 * (TAU * hz / f64::from(RATE)).cos();
        let (mut s1, mut s2) = (0.0f64, 0.0f64);
        for &v in x {
            let s0 = f64::from(v) + k * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        s1 * s1 + s2 * s2 - k * s1 * s2
    };
    (50..5000)
        .map(f64::from)
        .max_by(|a, b| power(*a).total_cmp(&power(*b)))
        .unwrap_or(0.0)
}

fn settings(time: f64, pitch: f64, formants: bool) -> TidewaySettings {
    TidewaySettings {
        time_ratio: time,
        pitch_ratio: pitch,
        keep_formants: formants,
    }
}

#[test]
fn a_second_of_silence_stays_silent_and_finite() {
    let silence = vec![0.0f32; RATE as usize * 2];
    for s in [
        settings(1.5, 1.0, false),
        settings(0.8, 1.3, true),
        settings(1.0, 0.7, false),
    ] {
        let out = tideway_stretch(&silence, 2, RATE, s);
        assert!(out.iter().all(|v| v.is_finite() && v.abs() < 1e-6), "{s:?}");
    }
}

#[test]
fn stretching_keeps_the_pitch_and_sets_the_length() {
    let x = sine(440.0, 1.0);
    for ratio in [0.6, 1.5, 2.0] {
        let out = tideway_stretch(&x, 1, RATE, settings(ratio, 1.0, false));
        assert_eq!(out.len(), (x.len() as f64 * ratio).round() as usize);
        let hz = loudest_hz(&out);
        assert!((hz - 440.0).abs() <= 2.0, "ratio {ratio}: {hz} Hz");
    }
}

#[test]
fn pitch_moves_by_the_factor_and_keeps_the_length() {
    let x = sine(440.0, 1.0);
    for factor in [0.75, 1.5] {
        let out = tideway_stretch(&x, 1, RATE, settings(1.0, factor, false));
        assert_eq!(out.len(), x.len());
        let hz = loudest_hz(&out);
        assert!(
            (hz - 440.0 * factor).abs() <= 3.0,
            "factor {factor}: {hz} Hz"
        );
    }
}

#[test]
fn stereo_channels_stay_apart() {
    let (l, r) = (sine(330.0, 1.0), sine(550.0, 1.0));
    let stereo: Vec<f32> = l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).collect();
    let out = tideway_stretch(&stereo, 2, RATE, settings(1.3, 1.0, false));
    let left: Vec<f32> = out.iter().step_by(2).copied().collect();
    let right: Vec<f32> = out.iter().skip(1).step_by(2).copied().collect();
    assert!((loudest_hz(&left) - 330.0).abs() <= 2.0);
    assert!((loudest_hz(&right) - 550.0).abs() <= 2.0);
}

struct Tone {
    phase: f64,
}

impl TidewaySource for Tone {
    fn pull(&mut self, out: &mut [&mut [f32]], frames: usize) {
        for i in 0..frames {
            let v = (0.5 * (self.phase).sin()) as f32;
            self.phase += TAU * 440.0 / f64::from(RATE);
            for ch in out.iter_mut() {
                if let Some(d) = ch.get_mut(i) {
                    *d = v;
                }
            }
        }
    }
}

#[test]
fn factors_can_change_while_it_plays() {
    let mut stream = Tideway::new(RATE, 1, Tone { phase: 0.0 }, settings(1.0, 1.0, false));
    let mut out = vec![0.0f32; RATE as usize];
    let block = 512;
    for (k, chunk) in out.chunks_mut(block).enumerate() {
        if k == 20 {
            stream.set_cents(700); // a fifth up
        }
        if k == 60 {
            stream.set_keep_formants(true);
        }
        let n = chunk.len();
        stream.render(&mut [chunk], n);
    }
    assert!(out.iter().all(|v| v.is_finite() && v.abs() < 2.0));
    let tail = &out[out.len() / 2..];
    let hz = loudest_hz(tail);
    let fifth = 440.0 * 2f64.powf(7.0 / 12.0);
    assert!((hz - fifth).abs() <= 4.0, "{hz} Hz");
}

/// A buzzy vowel: 130 Hz pulses through one resonance at `formant` Hz.
fn vowel(formant: f64) -> Vec<f32> {
    let n = RATE as usize;
    let (r, th) = (0.98f64, TAU * formant / f64::from(RATE));
    let (a1, a2) = (-2.0 * r * th.cos(), r * r);
    let (mut y1, mut y2) = (0.0, 0.0);
    (0..n)
        .map(|i| {
            let x = if i % (RATE as usize / 130) == 0 {
                1.0
            } else {
                0.0
            };
            let y = x - a1 * y1 - a2 * y2;
            y2 = y1;
            y1 = y;
            (0.02 * y) as f32
        })
        .collect()
}

/// The share of `x`'s power (mono) between 650 and 950 Hz among 650 to 1250 Hz: where a
/// resonance at 800 Hz is, against where it goes when moved up by a fourth.
fn low_band_share(x: &[f32]) -> f64 {
    let x = &x[x.len() / 4..3 * x.len() / 4];
    let (mut low, mut all) = (0.0, 0.0);
    for hz in (650..1250).step_by(5).map(f64::from) {
        let k = 2.0 * (TAU * hz / f64::from(RATE)).cos();
        let (mut s1, mut s2) = (0.0f64, 0.0f64);
        for &v in x {
            let s0 = f64::from(v) + k * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let p = s1 * s1 + s2 * s2 - k * s1 * s2;
        all += p;
        if hz < 950.0 {
            low += p;
        }
    }
    low / all.max(1e-30)
}

#[test]
fn kept_formants_stay_where_they_were() {
    let v = vowel(800.0);
    let before = low_band_share(&v);
    let up = 2f64.powf(5.0 / 12.0);
    let plain = low_band_share(&tideway_stretch(&v, 1, RATE, settings(1.0, up, false)));
    let kept = low_band_share(&tideway_stretch(&v, 1, RATE, settings(1.0, up, true)));
    // Without formant keeping the resonance moves up with the pitch; with it, it stays.
    assert!(before > 0.7, "{before}");
    assert!(plain < 0.4, "plain {plain}");
    assert!(kept > 0.6, "kept {kept}");
}
