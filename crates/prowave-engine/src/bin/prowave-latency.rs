//! Measures the round-trip latency of a JACK (or, through `pw-jack`, PipeWire) setup.

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use prowave_engine::linux_audio::latency::{measure, Route};

    const USAGE: &str = "usage: prowave-latency [--buffer FRAMES] [--loopback] \
        [--playback PORT --capture PORT]\n\
        Without options the first physical output is measured into the first physical input: \
        join them with a cable and turn monitoring off.";

    let (mut buffer, mut loopback) = (None, false);
    let (mut playback, mut capture) = (None, None);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--buffer" => buffer = args.next().and_then(|n| n.parse::<u32>().ok()),
            "--loopback" => loopback = true,
            "--playback" => playback = args.next(),
            "--capture" => capture = args.next(),
            _ => {
                eprintln!("{USAGE}");
                return std::process::ExitCode::FAILURE;
            }
        }
    }
    let route = match (loopback, playback, capture) {
        (true, None, None) => Route::Loopback,
        (false, None, None) => Route::Physical,
        (false, Some(playback), Some(capture)) => Route::Ports { playback, capture },
        _ => {
            eprintln!("{USAGE}");
            return std::process::ExitCode::FAILURE;
        }
    };
    match measure(buffer, &route) {
        Ok(found) => {
            println!(
                "{} Hz, {} frames a callback: round trip {} samples = {:.2} ms \
                 (match {:.2}, {} late periods)",
                found.sample_rate,
                found.buffer,
                found.round_trip,
                found.round_trip_ms(),
                found.correlation,
                found.xruns
            );
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("prowave-latency measures JACK and runs on Linux only.");
}
