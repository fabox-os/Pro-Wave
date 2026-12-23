//! `prowave --mix-bench <folder> <tracks> <seconds> <plain|fx> [threads]`: makes a song of audio tracks over
//! generated files, saves it once as `<folder>/project.prowave`, renders it offline as a bounce
//! does into `<folder>/prowave.wav` and prints the time that took. `cargo xtask reaper-bench`
//! renders the same files in REAPER. With `fx` every track has an EQ, a compressor and a send to
//! a reverb. `threads` is the number of processing threads, Automatic without it. Use a new
//! folder for another song: files already there are used again.
use crate::egui_edge::ContextWaker;
use crate::model::{Insert, Project, Region, RegionParams, SendSlot, TrackKind};
use prowave_engine::{AudioFile, FxKind};
use std::ffi::OsString;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64};
use web_time::Instant;

pub(crate) const ARG: &str = "--mix-bench";
const RATE: u32 = 48_000;

/// The gains of the bells and shelves, set alike in REAPER: (Channel EQ band, Hz, dB).
const BANDS: [(usize, f32, f32); 3] = [(1, 120.0, 3.0), (3, 1_000.0, -4.0), (6, 8_000.0, 2.0)];

/// Runs the measurement if the command line asks for it; the process's exit code then.
pub(crate) fn requested(args: &[OsString]) -> Option<i32> {
    let [_, flag, folder, tracks, seconds, mode, rest @ ..] = args else {
        return None;
    };
    if flag != ARG || rest.len() > 1 {
        return None;
    }
    let number = |v: &OsString| v.to_str().and_then(|s| s.parse::<u32>().ok());
    // No thread count is Automatic; one that is no number is refused.
    let threads = match rest.first() {
        None => Some(None),
        Some(v) => number(v).filter(|n| *n > 0).map(Some),
    };
    let done = match (number(tracks), number(seconds), mode.to_str(), threads) {
        (
            Some(tracks @ 1..=256),
            Some(seconds @ 1..=3600),
            Some(mode @ ("plain" | "fx")),
            Some(threads),
        ) => {
            crate::audio_prefs::put_threads_in_force(threads);
            run(Path::new(folder), tracks, seconds, mode == "fx")
        }
        _ => Err("usage: --mix-bench <folder> <tracks> <seconds> <plain|fx> [threads]".to_string()),
    };
    Some(match done {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    })
}

/// The file of track `i`: a steady tone with a little noise, different on every track, made once.
fn source(folder: &Path, i: u32, seconds: u32) -> Result<AudioFile, String> {
    let path = folder.join(format!("src{i:03}.wav"));
    if !path.exists() {
        let hz = 55.0 * 2f32.powf((i % 48) as f32 / 12.0);
        let mut noise = 0x9e37_79b9_u32.wrapping_mul(i + 1);
        let samples: Vec<f32> = (0..RATE as usize * seconds as usize)
            .flat_map(|n| {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let tone = (std::f32::consts::TAU * hz * n as f32 / RATE as f32).sin();
                let s = 0.03 * tone + 0.004 * (noise as f32 / u32::MAX as f32 - 0.5);
                [s, s]
            })
            .collect();
        prowave_engine::write_wav(&path, &samples, RATE).map_err(|e| e.to_string())?;
    }
    AudioFile::open(&path).map_err(|e| e.to_string())
}

fn eq() -> Insert {
    let mut eq = Insert::new(FxKind::ChannelEq);
    for (band, hz, db) in BANDS {
        eq.params[band * 4] = 1.0;
        eq.params[band * 4 + 1] = hz;
        eq.params[band * 4 + 2] = db;
    }
    eq
}

fn song(folder: &Path, tracks: u32, seconds: u32, fx: bool) -> Result<Project, String> {
    let mut p = Project::empty();
    p.tracks.clear();
    // Unity, as REAPER's master.
    p.master_vol = 1.0;
    let ctx = egui::Context::default();
    let bars = seconds as f32 / 2.0; // 120 bpm in 4/4: a bar is two seconds.
    for i in 0..tracks {
        let file = source(folder, i, seconds)?;
        let t = p.add_track(TrackKind::Audio);
        let track = &mut p.tracks[t];
        track.regions.push(Region {
            name: track.name.clone(),
            start_bar: 1.0,
            len_bars: bars,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: Some(crate::import::audio_region(file, &ctx.waker())),
            params: RegionParams::default(),
            generated: None,
            aria: None,
            ..Default::default()
        });
        if fx {
            track.inserts = vec![eq(), Insert::new(FxKind::Compressor)];
            track.sends = vec![SendSlot {
                bus: Some(1),
                level: 0.3,
                ..SendSlot::default()
            }];
        }
    }
    if fx {
        if let Some(aux) = p.add_aux_for_bus(1) {
            p.tracks[aux].inserts = vec![Insert::new(FxKind::ChromaVerb)];
        }
    }
    Ok(p)
}

fn run(folder: &Path, tracks: u32, seconds: u32, fx: bool) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let p = song(folder, tracks, seconds, fx)?;
    // Once: saving copies every file into the project, which is not part of a render.
    let saved = folder.join("project.prowave");
    if !saved.exists() {
        crate::project_io::save_project(&p, &saved).map_err(|e| e.to_string())?;
    }
    let end = f64::from(seconds) * f64::from(p.tempo) / 60.0;
    let began = Instant::now();
    let mix = crate::bounce::offline_mix(
        p,
        0.0,
        end,
        RATE,
        &AtomicU64::new(0),
        &AtomicBool::new(false),
    )?
    .ok_or("cancelled")?;
    let rendered = began.elapsed();
    let audio = prowave_export::Audio::stereo(&mix, RATE);
    let format = prowave_export::Format {
        container: prowave_export::Container::Wave,
        resolution: prowave_export::Resolution::Int24,
        dither: prowave_export::Dither::None,
    };
    let out = folder.join("prowave.wav");
    prowave_export::write(&out, &audio, format).map_err(|e| e.to_string())?;
    let peak = mix.iter().fold(0f32, |m, s| m.max(s.abs()));
    println!("render_secs={:.3}", rendered.as_secs_f64());
    println!("total_secs={:.3}", began.elapsed().as_secs_f64());
    println!("frames={}", mix.len() / 2);
    println!("peak={peak:.4}");
    println!("mix_hash={:016x}", hash(&mix));
    println!("threads={}", crate::audio_prefs::threads_in_force());
    println!("project={}", saved.display());
    Ok(())
}

/// FNV-1a over the bits of the samples: two renders with the same value are the same to the
/// last bit, which the 24-bit file cannot show.
fn hash(mix: &[f32]) -> u64 {
    mix.iter().fold(0xcbf2_9ce4_8422_2325, |h, s| {
        (h ^ u64::from(s.to_bits())).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_song_with_effects_renders_to_a_file_that_is_heard() {
        let dir = tempfile::tempdir().unwrap();
        run(dir.path(), 2, 1, true).unwrap();
        let p = song(dir.path(), 2, 1, true).unwrap();
        assert_eq!(p.tracks.len(), 3, "two audio tracks and the reverb's Aux");
        assert_eq!(p.tracks[0].inserts.len(), 2);
        assert_eq!(p.tracks[2].inserts[0].kind, FxKind::ChromaVerb);
        assert!(dir.path().join("project.prowave").is_file());
        let wav = std::fs::metadata(dir.path().join("prowave.wav")).unwrap();
        // One second of stereo in 24 bits, and the header.
        assert!(wav.len() >= u64::from(RATE) * 6);
        let file = AudioFile::open(dir.path().join("prowave.wav")).unwrap();
        let loudest = file
            .peaks(4)
            .unwrap()
            .iter()
            .fold(0f32, |m, p| m.max(p.1.abs()));
        assert!(loudest > 0.02, "{loudest}");
    }

    /// The whole way of a bounce, with the Processing Threads setting in force. (The engine's
    /// own scenarios force the number of helpers, whatever the machine.)
    #[test]
    fn a_bounce_is_the_same_with_any_processing_threads() {
        let dir = tempfile::tempdir().unwrap();
        let bits = |threads| {
            crate::audio_prefs::put_threads_in_force(Some(threads));
            let p = song(dir.path(), 3, 1, true).unwrap();
            let done = AtomicU64::new(0);
            let mix = crate::bounce::offline_mix(p, 0.0, 2.0, RATE, &done, &AtomicBool::new(false))
                .unwrap()
                .unwrap();
            assert!(mix.iter().any(|s| s.abs() > 0.02));
            hash(&mix)
        };
        let alone = bits(1);
        assert_eq!(bits(2), alone);
        assert_eq!(bits(4), alone);
        crate::audio_prefs::put_threads_in_force(None);
    }

    #[test]
    fn only_a_complete_command_line_runs_the_measurement() {
        let args = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(requested(&args(&["prowave"])), None);
        assert_eq!(
            requested(&args(&["prowave", "--open", "a", "b", "c", "d"])),
            None
        );
        for bad in [
            &["0", "1", "fx"][..],
            &["1", "0", "fx"],
            &["1", "1", "loud"],
            &["1", "1", "fx", "0"],
            &["1", "1", "fx", "all"],
        ] {
            let line = [&["prowave", ARG, "/nowhere"][..], bad].concat();
            assert_eq!(requested(&args(&line)), Some(1), "{bad:?}");
        }
    }
}
