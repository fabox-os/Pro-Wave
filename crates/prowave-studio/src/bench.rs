//! The DSP side of `prowave --bench` (the lightweight targets of
//! LINUX-MACOS-LIGHTWEIGHT.md): songs to measure with, played offline through the engine. The
//! window's numbers, and the report `cargo xtask bench` reads, are the program's.
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::model::{Project, TrackKind};

/// Tracks, sample rate, callback size and length of the DSP measurement.
const DSP_TRACKS: usize = 24;
const SAMPLE_RATE: u32 = 48_000;
const BLOCK_FRAMES: usize = 256;
const RENDER_SECS: f64 = 20.0;

/// A project of `n` tracks cloned from the demo's, each with its regions: to see how the
/// interface copes with a big song (`PROWAVE_BENCH_TRACKS=1000`).
pub fn many_tracks(n: usize) -> Project {
    let mut p = Project::demo();
    let base: Vec<_> = p
        .tracks
        .iter()
        .filter(|t| t.kind != TrackKind::Output)
        .cloned()
        .collect();
    p.tracks = (0..n)
        .map(|i| {
            let mut t = base[i % base.len()].clone();
            t.name = format!("Track {}", i + 1);
            t
        })
        .collect();
    p.position_beats = 0.0;
    p
}

/// Resident memory of this process, in MiB.
pub fn rss_mb() -> Option<f64> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let pid = sysinfo::get_current_pid().ok()?;
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    Some(sys.process(pid)?.memory() as f64 / (1024.0 * 1024.0))
}

/// A project with [`DSP_TRACKS`] software-instrument tracks, each playing a 12-bar region of
/// the demo song's notes.
pub fn dsp_project() -> Project {
    let mut p = Project::demo();
    let midi: Vec<_> = p
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Instrument || t.kind == TrackKind::Drummer)
        .cloned()
        .collect();
    p.tracks = (0..DSP_TRACKS)
        .map(|i| {
            let mut t = midi[i % midi.len()].clone();
            t.name = format!("Track {}", i + 1);
            t
        })
        .collect();
    p.position_beats = 0.0;
    p
}

/// What an offline render produced.
pub struct Render {
    /// Time spent in the engine, and the length of the audio it made.
    pub busy: Duration,
    pub audio_secs: f64,
    /// Loudest output sample.
    pub peak: f32,
    /// Output samples that were NaN or infinite.
    pub non_finite: usize,
    /// Tracks whose peak meter went NaN or infinite at some point.
    pub bad_meters: Vec<usize>,
}

/// Plays `p` from the start for `secs` through the engine, offline (no sound card), with each
/// track's Library patch, the way the app sends them.
pub fn render(p: &Project, secs: f64) -> Render {
    use prowave_engine::{Command, EngineCore, Shared};
    use std::sync::Arc;

    let (mut tx, rx) = rtrb::RingBuffer::<Command>::new(1024);
    let (trash_tx, mut trash_rx) = rtrb::RingBuffer::new(64);
    let shared = Arc::new(Shared::new());
    let mut core = EngineCore::new(SAMPLE_RATE, rx, trash_tx, shared.clone());
    let mut state = core.take_state_reader().expect("state reader");
    let mut commands = vec![
        Command::SetSong(Box::new(crate::engine_sync::offline_song(p))),
        Command::SetTempoMap(Box::new(p.tempo_map())),
        Command::SetCycle {
            on: true,
            start_beat: 0.0,
            end_beat: p.bar_to_beats(12.0),
        },
    ];
    for (i, t) in p.tracks.iter().enumerate() {
        commands.push(Command::SetTrackPatch {
            track: i as u16,
            patch: crate::patches::synth_patch(t),
        });
    }
    commands.push(Command::SetPosition { beat: 0.0 });
    commands.push(Command::Play);
    for cmd in commands {
        if tx.push(cmd).is_err() {
            tracing::warn!("bench: engine command queue full");
        }
    }

    let mut out = vec![0.0f32; BLOCK_FRAMES * 2];
    let blocks = (secs * SAMPLE_RATE as f64 / BLOCK_FRAMES as f64).ceil() as usize;
    let mut r = Render {
        busy: Duration::ZERO,
        audio_secs: (blocks * BLOCK_FRAMES) as f64 / SAMPLE_RATE as f64,
        peak: 0.0,
        non_finite: 0,
        bad_meters: Vec::new(),
    };
    for _ in 0..blocks {
        let t0 = Instant::now();
        core.process(&mut out);
        r.busy += t0.elapsed();
        for s in &out {
            if s.is_finite() {
                r.peak = r.peak.max(s.abs());
            } else {
                r.non_finite += 1;
            }
        }
        for i in 0..p.tracks.len() {
            let (l, rr) = state.read().track_peaks(i);
            if !(l.is_finite() && rr.is_finite()) && !r.bad_meters.contains(&i) {
                r.bad_meters.push(i);
            }
        }
        while trash_rx.pop().is_ok() {}
    }
    r
}

/// Renders [`RENDER_SECS`] of [`dsp_project`] and returns the render time as a share of the
/// audio's length, and the loudest sample (to prove it played).
pub fn dsp_load() -> (f64, f32) {
    let r = render(&dsp_project(), RENDER_SECS);
    (r.busy.as_secs_f64() / r.audio_secs, r.peak)
}

/// Appends the DSP measurement to the report, as `key=value` lines.
pub fn dsp_lines(report: &mut String) {
    let (load, peak) = dsp_load();
    let _ = writeln!(report, "dsp24_load={load:.4}");
    let _ = writeln!(report, "dsp24_peak={peak:.3}");
    if let Some(mb) = rss_mb() {
        let _ = writeln!(report, "dsp24_rss_mb={mb:.1}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dsp_project_has_24_playing_instrument_tracks() {
        let p = dsp_project();
        assert_eq!(p.tracks.len(), DSP_TRACKS);
        assert!(p
            .tracks
            .iter()
            .all(|t| t.kind != TrackKind::Audio && !t.regions.is_empty()));
        assert!(!crate::engine_sync::offline_song(&p).notes.is_empty());
    }
}
