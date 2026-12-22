use super::*;

const SR: f32 = 48_000.0;

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// A stereo ramp: the left side rises, the right one is steady.
fn ramp(frames: usize) -> Arc<SampleData> {
    Arc::new(SampleData::new(
        (0..frames)
            .map(|i| [i as f32 / frames as f32, 0.5])
            .collect(),
        SR as u32,
    ))
}

fn with_sample(f: impl Fn(&mut PadSettings), sample: Arc<SampleData>) -> DrumMachine {
    let mut pads = default_kit();
    pads[0] = PadKind::Sample.settings();
    f(&mut pads[0]);
    let mut samples: [Option<Arc<SampleData>>; PADS] = std::array::from_fn(|_| None);
    samples[0] = Some(sample);
    DrumMachine::new(pads, samples, SR)
}

fn render(m: &mut DrumMachine, n: usize) -> Vec<(f32, f32)> {
    (0..n).map(|_| m.render()).collect()
}

fn centre() -> f32 {
    std::f32::consts::FRAC_PI_4.cos()
}

#[test]
fn a_pad_plays_only_its_part_forwards_or_backwards_and_keeps_stereo() {
    let mut m = with_sample(|s| (s.start, s.end) = (0.5, 0.75), ramp(48_000));
    m.note_on(36, 127);
    let x = render(&mut m, 24_000);
    assert!(
        (x[10].0 / centre() - 0.5).abs() < 0.01,
        "starts half way: {}",
        x[10].0
    );
    assert!((x[10].1 / centre() - 0.5).abs() < 0.01, "right side kept");
    assert!(x[12_100..].iter().all(|v| v.0 == 0.0), "a quarter long");
    let mut m = with_sample(|s| s.reverse = true, ramp(48_000));
    m.note_on(36, 127);
    let x = render(&mut m, 1_000);
    assert!(x[1].0 > x[900].0, "backwards: the level falls");
}

#[test]
fn a_gate_pad_stops_with_the_key_after_its_release_and_an_attack_rises() {
    let mut m = with_sample(|s| (s.gate, s.release_ms) = (true, 10.0), ramp(SR as usize));
    m.note_on(36, 127);
    render(&mut m, 4_800);
    assert_eq!(m.active_voices(), 1);
    m.note_off(36);
    render(&mut m, 960);
    assert_eq!(m.active_voices(), 0);
    let mut m = with_sample(|s| s.attack_ms = 100.0, ramp(48_000));
    m.note_on(36, 127);
    let x = render(&mut m, 9_600);
    assert!(x[100].1 < x[4_700].1 * 0.1 + 0.05, "rising");
    assert!(
        (x[4_799].1 / centre() - 0.5).abs() < 0.02,
        "full after 100 ms"
    );
}

#[test]
fn the_strip_filters_mutes_solos_and_sends() {
    let noise = Arc::new(SampleData::new(
        (0..48_000)
            .map(|i| {
                let v = if i % 2 == 0 { 0.5 } else { -0.5 };
                [v, v]
            })
            .collect(),
        SR as u32,
    ));
    let level = |m: &mut DrumMachine| {
        m.note_on(36, 127);
        let x: Vec<f32> = render(m, 9_600).iter().map(|v| v.0).collect();
        rms(&x[1_000..])
    };
    let open = level(&mut with_sample(|_| {}, noise.clone()));
    let low = level(&mut with_sample(
        |s| (s.filter, s.cutoff_hz) = (Some(crate::sampler::FilterMode::LowPass), 500.0),
        noise.clone(),
    ));
    assert!(low < open * 0.01, "{low} {open}");
    assert!(level(&mut with_sample(|s| s.mute = true, noise.clone())) == 0.0);
    // Another pad's solo silences this one; its own solo does not.
    let mut m = with_sample(|_| {}, noise.clone());
    let mut other = default_kit()[2];
    other.solo = true;
    m.set_pad(2, other);
    assert!(level(&mut m) == 0.0);
    assert!(level(&mut with_sample(|s| s.solo = true, noise.clone())) > 0.1);
    // Sends carry the strip's output to its bus, at the knob's gain.
    let mut m = with_sample(
        |s| {
            s.sends = [
                PadSend { bus: 3, level: 0.5 },
                PadSend { bus: 7, level: 1.0 },
            ]
        },
        noise,
    );
    m.note_on(36, 127);
    let (l, _) = render(&mut m, 100)[99];
    let sent: Vec<_> = m.sends().collect();
    assert_eq!(sent.len(), 2);
    assert_eq!((sent[0].0, sent[1].0), (3, 7));
    assert!((sent[0].1 / l - 0.5).abs() < 1e-4);
    assert!((sent[1].1 / l - 2.0).abs() < 1e-4);
}

#[test]
fn inserts_process_a_pad_and_their_settings_move_while_it_plays() {
    use crate::fx::{Fx, FxKind};
    let level = |chain: Option<Box<Chain>>| {
        let mut m = with_sample(|_| {}, ramp(48_000));
        m.set_chain(0, chain);
        m.note_on(36, 127);
        rms(&render(&mut m, 4_800)
            .iter()
            .map(|v| v.1)
            .collect::<Vec<_>>())
    };
    let driven = level(Some(Box::new(Chain::new(vec![Fx::new(
        FxKind::Overdrive,
        FxKind::Overdrive.defaults(),
        false,
        SR,
    )]))));
    let dry = level(None);
    assert!((driven - dry).abs() > dry * 0.05, "{driven} {dry}");
    let mut m = with_sample(|_| {}, ramp(48_000));
    m.set_chain(
        0,
        Some(Box::new(Chain::new(vec![Fx::new(
            FxKind::Overdrive,
            FxKind::Overdrive.defaults(),
            false,
            SR,
        )]))),
    );
    m.note_on(36, 127);
    assert_no_alloc::assert_no_alloc(|| {
        render_quiet(&mut m, 100);
        m.set_pad_fx(0, 0, FxKind::Overdrive.defaults(), true);
        m.set_pad_fx(9, 0, FxKind::Overdrive.defaults(), true);
        m.set_pad(0, PadKind::Sample.settings());
        render_quiet(&mut m, 100);
        m.note_off(36);
        m.all_notes_off();
        for _ in m.sends() {}
    });
}

fn render_quiet(m: &mut DrumMachine, n: usize) {
    for _ in 0..n {
        m.render();
    }
}

#[test]
fn every_one_of_the_48_pads_of_the_starting_kit_is_named_and_empty_pads_are_silent() {
    let kit = default_kit();
    let mut m = DrumMachine::new(kit, std::array::from_fn(|_| None), SR);
    let mut sounding = 0;
    for (pad, s) in kit.iter().enumerate() {
        m.all_notes_off();
        render_quiet(&mut m, 2_000);
        m.note_on(key_of(pad), 127);
        let x: Vec<f32> = render(&mut m, 4_800).iter().map(|v| v.0).collect();
        if s.kind == PadKind::Empty {
            assert!(x.iter().all(|v| *v == 0.0), "pad {pad}");
        } else {
            assert!(x.iter().any(|v| v.abs() > 0.02), "pad {pad} {:?}", s.kind);
            sounding += 1;
        }
    }
    assert_eq!(sounding, 42);
}

#[test]
#[allow(clippy::unwrap_used)]
fn a_look_ahead_insert_on_one_pad_delays_the_others_to_match() {
    use crate::fx::{Fx, FxKind};
    let first = |m: &mut DrumMachine, key: u8| {
        m.note_on(key, 127);
        render(m, 2_000)
            .iter()
            .position(|(l, r)| l.abs() + r.abs() > 1e-4)
            .unwrap()
    };
    let limiter = || {
        Some(Box::new(Chain::new(vec![Fx::new(
            FxKind::Limiter,
            FxKind::Limiter.defaults(),
            false,
            SR,
        )])))
    };
    let mut plain = with_sample(|_| {}, ramp(48_000));
    let kick_at = first(&mut plain, 36);
    let mut latent = with_sample(|_| {}, ramp(48_000));
    // The limiter sits on the snare pad: the sample pad waits for it.
    latent.set_chain(2, limiter());
    let look = latent.latency_samples();
    assert!(look > 16, "{look}");
    assert_eq!(first(&mut latent, 36), kick_at + look);
    // Bypassing it takes the delay away again, without allocating.
    assert_no_alloc::assert_no_alloc(|| {
        latent.set_pad_fx(2, 0, FxKind::Limiter.defaults(), true);
        render_quiet(&mut latent, 100);
    });
    assert_eq!(latent.latency_samples(), 0);
}
