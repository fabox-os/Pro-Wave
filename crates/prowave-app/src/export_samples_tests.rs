//! Writes one file of every export of the demo song into the folder named by
//! `PROWAVE_EXPORT_SAMPLES`, to check them with programs other than Pro Wave:
//!
//! ```text
//! PROWAVE_EXPORT_SAMPLES=/some/folder cargo test -p prowave-app writes_files -- --ignored
//! ```
//!
//! `mix.wav` is the reference: the other audio files hold the same mix.
use crate::bounce_output::{FileKind, Output};
use crate::model::Project;
use prowave_export::{Dither, Normalize, Resolution};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};

const RATE: u32 = 48_000;

fn song() -> Project {
    let mut p = Project::demo();
    for (i, track) in p.tracks.iter_mut().enumerate() {
        track.pan = [-0.5, 0.0, 0.5][i % 3];
        // Two bars, so that the renders are quick in a debug build.
        for region in &mut track.regions {
            region.len_bars = 2.0;
            region.notes.retain(|n| n.start < 8.0);
        }
    }
    p
}

#[test]
#[ignore = "writes files for readers outside the test suite"]
fn writes_files_for_outside_readers() {
    let Some(dir) = std::env::var_os("PROWAVE_EXPORT_SAMPLES").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let p = song();
    // Two bars.
    let mix = crate::bounce::offline_mix(
        p.clone(),
        0.0,
        8.0,
        RATE,
        &AtomicU64::new(0),
        &AtomicBool::new(false),
    )
    .unwrap()
    .unwrap();
    let plain = dir.join("mix.wav");
    Output::for_path(&plain)
        .write(&plain, mix.clone(), RATE)
        .unwrap();
    for (name, kind, resolution, dither, split) in [
        ("wav24.wav", FileKind::Wave, Resolution::Int24, Dither::Tpdf, false),
        ("wav16.wav", FileKind::Wave, Resolution::Int16, Dither::Shaped, false),
        ("aiff16.aif", FileKind::Aiff, Resolution::Int16, Dither::Tpdf, false),
        ("aiff32.aif", FileKind::Aiff, Resolution::Float32, Dither::None, false),
        ("caf24.caf", FileKind::Caf, Resolution::Int24, Dither::Tpdf, false),
        ("flac16.flac", FileKind::Flac, Resolution::Int16, Dither::Tpdf, false),
        ("split.wav", FileKind::Wave, Resolution::Int24, Dither::None, true),
    ] {
        let output = Output {
            kind,
            resolution,
            dither,
            normalize: Normalize::Off,
            split,
        };
        output.write(&dir.join(name), mix.clone(), RATE).unwrap();
    }
    crate::adm_export::samples(&p, &dir).unwrap();
    crate::midi_file::export_path(&p, None, &dir.join("song.mid")).unwrap();
    crate::midi_file::export_path(&p, None, &dir.join("song.midi2")).unwrap();
    crate::score_export::export(&p, &dir.join("score.musicxml")).unwrap();
}
