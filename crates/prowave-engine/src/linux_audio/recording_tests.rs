//! Recording and monitoring through JACK and PipeWire, against real servers with no sound card
//! (`jackd -d dummy`, a PipeWire with a null sink and a virtual source), so ignored unless
//! asked for:
//!
//! - `jackd -d dummy -r 48000 -p 256`, then
//!   `cargo test -p prowave-engine --lib -- --ignored jack_ --test-threads=1`;
//! - a `pipewire` with a session manager, a sink and a source, then `... -- --ignored
//!   pipewire_`, and `pw-jack cargo test ... -- --ignored through_pwjack`.
//!   `pipewire_says_when_the_server_stops` also needs `PROWAVE_TEST_PIPEWIRE`, a script that
//!   stops the server with the argument `stop` and starts it without.
//!
//! Signals are wired with `jack_connect` and `pw-link`.

use super::latency::{measure, Route};
use crate::{
    AudioFile, Capture, Command, Engine, InputSource, MonitorTrack, Recorded, Song, TrackMix,
    JACK_DEVICE, MAX_MONITORS, PIPEWIRE_DEVICE,
};
use std::path::Path;
use std::process::{Child, Stdio};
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

/// Runs a command, again until it succeeds (ports appear a moment after their client).
fn run(command: &str, args: &[&str]) {
    let done = eventually(|| {
        std::process::Command::new(command)
            .args(args)
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    });
    assert!(done, "{command} {args:?}");
}

fn start(device: &str, buffer: Option<u32>) -> Engine {
    match Engine::start_on(Some(device), buffer) {
        Ok(engine) => engine,
        Err(e) => panic!("{device}: {e}"),
    }
}

fn open(device: &str) -> Capture {
    match Capture::open(Some(device)) {
        Ok(capture) => capture,
        Err(e) => panic!("{device}: {e}"),
    }
}

/// The samples of a recorded mono file.
fn samples(path: &Path) -> Vec<f32> {
    let bytes = std::fs::read(path).unwrap_or_default();
    let file = AudioFile::open(path);
    assert!(matches!(&file, Ok(f) if f.channels == 1), "{file:?}");
    bytes
        .get(44..)
        .unwrap_or_default()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}

/// Records a second of the engine's test tone, played at 1000 Hz through the output and wired
/// back into the input by `wire`, and checks what came out of the file.
fn record_the_tone(mut engine: Engine, mut capture: Capture, wire: impl FnOnce()) -> Recorded {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let path = dir.path().join("take.wav");
    assert!(engine.send(Command::SetTestTone {
        hz: 1000.0,
        gain: 0.5
    }));
    wire();
    assert!(eventually(|| capture.frames_received() > 9_600));
    std::thread::sleep(Duration::from_millis(300));
    let output_latency = engine.state().output_latency_us;
    let id = capture
        .start(&path, InputSource::Mono(0), output_latency)
        .unwrap_or_else(|e| panic!("{e}"));
    std::thread::sleep(Duration::from_secs(1));
    let done = capture.stop(id).unwrap_or_else(|e| panic!("{e}"));
    assert!(!done.lost && done.sample_rate == engine.sample_rate());
    let heard = samples(&path);
    assert_eq!(heard.len() as u64, done.frames);
    let second = done.sample_rate as usize;
    assert!(heard.len() > second * 9 / 10, "{} frames", heard.len());
    let peak = heard.iter().fold(0f32, |m, s| m.max(s.abs()));
    // The master fader (0.8) applies.
    assert!((peak - 0.4).abs() < 0.005, "peak {peak}");
    // Every sample of a 1 kHz sine at 48 kHz follows from the two before it: no gap, no jump.
    let turn = 2.0 * (std::f32::consts::TAU * 1000.0 / done.sample_rate as f32).cos();
    let worst = heard
        .windows(3)
        .map(|w| (w[2] - turn * w[1] + w[0]).abs())
        .fold(0f32, f32::max);
    assert!(worst < 1e-3, "a break in the tone: {worst}");
    println!(
        "recorded {} frames, peak {peak:.4}, delay reported {} frames",
        done.frames, done.latency_frames
    );
    done
}

#[test]
#[ignore = "needs a running JACK server"]
fn jack_records_what_comes_in() {
    let inputs = crate::input_devices();
    assert!(
        inputs.iter().any(|d| d.id == JACK_DEVICE && d.channels > 0),
        "{inputs:?}"
    );
    let engine = start(JACK_DEVICE, None);
    let capture = open(JACK_DEVICE);
    assert_eq!(capture.device_id(), JACK_DEVICE);
    let done = record_the_tone(engine, capture, || {
        run("jack_connect", &["ProWave:out_1", "ProWave input:in_1"]);
    });
    // The server's playback and capture port latencies.
    assert!(done.latency_frames > 0);
}

#[test]
#[ignore = "needs a running PipeWire server with a session manager, a sink and a source"]
fn pipewire_records_what_comes_in() {
    let inputs = crate::input_devices();
    assert!(
        inputs
            .iter()
            .any(|d| d.id == PIPEWIRE_DEVICE && d.channels > 0),
        "{inputs:?}"
    );
    let engine = start(PIPEWIRE_DEVICE, Some(256));
    let capture = open(PIPEWIRE_DEVICE);
    let done = record_the_tone(engine, capture, || {
        // The default sink's monitor beside the (silent) default source.
        run(
            "sh",
            &[
                "-c",
                "pw-link -l >/dev/null && pw-link prowave:output_FL prowave-input:input_FL",
            ],
        );
    });
    assert!(done.latency_frames > 0);
}

/// Has the engine monitor Input 1 on a track, and measures the way from its first input to its
/// first output with a probe client. The probe's own loop costs the server one period.
fn monitoring_delay(period: u32) -> usize {
    let mut engine = start(JACK_DEVICE, Some(period));
    let feed = engine.take_slipstream_feed();
    assert!(feed.is_some() && engine.send(Command::SetInput(feed)));
    let song = Song::new(Vec::new(), vec![TrackMix::default()]);
    assert!(engine.send(Command::SetSong(Box::new(song))));
    let mut tracks = [MonitorTrack::default(); MAX_MONITORS];
    tracks[0] = MonitorTrack {
        track: 0,
        channel: 0,
        stereo: false,
    };
    assert!(engine.send(Command::SetMonitors { tracks, count: 1 }));
    let route = Route::Ports {
        playback: "ProWave:in_1".into(),
        capture: "ProWave:out_1".into(),
    };
    let found = measure(None, &route).unwrap_or_else(|e| panic!("{period}: {e}"));
    assert!(found.correlation > 0.99, "{found:?}");
    let added = found.round_trip - period as usize;
    println!(
        "period {period}: probe round trip {} samples, {added} added by monitoring",
        found.round_trip
    );
    added
}

#[test]
#[ignore = "needs a running JACK server"]
fn jack_monitors_its_input_without_delay_of_its_own() {
    // Short periods, and one longer than the longest backlog the monitor keeps.
    for period in [64, 256, 2048] {
        let added = monitoring_delay(period);
        assert!(added <= 2, "period {period}: {added} samples");
    }
}

/// The same way through PipeWire: the recorder's capture stream feeds the engine's playback
/// stream, as the app does, and the probe goes through PipeWire's JACK library.
#[test]
#[ignore = "needs a running PipeWire server; run with `pw-jack`"]
fn monitoring_through_pwjack() {
    for period in [128u32, 256, 1024] {
        let mut engine = start(PIPEWIRE_DEVICE, Some(period));
        let mut capture = open(PIPEWIRE_DEVICE);
        let mut feed = capture.take_monitor_feed();
        if let Some(f) = feed.as_mut() {
            f.same_graph();
        }
        assert!(feed.is_some() && engine.send(Command::SetInput(feed)));
        let song = Song::new(Vec::new(), vec![TrackMix::default()]);
        assert!(engine.send(Command::SetSong(Box::new(song))));
        let mut tracks = [MonitorTrack::default(); MAX_MONITORS];
        tracks[0] = MonitorTrack {
            track: 0,
            channel: 0,
            stereo: false,
        };
        assert!(engine.send(Command::SetMonitors { tracks, count: 1 }));
        std::thread::sleep(Duration::from_millis(500));
        let route = Route::Ports {
            playback: "prowave-input:input_FL".into(),
            capture: "prowave:output_FL".into(),
        };
        for _ in 0..2 {
            let found = measure(None, &route).unwrap_or_else(|e| panic!("{period}: {e}"));
            assert!(found.correlation > 0.99, "{found:?}");
            println!(
                "period {period}: probe period {}, round trip {} samples",
                found.buffer, found.round_trip
            );
            // At most a period late between the two streams, and the 10 ms the monitor keeps.
            let most = found.buffer as usize + period as usize + 1_440;
            assert!(found.round_trip <= most, "{found:?}");
        }
    }
}

#[test]
#[ignore = "needs a running JACK server"]
fn jack_answers_the_recording_delay_measurement() {
    // No cable on the dummy driver: the two ports are joined while the probe is up.
    let cable = std::thread::spawn(|| {
        run(
            "jack_connect",
            &["prowave-latency:out_1", "prowave-latency:in_1"],
        );
    });
    let found = crate::measure_loopback(Some(JACK_DEVICE), None, 0, None)
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(cable.join().is_ok());
    println!("{found:?}");
    assert!(found.reported_frames > 0 && found.confidence > 0.9);
    // Without the cable nothing comes back.
    assert_eq!(
        crate::measure_loopback(Some(JACK_DEVICE), None, 0, None),
        Err(crate::LoopbackError::NotHeard)
    );
    for (output, input) in [(Some(PIPEWIRE_DEVICE), None), (None, Some(JACK_DEVICE))] {
        let refused = crate::measure_loopback(output, input, 0, None);
        assert!(matches!(refused, Err(crate::LoopbackError::Backend(_))));
    }
}

/// A `jackd -d dummy` of the test's own, under the name the client libraries are told.
struct Server(Child);

impl Server {
    fn start(name: &str) -> Self {
        let child = std::process::Command::new("jackd")
            .args(["-n", name, "-r", "-d", "dummy", "-r", "48000", "-p", "256"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("jackd: {e}"));
        let server = Self(child);
        assert!(eventually(super::jack::available), "jackd did not start");
        server
    }

    fn stop(mut self, signal: &str) {
        run("kill", &[signal, &self.0.id().to_string()]);
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "starts and stops a jackd of its own"]
fn jack_says_when_the_server_stops() {
    let name = format!("prowave-test-{}", std::process::id());
    let before = std::env::var_os("JACK_DEFAULT_SERVER");
    std::env::set_var("JACK_DEFAULT_SERVER", &name);
    // A server that stops, and one that dies.
    for signal in ["-TERM", "-KILL"] {
        let server = Server::start(&name);
        let engine = start(JACK_DEVICE, None);
        let capture = open(JACK_DEVICE);
        assert!(eventually(|| capture.frames_received() > 0));
        assert!(!engine.is_lost() && !capture.failed());
        server.stop(signal);
        assert!(eventually(|| engine.is_lost()), "{signal}: engine");
        assert!(eventually(|| capture.failed()), "{signal}: capture");
        // Leaving a server that is gone neither hangs nor crashes.
        drop((engine, capture));
        assert!(Engine::start_on(Some(JACK_DEVICE), None).is_err());
        assert!(Capture::open(Some(JACK_DEVICE)).is_err());
    }
    let server = Server::start(&name);
    let mut engine = start(JACK_DEVICE, None);
    assert!(engine.send(Command::Play));
    assert!(eventually(|| engine.state().position_beats > 1.0));
    drop(engine);
    server.stop("-TERM");
    match before {
        Some(name) => std::env::set_var("JACK_DEFAULT_SERVER", name),
        None => std::env::remove_var("JACK_DEFAULT_SERVER"),
    }
}

#[test]
#[ignore = "stops and starts the PipeWire server (PROWAVE_TEST_PIPEWIRE)"]
fn pipewire_says_when_the_server_stops() {
    let script = std::env::var("PROWAVE_TEST_PIPEWIRE").unwrap_or_default();
    assert!(!script.is_empty(), "PROWAVE_TEST_PIPEWIRE is not set");
    let server = |argument: &str| {
        let status = std::process::Command::new(&script)
            .arg(argument)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .status();
        assert!(status.is_ok_and(|s| s.success()), "{script} {argument}");
    };
    let engine = start(PIPEWIRE_DEVICE, None);
    let capture = open(PIPEWIRE_DEVICE);
    assert!(eventually(|| capture.frames_received() > 0));
    assert!(!engine.is_lost() && !capture.failed());
    server("stop");
    assert!(eventually(|| engine.is_lost()), "engine");
    assert!(eventually(|| capture.failed()), "capture");
    drop((engine, capture));
    assert!(Engine::start_on(Some(PIPEWIRE_DEVICE), None).is_err());
    server("start");
    let mut engine = start(PIPEWIRE_DEVICE, None);
    assert!(engine.send(Command::Play));
    assert!(eventually(|| engine.state().position_beats > 1.0));
}
