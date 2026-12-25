//! Writes one file of every export of the demo song into the folder named by
//! `PROWAVE_EXPORT_SAMPLES`, to check them with programs other than Pro Wave:
//!
//! ```text
//! PROWAVE_EXPORT_SAMPLES=/some/folder cargo test -p prowave-studio writes_files -- --ignored
//! ```
//!
//! `mix.wav` is the reference: the other audio files hold the same mix.
use crate::bounce_output::{FileKind, Output};
use crate::model::{AudioRegion, Project, Region, TrackKind};
use prowave_engine::spatial::Role;
use prowave_engine::{AutoPoint, AutoTarget};
use prowave_export::{Dither, Normalize, Resolution};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};

const RATE: u32 = 48_000;

/// The demo song in the room: its first track a mono object crossing from left to right, the
/// second a surround, the others stereo in the bed.
fn atmos_song(p: &Project) -> Project {
    let mut p = p.clone();
    p.atmos.on = true;
    let spatial = &mut p.tracks[0].params.spatial;
    spatial.role = Role::Object;
    spatial.stereo = false;
    p.tracks[1].params.spatial.role = Role::Surround;
    p.tracks[1].params.spatial.position = [0.0, -1.0, 0.0];
    let end = p.bar_to_beats(3.0);
    *p.tracks[0].auto.lane_mut(AutoTarget::Position { axis: 0 }) =
        vec![AutoPoint::new(0.0, -1.0), AutoPoint::new(end, 1.0)];
    p
}

/// The moving object of [`atmos_song`] alone.
fn moving_song(p: &Project) -> Project {
    let mut p = atmos_song(p);
    p.tracks.iter_mut().skip(1).for_each(|t| t.mute = true);
    p
}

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

/// A stereo audio track made of the mix, twice (the second with a gain and a fade), and a mono
/// one, so that the AAF file has something to hold.
fn audio_song(p: &Project, dir: &std::path::Path) -> Project {
    let mono = dir.join("mono_source.wav");
    let ramp: Vec<f32> = (0..96_000).map(|n| (n % 100) as f32 / 400.0).collect();
    prowave_export::wav::write(
        &mono,
        &prowave_export::Audio {
            samples: &ramp,
            channels: 1,
            sample_rate: RATE,
            first_channel: 0,
        },
        Resolution::Float32,
        Dither::None,
        &[],
    )
    .unwrap();
    let mut p = p.clone();
    p.tracks.clear();
    for (name, path) in [("Mix", dir.join("mix.wav")), ("Ramp", mono)] {
        let track = p.add_track(TrackKind::Audio);
        p.tracks[track].name = name.into();
        let file = prowave_engine::AudioFile::open(&path).unwrap();
        // The stereo file is 4 s, two bars; the mono one 2 s, one bar.
        let bars = file.frames as f32 / (2.0 * RATE as f32);
        for (i, start) in [1.0, 4.0].into_iter().enumerate() {
            let audio = AudioRegion::whole(file.clone(), Default::default());
            let mut r = Region::from_audio(name, start, bars, audio);
            if i == 1 {
                r.params.gain_db = -6.0;
                r.params.fade_out = 1.0;
            }
            p.tracks[track].regions.push(r);
        }
    }
    // A fader and a knob to state, and a fade by automation: 0 to -20 dB over three bars.
    p.tracks[0].volume_db = -3.0;
    p.tracks[0].pan = 0.5;
    p.tracks[1].pan = -0.5;
    let lane = p.tracks[1].auto.lane_mut(AutoTarget::Volume);
    lane.extend([AutoPoint::new(0.0, 0.0), AutoPoint::new(12.0, -20.0)]);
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
        (
            "wav24.wav",
            FileKind::Wave,
            Resolution::Int24,
            Dither::Tpdf,
            false,
        ),
        (
            "wav16.wav",
            FileKind::Wave,
            Resolution::Int16,
            Dither::Shaped,
            false,
        ),
        (
            "aiff16.aif",
            FileKind::Aiff,
            Resolution::Int16,
            Dither::Tpdf,
            false,
        ),
        (
            "aiff32.aif",
            FileKind::Aiff,
            Resolution::Float32,
            Dither::None,
            false,
        ),
        (
            "caf24.caf",
            FileKind::Caf,
            Resolution::Int24,
            Dither::Tpdf,
            false,
        ),
        (
            "flac16.flac",
            FileKind::Flac,
            Resolution::Int16,
            Dither::Tpdf,
            false,
        ),
        (
            "split.wav",
            FileKind::Wave,
            Resolution::Int24,
            Dither::None,
            true,
        ),
    ] {
        let output = Output {
            kind,
            resolution,
            dither,
            normalize: Normalize::Off,
            split,
            bit_rate: 256,
            lossless: false,
        };
        output.write(&dir.join(name), mix.clone(), RATE).unwrap();
    }
    crate::adm_export::samples(&atmos_song(&p), &dir, "adm_master.wav").unwrap();
    crate::adm_export::samples(&moving_song(&p), &dir, "adm_moving.wav").unwrap();
    crate::aaf_export::samples(&audio_song(&p, &dir), &dir).unwrap();
    crate::midi_file::export_path(&p, None, &dir.join("song.mid")).unwrap();
    crate::midi_file::export_path(&p, None, &dir.join("song.midi2")).unwrap();
    prowave_document::score_export::export(&p, &dir.join("score.musicxml")).unwrap();
}
