//! Against real servers, so ignored unless asked for:
//! `jackd -d dummy -r 48000 -p 256` then
//! `cargo test -p prowave-engine --lib -- --ignored jack_ --test-threads=1` (the period is the
//! server's, shared by every client), and for PipeWire a
//! running `pipewire` with a session manager and an output, then `... -- --ignored pipewire_`.

use super::jack::{Client, Events, Wiring};
use super::latency::{measure, Route};
use super::Duplex;
use crate::{Command, Engine, JACK_DEVICE, PIPEWIRE_DEVICE};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Whether `check` becomes true within five seconds.
fn eventually(mut check: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
#[ignore = "needs a running JACK server"]
fn jack_loopback_takes_one_period() {
    for buffer in [256, 64] {
        let found = measure(Some(buffer), &Route::Loopback);
        assert!(
            matches!(found, Ok(m) if m.buffer == buffer && m.round_trip == buffer as usize),
            "{buffer}: {found:?}"
        );
    }
}

/// Keeps the loudest sample heard, in millionths.
struct Meter(Arc<AtomicU32>);

impl Duplex for Meter {
    fn block(&mut self, input: Option<&[f32]>, output: &mut [f32]) {
        output.fill(0.0);
        let peak = input
            .unwrap_or(&[])
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()));
        self.0.fetch_max((peak * 1e6) as u32, Ordering::Relaxed);
    }
}

#[test]
#[ignore = "needs a running JACK server"]
fn jack_carries_the_engines_sound() {
    let devices = crate::output_devices();
    assert!(devices.iter().any(|d| d.id == JACK_DEVICE), "{devices:?}");
    let engine = Engine::start_on(Some(JACK_DEVICE), Some(128));
    let Ok(mut engine) = engine else {
        panic!("{:?}", engine.err());
    };
    assert_eq!(
        (engine.device_name(), engine.device_id()),
        ("JACK", Some(JACK_DEVICE))
    );
    assert!(
        engine.is_slipstream(),
        "a duplex client monitors its own input"
    );
    assert!(engine.take_slipstream_feed().is_some());
    assert!(eventually(|| engine.state().block_frames == 128));
    // A second client listens to the engine's left output.
    let heard = Arc::new(AtomicU32::new(0));
    let listener = Client::open("prowave-listener", None, 2, |_| 2).and_then(|(client, _)| {
        let wiring = Wiring::Named {
            playback: "prowave-listener:in_2".into(),
            capture: "ProWave:out_1".into(),
        };
        let events = Events {
            xrun: Box::new(|| {}),
            lost: Arc::default(),
        };
        client.start(Box::new(Meter(Arc::clone(&heard))), events, &wiring)
    });
    let Ok(_listener) = listener else {
        panic!("{:?}", listener.err());
    };
    assert!(engine.send(Command::SetMetronome { on: true }));
    assert!(engine.send(Command::Play));
    assert!(
        eventually(|| heard.load(Ordering::Relaxed) > 50_000),
        "the metronome is heard through JACK: {}",
        heard.load(Ordering::Relaxed)
    );
}

#[test]
#[ignore = "needs a running PipeWire server with a session manager and an output"]
fn pipewire_plays_the_engine() {
    let devices = crate::output_devices();
    assert!(
        devices.iter().any(|d| d.id == PIPEWIRE_DEVICE),
        "{devices:?}"
    );
    let engine = Engine::start_on(Some(PIPEWIRE_DEVICE), Some(256));
    let Ok(mut engine) = engine else {
        panic!("{:?}", engine.err());
    };
    assert_eq!(engine.device_name(), "PipeWire");
    assert!(!engine.is_slipstream());
    assert!(engine.send(Command::SetMetronome { on: true }));
    assert!(engine.send(Command::Play));
    // The playhead moves only if PipeWire keeps calling.
    assert!(eventually(|| engine.state().position_beats > 2.0));
    assert!(engine.state().block_frames > 0);
    // Long enough for a recording of the sink's monitor to be made from outside.
    std::thread::sleep(Duration::from_secs(3));
}
