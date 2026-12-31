//! The values the user entered in the real project (`Projet.logicx`, 120 bpm, 4/4, C major,
//! 44.1 kHz), asserted against what `read_full` decodes.
//!
//! The real-project checks need the optional original fixture. The three mixer checks below
//! also run on an independent synthetic channel-record fixture on every machine. Raw faders
//! and pans are decoded; the unverified fader-to-dB curve and unidentified flags are not.
//!
//! Note and region times are in beats here: `FullProject::ticks_per_quarter` (960) ticks make one.

use prowave_logicx_import::{read_full, FullProject, TrackKind};
use std::fs;
use std::path::Path;

/// A Logic project to test against, from the environment (`PROWAVE_REAL_LOGICX`); the tests that
/// need it skip when it is not set. Projects are never committed.
static REAL_PROJECT: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| std::env::var("PROWAVE_REAL_LOGICX").unwrap_or_default());

/// The notes of the region `Inst 1`, as the file holds them: pitch, velocity, start and length in
/// beats from the region start (bar 1 beat 1, tick 0). The user gave pitches (B2, D3, E3) and the
/// rhythm; the velocities are the file's (byte +0x0b of each note), which the user did not state.
const EXPECTED_NOTES: [(u8, u8, f64, f64); 3] = [
    // B2 a sixteenth (one quarter of a beat) after the start, a sixteenth long.
    (59, 80, 0.25, 0.25),
    // D3 half a beat after the start, a sixteenth long.
    (62, 80, 0.5, 0.25),
    // E3 one beat after the start, two beats long (a half note).
    (64, 63, 1.0, 2.0),
];

/// The project copied to a temporary folder: the metadata and `ProjectData` only.
fn copy_project() -> Option<(tempfile::TempDir, std::path::PathBuf)> {
    let requested = std::env::var_os("PROWAVE_LOGIC_PROJECT_FIXTURE");
    let real = requested
        .as_deref()
        .map(Path::new)
        .unwrap_or_else(|| Path::new(REAL_PROJECT.as_str()));
    if !real.join("Alternatives/000/ProjectData").is_file() {
        assert!(
            requested.is_none(),
            "PROWAVE_LOGIC_PROJECT_FIXTURE has no ProjectData"
        );
        eprintln!("optional real fixture unavailable: {}", real.display());
        return None;
    }
    let dir = tempfile::tempdir().expect("a temporary directory");
    let bundle = dir.path().join("Projet.logicx");
    for relative in [
        "Alternatives/000/MetaData.plist",
        "Alternatives/000/ProjectData",
        "Resources/ProjectInformation.plist",
    ] {
        let target = bundle.join(relative);
        fs::create_dir_all(target.parent().expect("a parent")).expect("the folder");
        fs::copy(real.join(relative), target).expect("the copy");
    }
    Some((dir, bundle))
}

fn inst_1(project: &FullProject) -> &prowave_logicx_import::Track {
    project
        .tracks
        .iter()
        .find(|t| t.name == "Inst 1" && t.kind == TrackKind::Instrument)
        .expect("the Inst 1 strip")
}

#[test]
fn inst_1_has_the_three_notes_the_user_played() {
    let Some((_dir, bundle)) = copy_project() else {
        return;
    };
    let project = read_full(&bundle).expect("read_full");
    let per_beat = u64::from(project.ticks_per_quarter);
    let region = inst_1(&project)
        .midi_regions
        .first()
        .expect("a MIDI region on Inst 1");
    assert_eq!(region.name.as_deref(), Some("Inst 1"));
    assert_eq!(region.notes.len(), EXPECTED_NOTES.len(), "three notes");
    for (note, (pitch, velocity, start, length)) in region.notes.iter().zip(EXPECTED_NOTES) {
        assert_eq!(note.pitch, pitch, "pitch");
        assert_eq!(note.velocity, velocity, "velocity");
        assert_eq!(
            note.start_tick,
            (start * per_beat as f64) as u64,
            "start of pitch {pitch}"
        );
        assert_eq!(
            note.length_ticks,
            (length * per_beat as f64) as u64,
            "length of pitch {pitch}"
        );
    }
}

#[test]
fn the_bounce_is_placed_on_audio_3_one_bar_after_the_start() {
    let Some((_dir, bundle)) = copy_project() else {
        return;
    };
    let project = read_full(&bundle).expect("read_full");
    let audio_3 = project
        .tracks
        .iter()
        .find(|t| t.name == "Audio 3")
        .expect("Audio 3");
    assert_eq!(audio_3.audio_regions.len(), 1, "one placed region");
    let region = &audio_3.audio_regions[0];
    assert_eq!(region.name, "Inst 1_bip");
    // The placement is 3840 ticks (one bar) after the start, not the one beat of the estimate.
    assert_eq!(region.start_tick, Some(3840));
    assert_eq!(
        region.length_frames,
        Some(88_200),
        "two seconds of the 99 807-frame file"
    );
    let placed_elsewhere = project
        .tracks
        .iter()
        .any(|t| t.name != "Audio 3" && t.audio_regions.iter().any(|r| r.name == "Inst 1_bip"));
    assert!(!placed_elsewhere);
}

#[test]
fn the_bounce_file_matches_its_descriptor() {
    let Some((_dir, bundle)) = copy_project() else {
        return;
    };
    let project = read_full(&bundle).expect("read_full");
    let file = project.audio_files.first().expect("the audio file");
    assert_eq!(file.name, "Inst 1_bip.wav");
    assert_eq!(file.frames, 99_807);
    assert_eq!(file.sample_rate, 44_100);
    assert_eq!(file.bits_per_sample, 24);
}

#[test]
fn inst_1_region_starts_at_bar_1() {
    let Some((_dir, bundle)) = copy_project() else {
        return;
    };
    let project = read_full(&bundle).expect("read_full");
    let region = inst_1(&project).midi_regions.first().expect("the region");
    assert_eq!(region.start_tick, Some(0));
    assert_eq!(region.length_ticks, Some(3840), "one bar");
}

#[test]
fn the_bounce_is_an_audio_region_on_the_bounced_file() {
    let Some((_dir, bundle)) = copy_project() else {
        return;
    };
    let project = read_full(&bundle).expect("read_full");
    let names: Vec<(&str, Option<&str>)> = project
        .audio_regions
        .iter()
        .map(|r| (r.name.as_str(), r.file.as_deref()))
        .collect();
    assert_eq!(
        names,
        [
            ("Inst 1_bip", Some("Audio Files/Inst 1_bip.wav")),
            ("Inst 1_bip.1", Some("Audio Files/Inst 1_bip.wav")),
        ]
    );
}

#[test]
fn the_active_tracks_are_the_four_the_metadata_counts() {
    let Some((_dir, bundle)) = copy_project() else {
        return;
    };
    let project = read_full(&bundle).expect("read_full");
    let active: Vec<&str> = project
        .tracks
        .iter()
        .filter(|t| t.active)
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(active, ["Audio 1", "Audio 2", "Audio 3", "Inst 1"]);
}

/// What the saved file holds for the two moved faders and pans. The user's latest stated values
/// (Inst 1 at -2.2 dB and pan +36, Audio 3 at +4.6 dB and pan -64) are not in this file: the
/// file holds the state the earlier screenshot showed (Inst 1 at +2.0 dB and pan +29), and an
/// Audio 3 pan of -41.
#[test]
fn the_saved_faders_and_pans_are_read() {
    let Some((_dir, bundle)) = copy_project() else {
        return;
    };
    let project = read_full(&bundle).expect("read_full");
    let track = |name: &str| {
        project
            .tracks
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("{name}"))
    };
    assert_eq!(track("Audio 1").fader_raw, Some(90), "default fader");
    assert_eq!(track("Audio 1").pan, Some(0.0), "default pan is centre");
    assert_eq!(track("Inst 1").fader_raw, Some(100));
    assert_eq!(track("Inst 1").pan, Some(29.0));
    assert_eq!(track("Audio 3").fader_raw, Some(117));
    assert_eq!(track("Audio 3").pan, Some(-41.0));
}

/// Independent mixer-only fixture using the documented actual OCuA layout and raw values.
/// No note sequence, audio, third-party plug-in state or proprietary project bytes.
fn mixer_fixture() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let bundle = dir.path().join("Mixer.logicx");
    let alternative = bundle.join("Alternatives/000");
    fs::create_dir_all(&alternative).unwrap();
    fs::create_dir_all(bundle.join("Resources")).unwrap();
    fs::write(
        alternative.join("MetaData.plist"),
        br#"<plist version="1.0"><dict><key>tempo</key><real>120</real></dict></plist>"#,
    )
    .unwrap();
    fs::write(bundle.join("Resources/ProjectInformation.plist"),
        br#"<plist version="1.0"><dict><key>activeAlternative</key><integer>0</integer></dict></plist>"#).unwrap();
    let mut payload = Vec::new();
    for (name, descriptor, fader, pan) in [
        ("Audio 1", [0xab, 0xf7, 0xd3, 0xcf, 8, 0, 0, 0], 90, 64),
        ("Inst 1", [0x29, 0xf5, 0xf7, 0xcf, 8, 0, 0, 0], 100, 93),
        ("Audio 3", [0xab, 0xf7, 0xd3, 0xcf, 8, 0, 0, 0], 117, 23),
        ("Audio 4", [0xab, 0xf7, 0xd3, 0xcf, 8, 0, 0, 0], 90, 0),
        ("Audio 5", [0xab, 0xf7, 0xd3, 0xcf, 8, 0, 0, 0], 90, 127),
        ("Audio 6", [0xab, 0xf7, 0xd3, 0xcf, 8, 0, 0, 0], 90, 128),
    ] {
        let mut record = vec![0u8; 160];
        record[..4].copy_from_slice(b"OCuA");
        record[96] = b' ';
        record[97..97 + name.len()].copy_from_slice(name.as_bytes());
        record[112..120].copy_from_slice(&descriptor);
        record[121] = fader;
        record[125] = pan;
        payload.extend(record);
    }
    let mut bytes = vec![
        0x23, 0x47, 0xc0, 0xab, 0xcd, 9, 3, 0, 4, 0, 0, 0, 1, 0, 8, 0,
    ];
    bytes.extend((payload.len() as u32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(payload);
    fs::write(alternative.join("ProjectData"), bytes).unwrap();
    (dir, bundle)
}

#[test]
fn inst_1_original_fader_byte_is_read_but_decibels_are_not_invented() {
    // The later screenshot's -2.2 dB was never saved in the studied fixture.
    let (_dir, bundle) = mixer_fixture();
    let project = read_full(&bundle).expect("read_full");
    assert_eq!(inst_1(&project).fader_raw, Some(100));
    assert_eq!(
        inst_1(&project).volume_db,
        None,
        "an unverified nonlinear fader curve must not turn a raw byte into a fabricated dB value"
    );
}

#[test]
fn audio_3_original_fader_byte_is_read_but_decibels_are_not_invented() {
    let (_dir, bundle) = mixer_fixture();
    let project = read_full(&bundle).expect("read_full");
    let audio_3 = project
        .tracks
        .iter()
        .find(|t| t.name == "Audio 3")
        .expect("Audio 3");
    assert_eq!(audio_3.fader_raw, Some(117));
    assert_eq!(
        audio_3.volume_db, None,
        "the later +4.6 dB was not verified from the saved file"
    );
}

#[test]
fn actual_saved_pan_bytes_and_scale_boundaries_are_read() {
    // The later +36/-64 screenshot is not the saved project. The saved raw bytes
    // are 93/23, and the known legal pan range runs 0..127 with 64 at centre.
    let (_dir, bundle) = mixer_fixture();
    let project = read_full(&bundle).expect("read_full");
    for (name, pan) in [
        ("Audio 1", Some(0.0)),
        ("Inst 1", Some(29.0)),
        ("Audio 3", Some(-41.0)),
        ("Audio 4", Some(-64.0)),
        ("Audio 5", Some(63.0)),
        ("Audio 6", None),
    ] {
        let track = project
            .tracks
            .iter()
            .find(|t| t.name == name)
            .expect("fixture strip");
        assert_eq!(track.pan, pan, "pan of {name}");
    }
}
