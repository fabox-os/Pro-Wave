//! `cargo xtask reaper-bench --reaper <program> [--tracks N] [--seconds S] [--runs R]
//! [--threads T]`: renders the same songs offline in Pro Wave (`prowave --mix-bench`) and in
//! REAPER, and prints the time each took. REAPER is not part of this repository: get it from
//! reaper.fm, unpack it outside the tree and name its program. It needs a display (run under
//! `xvfb-run -a` without one).
//! Linux only: processor time is read from `/proc`.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Builds the REAPER twin of the song `prowave --mix-bench` made, and an empty song whose render
/// measures what starting REAPER costs.
const BUILD: &str = include_str!("reaper_build.lua");

/// The longest one program run may take before it is stopped.
const TIMEOUT: Duration = Duration::from_secs(900);
/// Linux's clock ticks per second in `/proc/<pid>/stat`.
const TICKS: f64 = 100.0;

struct Options {
    reaper: PathBuf,
    tracks: u32,
    seconds: u32,
    runs: u32,
    /// Pro Wave's Processing Threads; `None` is Automatic.
    threads: Option<u32>,
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        reaper: PathBuf::new(),
        tracks: 32,
        seconds: 60,
        runs: 3,
        threads: None,
    };
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let number = || {
            value
                .parse::<u32>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| format!("{flag} takes a number above 0"))
        };
        match flag.as_str() {
            "--reaper" => o.reaper = PathBuf::from(value),
            "--tracks" => o.tracks = number()?,
            "--seconds" => o.seconds = number()?,
            "--runs" => o.runs = number()?,
            "--threads" => o.threads = Some(number()?),
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    if !o.reaper.is_file() {
        return Err("name REAPER's program with --reaper".into());
    }
    Ok(o)
}

/// Processor time of the children waited for so far, in seconds.
fn children_cpu() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    // The fields after the name in brackets start with the third; 16 and 17 are cutime, cstime.
    let fields: Vec<&str> = stat
        .rsplit_once(") ")
        .map_or("", |(_, rest)| rest)
        .split(' ')
        .collect();
    let ticks = |i: usize| fields.get(i).and_then(|f| f.parse::<f64>().ok());
    (ticks(13).unwrap_or(0.0) + ticks(14).unwrap_or(0.0)) / TICKS
}

struct Timed {
    wall: f64,
    cpu: f64,
    out: String,
}

/// Runs `command` to its end, its output kept in `log`.
fn timed(command: &mut Command, log: &Path) -> Result<Timed, String> {
    let file = std::fs::File::create(log).map_err(|e| e.to_string())?;
    let errors = file.try_clone().map_err(|e| e.to_string())?;
    let cpu = children_cpu();
    let began = Instant::now();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(errors)
        .spawn()
        .map_err(|e| format!("cannot start {command:?}: {e}"))?;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if began.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{command:?} took too long"));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let out = std::fs::read_to_string(log).unwrap_or_default();
    if !status.success() {
        return Err(format!(
            "{command:?} failed ({status}): see {}",
            log.display()
        ));
    }
    Ok(Timed {
        wall: began.elapsed().as_secs_f64(),
        cpu: children_cpu() - cpu,
        out,
    })
}

/// Peak and RMS of the first channel of a PCM WAVE file of 24 bits, and its frames.
fn level(path: &Path) -> Result<(f64, f64, usize), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let u32_at = |i: usize| -> Option<usize> {
        Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?) as usize)
    };
    let (mut at, mut block) = (12, 0);
    while let Some(size) = u32_at(at + 4) {
        let body = bytes.get(at + 8..at + 8 + size).ok_or("a cut chunk")?;
        match &bytes[at..at + 4] {
            b"fmt " => {
                block = usize::from(*body.get(12).ok_or("a short format")?);
                if body.get(14) != Some(&24) {
                    return Err("not a 24-bit file".into());
                }
            }
            b"data" if block >= 3 => {
                let (mut peak, mut squares, mut frames) = (0f64, 0f64, 0usize);
                for frame in body.chunks_exact(block) {
                    let v = i32::from_le_bytes([0, frame[0], frame[1], frame[2]]) >> 8;
                    let v = f64::from(v) / 8_388_608.0;
                    peak = peak.max(v.abs());
                    squares += v * v;
                    frames += 1;
                }
                return Ok((peak, (squares / frames.max(1) as f64).sqrt(), frames));
            }
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    Err(format!("{}: no audio", path.display()))
}

fn db(v: f64) -> f64 {
    20.0 * v.max(1e-9).log10()
}

/// The fastest of the runs: other work on the machine only ever adds time.
fn best(a: Timed, b: Option<Timed>) -> Timed {
    match b {
        Some(b) if b.wall < a.wall => b,
        _ => a,
    }
}

fn song(o: &Options, root: &Path, prowave: &Path, mode: &str) -> Result<(), String> {
    let folder = root.join(mode);
    // The files of an earlier run may be of another length.
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let home = root.join("home");
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;

    let ours = || {
        let mut c = Command::new(prowave);
        c.arg("--mix-bench")
            .arg(&folder)
            .args([o.tracks.to_string(), o.seconds.to_string()])
            .arg(mode)
            .args(o.threads.map(|n| n.to_string()));
        c
    };
    // The first run also makes the source files.
    timed(&mut ours(), &folder.join("prowave-first.log"))?;
    let mut pro: Option<Timed> = None;
    for _ in 0..o.runs {
        pro = Some(best(timed(&mut ours(), &folder.join("prowave.log"))?, pro));
    }
    let pro = pro.ok_or("no run")?;
    let render_secs = pro
        .out
        .lines()
        .find_map(|l| l.strip_prefix("render_secs="))
        .and_then(|v| v.parse::<f64>().ok())
        .ok_or("prowave printed no time")?;

    let script = folder.join("build.lua");
    std::fs::write(&script, BUILD).map_err(|e| e.to_string())?;
    let reaper = || {
        let mut c = Command::new(&o.reaper);
        c.env("HOME", &home);
        c
    };
    let mut build = reaper();
    build
        .args(["-nosplash", "-new", "-ignoreerrors"])
        .arg(&script)
        .env("BENCH_DIR", &folder)
        .env("BENCH_TRACKS", o.tracks.to_string())
        .env("BENCH_SECONDS", o.seconds.to_string())
        .env("BENCH_FX", if mode == "fx" { "1" } else { "0" });
    timed(&mut build, &folder.join("reaper-build.log"))?;
    let made = std::fs::read_to_string(folder.join("build.txt"))
        .map_err(|_| "REAPER did not run the build script".to_string())?;
    if !made.ends_with("done\n") {
        return Err(format!("REAPER could not build the song:\n{made}"));
    }
    let render = |name: &str| -> Result<Timed, String> {
        let mut c = reaper();
        c.arg("-renderproject").arg(folder.join(name));
        timed(&mut c, &folder.join("reaper-render.log"))
    };
    let (mut full, mut start): (Option<Timed>, Option<Timed>) = (None, None);
    for _ in 0..o.runs {
        let _ = std::fs::remove_file(folder.join("reaper.wav"));
        full = Some(best(render("project.rpp")?, full));
        start = Some(best(render("empty.rpp")?, start));
    }
    let (full, start) = (full.ok_or("no run")?, start.ok_or("no run")?);

    let (peak_a, rms_a, frames_a) = level(&folder.join("prowave.wav"))?;
    let (peak_b, rms_b, frames_b) = level(&folder.join("reaper.wav"))?;
    let secs = f64::from(o.seconds);
    println!(
        "\n== {mode}: {} tracks, {} s at 48 kHz ==",
        o.tracks, o.seconds
    );
    print!("{made}");
    println!(
        "Pro Wave: render {render_secs:.2} s ({:.1}x real time); whole program {:.2} s, {:.2} s of processor",
        secs / render_secs,
        pro.wall,
        pro.cpu
    );
    let net = (full.wall - start.wall).max(0.001);
    println!(
        "REAPER:   render {net:.2} s ({:.1}x real time); whole program {:.2} s, {:.2} s of processor (of which starting: {:.2} s, {:.2} s)",
        secs / net,
        full.wall,
        full.cpu,
        start.wall,
        start.cpu
    );
    println!(
        "output:   Pro Wave peak {:.2} dB, RMS {:.2} dB, {frames_a} frames; REAPER peak {:.2} dB, RMS {:.2} dB, {frames_b} frames",
        db(peak_a),
        db(rms_a),
        db(peak_b),
        db(rms_b)
    );
    Ok(())
}

fn run(root: &Path, args: &[String]) -> Result<(), String> {
    let o = options(args)?;
    let built = Command::new(env!("CARGO"))
        .args(["build", "--release", "-p", "prowave-app"])
        .current_dir(root)
        .status()
        .map_err(|e| e.to_string())?;
    if !built.success() {
        return Err("the release build failed".into());
    }
    let out = root.join("target/reaper-bench");
    let prowave = root.join("target/release/prowave");
    for mode in ["plain", "fx"] {
        song(&o, &out, &prowave, mode)?;
    }
    Ok(())
}

pub(crate) fn reaper_bench(root: &Path, args: &[String]) -> bool {
    run(root, args)
        .map_err(|e| eprintln!("reaper-bench: {e}"))
        .is_ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_level_of_a_24_bit_file_is_read_and_junk_is_an_error() {
        let mut wav = b"RIFF\0\0\0\0WAVE".to_vec();
        wav.extend_from_slice(b"fmt \x10\0\0\0\x01\0\x01\0");
        wav.extend_from_slice(&[0x80, 0xbb, 0, 0, 0x80, 0x32, 0x02, 0, 3, 0, 24, 0]);
        // Half scale up, half scale down.
        wav.extend_from_slice(b"data\x06\0\0\0\0\0\x40\0\0\xc0");
        let dir = std::env::temp_dir().join(format!("reaper-level-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.wav");
        std::fs::write(&path, &wav).unwrap();
        assert_eq!(level(&path).unwrap(), (0.5, 0.5, 2));
        for cut in [0, 13, 30, wav.len() - 3] {
            std::fs::write(&path, &wav[..cut]).unwrap();
            assert!(level(&path).is_err(), "cut at {cut}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn options_need_reaper_and_numbers_above_zero() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(options(&args(&[])).is_err());
        assert!(options(&args(&["--tracks", "0"])).is_err());
        assert!(options(&args(&["--tracks"])).is_err());
        assert!(options(&args(&["--loud", "1"])).is_err());
        let me = std::env::current_exe().unwrap();
        let o = options(&args(&["--reaper", me.to_str().unwrap(), "--runs", "7"])).unwrap();
        assert_eq!((o.tracks, o.seconds, o.runs), (32, 60, 7));
        assert_eq!(o.threads, None);
        let line = ["--reaper", me.to_str().unwrap(), "--threads", "1"];
        assert_eq!(options(&args(&line)).unwrap().threads, Some(1));
    }
}
