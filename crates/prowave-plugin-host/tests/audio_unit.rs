//! The Audio Unit host against the units every macOS has from Apple: AULowpass and AUDelay
//! (effects) and DLSMusicDevice (the General MIDI instrument). What comes out is measured.
#![cfg(target_os = "macos")]

use prowave_plugin_host::{
    load, scan_audio_units, Format, Instance, MidiEvent, PluginInfo, Processor,
};

const RATE: f32 = 48_000.0;
const BLOCK: usize = 128;

fn apple(name: &str) -> PluginInfo {
    let all = scan_audio_units();
    all.iter()
        .find(|info| info.vendor == "Apple" && info.name == name)
        .cloned()
        .unwrap_or_else(|| panic!("macOS has {name}; the scan found {all:#?}"))
}

fn loaded(name: &str) -> Instance {
    load(&apple(name), f64::from(RATE), BLOCK).unwrap_or_else(|e| panic!("{name} loads: {e}"))
}

/// The parameter whose name contains `name`, whatever its capitals.
fn param(instance: &Instance, name: &str) -> usize {
    let names: Vec<&str> = instance.params().iter().map(|p| p.name.as_str()).collect();
    names
        .iter()
        .position(|p| p.to_lowercase().contains(name))
        .unwrap_or_else(|| panic!("no parameter \"{name}\" in {names:?}"))
}

/// `blocks` blocks of what `signal` gives each frame, through the unit; the left channel.
fn play(processor: &mut Processor, blocks: usize, signal: impl Fn(usize) -> f32) -> Vec<f32> {
    let mut out = Vec::with_capacity(blocks * BLOCK);
    for block in 0..blocks {
        let mut l: [f32; BLOCK] = std::array::from_fn(|i| signal(block * BLOCK + i));
        let mut r = l;
        processor.process(&mut l, &mut r);
        assert!(
            l.iter().chain(&r).all(|s| s.is_finite()),
            "block {block} is finite"
        );
        out.extend_from_slice(&l);
    }
    out
}

fn energy(samples: &[f32]) -> f64 {
    samples.iter().map(|s| f64::from(*s).powi(2)).sum()
}

/// The power of one frequency in `samples` (Goertzel).
fn power_at(samples: &[f32], hz: f32) -> f64 {
    let c = 2.0 * f64::from(hz / RATE * std::f32::consts::TAU).cos();
    let (mut a, mut b) = (0.0f64, 0.0f64);
    for s in samples {
        (a, b) = (f64::from(*s) + c * a - b, a);
    }
    a * a + b * b - c * a * b
}

#[test]
fn the_scan_lists_apples_effects_and_instruments() {
    let all = scan_audio_units();
    println!("{} Audio Units", all.len());
    for info in &all {
        println!(
            "  {} | {} | instrument {}",
            info.vendor, info.name, info.instrument
        );
    }
    assert!(all.iter().all(|info| info.format == Format::AudioUnit));
    assert!(!apple("AUDelay").instrument);
    assert!(!apple("AULowpass").instrument);
    assert!(apple("DLSMusicDevice").instrument);
}

/// The energy of an 8 kHz tone through AULowpass with its cutoff at `position`.
fn through_lowpass(position: f32) -> f64 {
    let instance = loaded("AULowpass");
    let cutoff = param(&instance, "cutoff");
    instance.set_param(cutoff, position);
    println!(
        "cutoff at {position}: {} (read back {})",
        instance.param_text(cutoff),
        instance.param(cutoff)
    );
    assert!((instance.param(cutoff) - position).abs() < 1e-3);
    let tone = |i: usize| 0.5 * (i as f32 / RATE * 8_000.0 * std::f32::consts::TAU).sin();
    energy(&play(&mut instance.processor(), 100, tone))
}

#[test]
fn a_lowpass_takes_the_highs_out_when_its_cutoff_is_low() {
    let open = through_lowpass(1.0);
    let closed = through_lowpass(0.02);
    println!("8 kHz energy: {open} open, {closed} closed");
    assert!(open > 100.0, "an open filter passes 8 kHz ({open})");
    assert!(closed < open / 100.0, "a closed one does not ({closed})");
}

#[test]
fn a_delay_of_a_tenth_of_a_second_is_heard_that_much_later() {
    let instance = loaded("AUDelay");
    let mix = param(&instance, "mix");
    let time = param(&instance, "delay time");
    let feedback = param(&instance, "feedback");
    let cutoff = param(&instance, "cutoff");
    instance.set_param(mix, 1.0);
    instance.set_param(time, 0.05); // of 0 to 2 s
    instance.set_param(feedback, 0.5); // of -100 to 100 %
    instance.set_param(cutoff, 1.0);
    for index in [mix, time, feedback, cutoff] {
        println!(
            "{}: {}",
            instance.params()[index].name,
            instance.param_text(index)
        );
    }
    let mut processor = instance.processor();
    // Silence first, so that a unit that glides to a new delay time has arrived.
    play(&mut processor, 750, |_| 0.0);
    let out = play(&mut processor, 100, |i| if i == 0 { 1.0 } else { 0.0 });
    let (at, peak) = out
        .iter()
        .enumerate()
        .map(|(i, s)| (i, s.abs()))
        .fold((0, 0.0), |best, s| if s.1 > best.1 { s } else { best });
    println!(
        "impulse heard {at} samples later, at {peak}; latency {}",
        instance.latency_samples()
    );
    assert!(peak > 0.1, "the impulse comes out ({peak})");
    assert!(
        (4_780..=4_850).contains(&at),
        "0.1 s is 4800 samples, heard at {at}"
    );
}

#[test]
fn a_state_saved_without_audio_round_trips() {
    let a = loaded("AUDelay");
    let time = param(&a, "delay time");
    a.set_param(time, 0.25);
    let state = a.save_state().expect("an Audio Unit has a state");
    println!("state of {} bytes", state.len());
    let b = loaded("AUDelay");
    assert!(
        (b.param(time) - 0.25).abs() > 0.01,
        "a new unit has its default, not {}",
        b.param(time)
    );
    assert!(b.load_state(&state));
    assert!(
        (b.param(time) - 0.25).abs() < 1e-3,
        "restored: {}",
        b.param(time)
    );
    assert!(!b.load_state(b"not a property list"));
}

#[test]
fn the_instrument_plays_the_note_it_is_sent_and_stops() {
    let instance = loaded("DLSMusicDevice");
    let mut processor = instance.processor();
    let before = play(&mut processor, 40, |_| 0.0);
    assert!(
        energy(&before) < 1e-6,
        "silent before a note ({})",
        energy(&before)
    );
    processor.send_midi(MidiEvent::note_on(0, 0, 69, 110));
    let held = play(&mut processor, 200, |_| 0.0);
    let onset = held.iter().position(|s| s.abs() > 0.001);
    let tone = &held[2_400..2_400 + 16_384];
    let (a, below, above) = (
        power_at(tone, 440.0),
        power_at(tone, 415.3),
        power_at(tone, 466.16),
    );
    println!("onset at sample {onset:?}; power at 440 Hz {a}, G# {below}, A# {above}");
    assert!(energy(tone) > 0.1, "the note sounds ({})", energy(tone));
    assert!(a > 10.0 * below && a > 10.0 * above, "it is an A");
    processor.send_midi(MidiEvent::note_off(0, 0, 69));
    play(&mut processor, 750, |_| 0.0);
    let after = play(&mut processor, 128, |_| 0.0);
    println!(
        "energy held {}, two seconds after release {}",
        energy(tone),
        energy(&after)
    );
    assert!(
        energy(&after) < energy(tone) / 100.0,
        "the released note dies away"
    );
}
