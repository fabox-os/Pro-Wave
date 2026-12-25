use super::*;
use std::f64::consts::TAU;

const SR: u32 = 44_100;

/// A voice-like tone at `midi(t)`: a few harmonics.
fn sung(seconds: f64, midi: impl Fn(f64) -> f64) -> Vec<f32> {
    let mut phase = 0.0f64;
    (0..(seconds * f64::from(SR)) as usize)
        .flat_map(|i| {
            let t = i as f64 / f64::from(SR);
            let hz = 440.0 * 2f64.powf((midi(t) - 69.0) / 12.0);
            phase += TAU * hz / f64::from(SR);
            let s = (0.3 * phase.sin() + 0.12 * (2.0 * phase).sin() + 0.06 * (3.0 * phase).sin())
                as f32;
            [s, s]
        })
        .collect()
}

fn midi_track(stereo: &[f32]) -> Vec<f32> {
    let mono: Vec<f32> = stereo.chunks(2).map(|c| c[0]).collect();
    flex::pitch_track(&mono, SR)
        .iter()
        .flatten()
        .map(|hz| flex::hz_to_midi(*hz))
        .collect()
}

fn mean(v: &[f32]) -> f32 {
    v.iter().sum::<f32>() / v.len() as f32
}

fn spread(v: &[f32]) -> f32 {
    let m = mean(v);
    (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
}

/// The pitch track of the middle of the note, clear of its edges.
fn middle(stereo: &[f32]) -> Vec<f32> {
    let t = midi_track(stereo);
    t[t.len() / 8..t.len() * 7 / 8].to_vec()
}

fn render(input: &[f32], moves: &[PitchShift], shape: NoteShape) -> Vec<f32> {
    render_pitch(input, SR, moves, &[shape], false)
}

#[test]
fn vibrato_is_taken_away_or_made_deeper() {
    let input = sung(2.0, |t| 60.0 + 0.5 * (TAU * 5.0 * t).sin());
    let before = spread(&middle(&input));
    assert!(before > 0.25, "{before}");
    let with = |vibrato| {
        render(
            &input,
            &[],
            NoteShape {
                vibrato,
                ..NoteShape::new(0.0, 2.0)
            },
        )
    };
    let flat = with(0.0);
    assert_eq!(flat.len(), input.len());
    assert!(
        spread(&middle(&flat)) < before * 0.4,
        "{}",
        spread(&middle(&flat))
    );
    assert!((mean(&middle(&flat)) - 60.0).abs() < 0.15);
    let deep = with(2.0);
    assert!(
        spread(&middle(&deep)) > before * 1.5,
        "{}",
        spread(&middle(&deep))
    );
}

#[test]
fn drift_is_held_steady_and_the_ends_can_be_bent() {
    // Rising by two semitones over the note.
    let input = sung(2.0, |t| 60.0 + t);
    let steady = render(
        &input,
        &[],
        NoteShape {
            drift: 0.0,
            ..NoteShape::new(0.0, 2.0)
        },
    );
    let (a, b) = (middle(&input), middle(&steady));
    assert!(
        spread(&b) < spread(&a) * 0.35,
        "{} {}",
        spread(&a),
        spread(&b)
    );
    let level = sung(2.0, |_| 60.0);
    let bent = render(
        &level,
        &[],
        NoteShape {
            drift_in: -2.0,
            drift_out: 2.0,
            ..NoteShape::new(0.0, 2.0)
        },
    );
    let t = midi_track(&bent);
    assert!(t[3] < 58.6, "{}", t[3]);
    assert!(t[t.len() - 4] > 61.4, "{}", t[t.len() - 4]);
    assert!((t[t.len() / 2] - 60.0).abs() < 0.15, "{}", t[t.len() / 2]);
}

#[test]
fn a_shaped_note_is_also_moved() {
    let input = sung(1.0, |_| 60.3);
    let moves = [PitchShift {
        start: 0.0,
        end: 1.0,
        semitones: -0.3,
    }];
    let shape = NoteShape {
        vibrato: 0.0,
        ..NoteShape::new(0.0, 1.0)
    };
    let out = render(&input, &moves, shape);
    assert!(
        (mean(&middle(&out)) - 60.0).abs() < 0.1,
        "{}",
        mean(&middle(&out))
    );
    let up = [PitchShift {
        semitones: 4.0,
        ..moves[0]
    }];
    let out = render(&input, &up, shape);
    assert!((mean(&middle(&out)) - 64.3).abs() < 0.2);
}

#[test]
fn formants_move_alone() {
    // 130 Hz pulses through a resonance at 800 Hz.
    let n = SR as usize;
    let (r, th) = (0.98f64, TAU * 800.0 / f64::from(SR));
    let (a1, a2) = (-2.0 * r * th.cos(), r * r);
    let (mut y1, mut y2) = (0.0, 0.0);
    let vowel: Vec<f32> = (0..n)
        .flat_map(|i| {
            let x = if i % (SR as usize / 130) == 0 {
                1.0
            } else {
                0.0
            };
            let y = x - a1 * y1 - a2 * y2;
            y2 = y1;
            y1 = y;
            [(0.02 * y) as f32, (0.02 * y) as f32]
        })
        .collect();
    // The level of one frequency over the middle of the sound.
    let at = |x: &[f32], hz: f64| {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for i in n / 4..3 * n / 4 {
            let ph = TAU * hz * i as f64 / f64::from(SR);
            re += f64::from(x[2 * i]) * ph.cos();
            im += f64::from(x[2 * i]) * ph.sin();
        }
        (re * re + im * im).sqrt()
    };
    // Where the energy of the harmonics near the resonance is centred.
    let centre = |x: &[f32]| {
        let (mut sum, mut weighted) = (0.0, 0.0);
        for k in 3..=14 {
            let hz = f64::from(SR) / f64::from(SR / 130) * f64::from(k);
            let e = at(x, hz).powi(2);
            sum += e;
            weighted += e * hz;
        }
        weighted / sum
    };
    let up = render(
        &vowel,
        &[],
        NoteShape {
            formant: 5.0,
            ..NoteShape::new(0.0, 1.0)
        },
    );
    assert!(
        centre(&up) > centre(&vowel) * 1.2,
        "{} {}",
        centre(&vowel),
        centre(&up)
    );
    // The pitch stayed.
    let (a, b) = (mean(&middle(&vowel)), mean(&middle(&up)));
    assert!((a - b).abs() < 0.2, "{a} {b}");
}

#[test]
fn gain_changes_only_its_note_and_nonsense_is_ignored() {
    let input = sung(2.0, |_| 57.0);
    let out = render(
        &input,
        &[],
        NoteShape {
            gain_db: -6.0,
            ..NoteShape::new(1.0, 2.0)
        },
    );
    let level = |x: &[f32], from: usize, to: usize| {
        (x[2 * from..2 * to].iter().map(|v| v * v).sum::<f32>() / (to - from) as f32).sqrt()
    };
    let s = SR as usize;
    assert!((level(&out, 0, s / 2) - level(&input, 0, s / 2)).abs() < 1e-4);
    let ratio = level(&out, s + s / 4, 2 * s - s / 4) / level(&input, s + s / 4, 2 * s - s / 4);
    assert!((ratio - 0.501).abs() < 0.01, "{ratio}");
    // A plain shape changes nothing; wild ones do not break it.
    assert_eq!(render(&input, &[], NoteShape::new(0.0, 2.0)), input);
    assert!(NoteShape::new(0.0, 1.0).is_plain());
    let wild = NoteShape {
        drift: f32::NAN,
        drift_in: 1e9,
        drift_out: f32::INFINITY,
        vibrato: -3.0,
        formant: 99.0,
        gain_db: f32::NAN,
        ..NoteShape::new(-5.0, 1e12)
    };
    let out = render(&input, &[], wild);
    assert_eq!(out.len(), input.len());
    assert!(out.iter().all(|x| x.is_finite()));
    let _ = render_pitch(&[], 0, &[], &[wild], true);
    let silence = vec![0.0; 4000];
    assert_eq!(render(&silence, &[], wild), silence);
}
