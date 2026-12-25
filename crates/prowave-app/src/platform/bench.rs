//! `prowave --bench <file>`: measures the lightweight targets of LINUX-MACOS-LIGHTWEIGHT.md in
//! a release build and writes them to `<file>` as `key=value` lines, for `cargo xtask bench`:
//!
//! - `startup_ms`: from `main` to the first frame on screen
//! - `idle_rss_mb`: memory in use with an empty project, once the window has settled
//! - `dsp24_load`: time to render 24 playing software-instrument tracks, as a share of the
//!   audio's own length (0.15 = 15 % of one CPU core)
//! - `dsp24_rss_mb`: memory in use after that render
//!
//! In bench mode the program reads and changes none of the user's state (recent projects,
//! updates). When no window can be opened (a build server without a display), only the DSP
//! numbers are written, with `window_error`. `PROWAVE_BENCH_TRACKS=1000` measures with a song
//! of that many tracks.
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui::Window;
use prowave_studio::bench::{dsp_lines, rss_mb};

pub const ARG: &str = "--bench";

/// Frames to draw after the first one before measuring idle memory (fonts, GPU buffers and
/// the audio device are all set up by then).
const SETTLE_FRAMES: u32 = 60;

/// The report file given after `--bench`, when the program runs as a benchmark.
pub fn requested(args: &[OsString]) -> Option<PathBuf> {
    let at = args.iter().position(|a| a == ARG)?;
    args.get(at + 1).map(PathBuf::from)
}

/// Collects the numbers while the program runs and writes the report.
pub struct Probe {
    out: PathBuf,
    started: Instant,
    frames: u32,
    startup_ms: Option<f64>,
}

impl Probe {
    /// `started` is when `main` began.
    pub fn new(out: PathBuf, started: Instant) -> Self {
        Self {
            out,
            started,
            frames: 0,
            startup_ms: None,
        }
    }

    /// Draws frames until the window has settled, writes the report and quits.
    pub fn watch(mut self, window: &Window) {
        window.on_next_frame(move |window, cx| {
            self.frames += 1;
            // The first call comes before the first frame is shown.
            if self.frames == 2 {
                self.startup_ms = Some(self.started.elapsed().as_secs_f64() * 1000.0);
            }
            if self.frames < SETTLE_FRAMES {
                window.refresh();
                self.watch(window);
                return;
            }
            self.finish();
            cx.quit();
        });
    }

    fn finish(&self) {
        let mut report = String::new();
        if let Some(ms) = self.startup_ms {
            let _ = writeln!(report, "startup_ms={ms:.1}");
        }
        if let Some(mb) = rss_mb() {
            let _ = writeln!(report, "idle_rss_mb={mb:.1}");
        }
        dsp_lines(&mut report);
        write_report(&self.out, &report);
    }
}

fn write_report(out: &Path, report: &str) {
    if let Err(e) = std::fs::write(out, report) {
        tracing::error!("bench: cannot write {}: {e}", out.display());
    }
}

/// The window could not be opened: report the DSP numbers and why there are no others.
pub fn report_without_window(out: &Path, error: &str) {
    let mut report = format!("window_error={}\n", error.replace('\n', " "));
    dsp_lines(&mut report);
    write_report(out, &report);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bench_flag_takes_the_report_file() {
        let args: Vec<OsString> = vec!["--play".into(), ARG.into(), "out.txt".into()];
        assert_eq!(requested(&args), Some(PathBuf::from("out.txt")));
        assert_eq!(requested(&[ARG.into()]), None, "no file, no bench");
        assert_eq!(requested(&[]), None);
    }
}
