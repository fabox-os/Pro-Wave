use super::*;
use crate::{NoteDoc, RegionDoc, TempoChangeDoc, TrackDoc, TrackKindDoc};
use std::{fs::File, io::Write};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

fn archive(path: &Path, entries: &[(&str, &str)]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, data) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}
fn test_import(xml: &str) -> Result<Imported> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture.dawproject");
    archive(&path, &[("project.xml", xml)]);
    read(&path)
}
fn fixture(body: &str) -> String {
    format!(
        r#"<Project version="1.0"><Application name="Test" version="1"/><Transport><Tempo unit="bpm" value="124"/><TimeSignature numerator="3" denominator="4"/></Transport><Structure><Track name="Notes" id="t" contentType="notes"><Channel role="regular" solo="true"><Mute value="1"/><Pan unit="normalized" value="0.75"/><Volume unit="linear" value="0.5"/></Channel></Track></Structure><Arrangement>{body}</Arrangement></Project>"#
    )
}
fn notes(body: &str) -> String {
    format!(r#"<Lanes timeUnit="beats"><Lanes track="t"><Clips>{body}</Clips></Lanes></Lanes>"#)
}
#[test]
fn roundtrip_preserves_native_notes_meter_tempo_and_mixer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("example.dawproject");
    let d = ProjectDoc {
        name: "A < B & C".into(),
        tempo: 103.,
        sig: (3, 4),
        sig_changes: vec![SigChangeDoc {
            bar: 3,
            num: 7,
            den: 8,
        }],
        tempo_ramp: true,
        tempo_changes: vec![
            TempoChangeDoc {
                beat: 6.,
                bpm: 92.,
                ramp: false,
            },
            TempoChangeDoc {
                beat: 10.25,
                bpm: 140.,
                ramp: false,
            },
        ],
        master_vol: 0.75,
        tracks: vec![TrackDoc {
            name: "Track \"A\" & < >\t".into(),
            color: [12, 43, 199],
            pan: -0.75,
            volume_db: -9.0,
            mute: true,
            solo: true,
            regions: vec![RegionDoc {
                name: "Clip & Test".into(),
                start_bar: 2.5,
                len_bars: 1.75,
                notes: vec![
                    NoteDoc {
                        start: 0.25,
                        len: 0.5,
                        pitch: 72,
                        vel: 97,
                    },
                    NoteDoc {
                        start: 3.75,
                        len: 0.125,
                        pitch: 42,
                        vel: 1,
                    },
                ],
                mute: true,
                color: Some([10, 20, 30]),
                ..RegionDoc::default()
            }],
            ..TrackDoc::default()
        }],
        ..ProjectDoc::default()
    };
    assert!(write(&path, &d).unwrap().is_empty());
    let imported = read(&path).unwrap();
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    let e = imported.doc;
    assert_eq!(e.sig, d.sig);
    assert_eq!(e.sig_changes, d.sig_changes);
    assert_eq!(e.tempo, d.tempo);
    assert_eq!(e.tempo_changes, d.tempo_changes);
    assert_eq!(e.tempo_ramp, d.tempo_ramp);
    assert_eq!(e.master_vol, d.master_vol);
    assert_eq!(e.tracks, d.tracks);
    assert!(write(&path, &d).is_err());
}
#[test]
fn independent_beat_based_fixture_maps_one_based_bar_and_velocity() {
    let clips = notes(
        r#"<Clip time="4.5" duration="3" playStart="0" name="Test"><Notes><Note time="1.25" duration="0.25" channel="0" key="49" vel="0.5"/></Notes></Clip>"#,
    );
    let d = test_import(&fixture(&clips)).unwrap().doc;
    assert_eq!(d.tempo, 124.);
    assert_eq!(d.sig, (3, 4));
    let t = &d.tracks[0];
    assert_eq!(t.pan, 0.5);
    assert!(t.mute && t.solo);
    assert!((t.volume_db + 6.0206).abs() < 0.0001);
    let r = &t.regions[0];
    assert_eq!(r.start_bar, 2.5);
    assert_eq!(r.len_bars, 1.);
    assert_eq!(
        r.notes[0],
        NoteDoc {
            start: 1.25,
            len: 0.25,
            pitch: 49,
            vel: 64
        }
    );
}
#[test]
fn trimmed_offset_clips_do_not_move_unrelated_notes() {
    let clips = notes(
        r#"<Clip time="3" duration="3" playStart="2"><Notes><Note time="0" duration="1" channel="0" key="30" vel="1"/><Note time="3.5" duration="0.5" channel="0" key="31" vel="1"/><Note time="4.75" duration="1" channel="0" key="32" vel="1"/></Notes></Clip>"#,
    );
    let d = test_import(&fixture(&clips)).unwrap();
    let r = &d.doc.tracks[0].regions[0];
    assert_eq!(r.start_bar, 2.);
    assert_eq!(r.notes.len(), 2);
    assert_eq!(r.notes[0].start, 1.5);
    assert_eq!(r.notes[1].len, 0.25);
    assert!(d.warnings.iter().any(|w| w.contains("trimmed")));
}
#[test]
fn unsupported_loop_seconds_and_audio_warn_without_misplacing() {
    let clips = notes(
        r#"<Clip time="0" duration="12" loopStart="0" loopEnd="3"><Notes><Note time="1" duration="1" channel="0" key="41" vel="1"/></Notes></Clip><Clip time="3" duration="3" contentTimeUnit="seconds"><Notes/></Clip><Clip time="6" duration="3"><Audio/></Clip>"#,
    );
    let d = test_import(&fixture(&clips)).unwrap();
    assert!(d.doc.tracks[0].regions.is_empty());
    assert_eq!(d.warnings.len(), 3);
}
#[test]
fn mid_bar_meter_change_is_rejected() {
    let xml = fixture(
        r#"<TimeSignatureAutomation timeUnit="beats"><Target/><TimeSignaturePoint time="2" numerator="4" denominator="4"/></TimeSignatureAutomation>"#,
    );
    assert!(test_import(&xml).unwrap_err().contains("inside a bar"));
}
#[test]
fn invalid_float_and_midi_ranges_rejected() {
    for (time, key, vel) in [("NaN", "0", "1"), ("1", "128", "1"), ("1", "72", "2")] {
        let xml = fixture(&notes(&format!(
            r#"<Clip time="0" duration="3"><Notes><Note time="{time}" duration="1" key="{key}" channel="0" vel="{vel}"/></Notes></Clip>"#
        )));
        assert!(test_import(&xml).is_err());
    }
}
#[test]
fn hostile_and_broken_xml_rejected() {
    for xml in ["<Project>","<Project version=\"2.0\"/>","<!DOCTYPE Project [<!ENTITY x SYSTEM 'file:///etc/passwd'>]><Project version=\"1.0\">&x;</Project>"]{assert!(test_import(xml).is_err());}
}
#[test]
fn invalid_archive_and_missing_member_rejected() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("bogus.dawproject");
    std::fs::write(&path, b"not ZIP").unwrap();
    assert!(read(&path).is_err());
    archive(
        &path,
        &[
            ("../project.xml", "ignored"),
            ("audio/stuff.wav", "never extracted"),
        ],
    );
    assert!(read(&path).is_err());
    assert!(!d.path().join("audio").exists());
}
#[test]
fn zip_xml_size_limit_is_enforced() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("huge.dawproject");
    let xml = "x".repeat(MAX_XML as usize + 1);
    archive(&path, &[("project.xml", &xml)]);
    assert!(read(&path).err().unwrap().contains("limit"));
}
#[test]
fn warns_of_loss_on_export_and_preserves_input() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("out.dawproject");
    let doc = ProjectDoc {
        tracks: vec![TrackDoc {
            kind: TrackKindDoc::Audio,
            regions: vec![RegionDoc {
                audio: Some("media/input.wav".into()),
                ..RegionDoc::default()
            }],
            inserts: vec!["Effect".into()],
            auto_volume: vec![[0., 0., 0.]],
            ..TrackDoc::default()
        }],
        ..ProjectDoc::default()
    };
    let w = write(&path, &doc).unwrap();
    assert!(w.iter().any(|x| x.contains("Audio media")));
    assert!(w.iter().any(|x| x.contains("automation")));
    assert!(w.iter().any(|x| x.contains("Plug-ins")));
    assert!(doc.tracks[0].regions[0].audio.is_some());
    assert!(read(&path).unwrap().doc.tracks[0].regions.is_empty());
}
#[test]
fn vst3_instrument_export_warns_without_writing_private_binary_reference() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("out.dawproject");
    let vst3 = crate::Vst3InstrumentDoc {
        format: "vst3".into(),
        path: "/private/Unavailable.vst3".into(),
        class_id: "0123456789abcdef0123456789abcdef".into(),
        name: "Unavailable".into(),
        state_hex: String::new(),
        parameters: Vec::new(),
        parameter_info: Vec::new(),
    };
    let doc = ProjectDoc {
        tracks: vec![TrackDoc {
            vst3_instrument: Some(vst3.clone()),
            ..TrackDoc::default()
        }],
        ..ProjectDoc::default()
    };
    let warnings = write(&path, &doc).unwrap();
    assert!(warnings
        .iter()
        .any(|w| w.contains("Plug-ins and instrument state")));
    assert_eq!(doc.tracks[0].vst3_instrument, Some(vst3));
    let imported = read(&path).unwrap();
    assert!(imported.doc.tracks[0].vst3_instrument.is_none());
}

#[test]
fn cli_import_export_does_not_extract_or_overwrite() {
    let d = tempfile::tempdir().unwrap();
    let original = d.path().join("input.dawproject");
    let native = d.path().join("new.prowave");
    let out = d.path().join("output.dawproject");
    archive(&original, &[("project.xml", &fixture(&notes("")))]);
    let args = |mode: &str, a: &Path, b: &Path| {
        vec![
            mode.into(),
            a.as_os_str().to_owned(),
            b.as_os_str().to_owned(),
        ]
    };
    assert_eq!(
        run_cli(&args("--dawproject-import", &original, &native)),
        Some(0)
    );
    assert_eq!(
        run_cli(&args("--dawproject-export", &native, &out)),
        Some(0)
    );
    assert_eq!(
        run_cli(&args("--dawproject-export", &native, &out)),
        Some(1)
    );
    assert_eq!(read(&out).unwrap().doc.tempo, 124.);
}

#[test]
fn omitted_duration_is_inferred_from_beat_play_range() {
    let clips = notes(
        r#"<Clip time="6" playStart="2" playStop="5"><Notes><Note time="3" duration="0.25" channel="0" key="64" vel="0.5"/></Notes></Clip>"#,
    );
    let d = test_import(&fixture(&clips)).unwrap();
    let r = &d.doc.tracks[0].regions[0];
    assert_eq!(r.start_bar, 3.0);
    assert_eq!(r.len_bars, 1.0);
    assert_eq!(r.notes[0].start, 1.0);
}
#[test]
fn negative_fades_are_not_silently_positioned_at_nominal_clip_start() {
    let clips = notes(r#"<Clip time="3" duration="3" fadeInTime="-0.5"><Notes/></Clip>"#);
    let d = test_import(&fixture(&clips)).unwrap();
    assert!(d.doc.tracks[0].regions.is_empty());
    assert!(d.warnings.iter().any(|w| w.contains("fades")));
}

/// A short, synthetic mono PCM source with deterministic nonzero samples.
fn audio_fixture(frames: u32) -> Vec<u8> {
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + frames * 2).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&48_000u32.to_le_bytes());
    wav.extend_from_slice(&96_000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(frames * 2).to_le_bytes());
    for i in 0..frames {
        wav.extend_from_slice(&((i % 511) as i16 - 255).to_le_bytes());
    }
    wav
}

#[test]
fn embedded_audio_roundtrip_with_tempo_change_trim_and_duplicate_references() {
    let d = tempfile::tempdir().unwrap();
    let wav = d.path().join("tone.wav");
    let bytes = audio_fixture(96_000);
    std::fs::write(&wav, &bytes).unwrap();
    let path = d.path().join("audio.dawproject");
    let r = RegionDoc {
        name: "Trimmed".into(),
        start_bar: 1.75,
        len_bars: 0.5,
        audio: Some("media/input.wav".into()),
        audio_start: 12_000,
        audio_frames: Some(72_000),
        fade_in: 0.25,
        fade_out: 0.125,
        fade_curve: "linear".into(),
        color: Some([10, 20, 30]),
        mute: true,
        ..RegionDoc::default()
    };
    let second = RegionDoc {
        start_bar: 3.0,
        len_bars: 0.25,
        audio_start: 0,
        audio_frames: Some(48_000),
        ..r.clone()
    };
    let doc = ProjectDoc {
        tempo: 120.0,
        tempo_changes: vec![TempoChangeDoc {
            beat: 4.0,
            bpm: 60.0,
            ramp: false,
        }],
        sig: (4, 4),
        master_vol: 1.0,
        tracks: vec![TrackDoc {
            kind: TrackKindDoc::Audio,
            regions: vec![r.clone(), second.clone()],
            ..TrackDoc::default()
        }],
        ..ProjectDoc::default()
    };
    let files = [crate::MediaFile {
        zip_path: "media/input.wav".into(),
        source: wav.clone(),
    }];
    assert!(write_with_media(&path, &doc, &files).unwrap().is_empty());
    let zip = ZipArchive::new(File::open(&path).unwrap()).unwrap();
    assert_eq!(zip.len(), 3, "only one file embedded for two clips");
    let media_dir = d.path().join("unpacked");
    let imported = read_with_media(&path, &media_dir).unwrap();
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    let regions = &imported.doc.tracks[0].regions;
    assert_eq!(regions.len(), 2);
    assert_eq!(imported.doc.tempo_changes, doc.tempo_changes);
    assert_eq!(regions[0].audio, regions[1].audio);
    assert_eq!(
        std::fs::read(media_dir.join(regions[0].audio.as_ref().unwrap())).unwrap(),
        bytes
    );
    let mut expected = r.clone();
    expected.audio = regions[0].audio.clone();
    assert_eq!(regions[0], expected);
    let mut expected = second.clone();
    expected.audio = regions[1].audio.clone();
    assert_eq!(regions[1], expected);
    assert_eq!(std::fs::read(wav).unwrap(), bytes);
    // The CLI uses these same APIs, preserving source files across native conversions.
    let native = d.path().join("converted.prowave");
    let roundtrip = d.path().join("converted.dawproject");
    let args = |mode: &str, a: &Path, b: &Path| {
        vec![
            mode.into(),
            a.as_os_str().to_owned(),
            b.as_os_str().to_owned(),
        ]
    };
    assert_eq!(
        run_cli(&args("--dawproject-import", &path, &native)),
        Some(0)
    );
    assert_eq!(
        run_cli(&args("--dawproject-export", &native, &roundtrip)),
        Some(0)
    );
    let last = d.path().join("last");
    let out = read_with_media(&roundtrip, &last).unwrap();
    assert_eq!(out.doc.tracks[0].regions[0].audio_frames, Some(72_000));
    assert_eq!(
        std::fs::read(last.join(out.doc.tracks[0].regions[0].audio.as_ref().unwrap())).unwrap(),
        bytes
    );
}

#[test]
fn embedded_audio_paths_and_existing_extraction_directory_are_never_followed() {
    let d = tempfile::tempdir().unwrap();
    let source = d.path().join("private.wav");
    let bytes = audio_fixture(48_000);
    std::fs::write(&source, &bytes).unwrap();
    let path = d.path().join("evil.dawproject");
    let body = notes(
        r#"<Clip time="0" duration="2" contentTimeUnit="seconds"><Audio timeUnit="seconds" duration="1" channels="1" sampleRate="48000"><File path="../private.wav"/></Audio></Clip><Clip time="2" duration="2" contentTimeUnit="seconds"><Audio timeUnit="seconds" duration="1" channels="1" sampleRate="48000"><File path="private.wav" external="true"/></Audio></Clip><Clip time="4" duration="2" contentTimeUnit="seconds"><Audio timeUnit="seconds" duration="1" channels="1" sampleRate="48000"><File path="audio/missing.wav"/></Audio></Clip>"#,
    );
    archive(
        &path,
        &[
            ("project.xml", &fixture(&body)),
            ("../private.wav", "invalid"),
        ],
    );
    let existing = d.path().join("existing");
    std::fs::create_dir(&existing).unwrap();
    std::fs::write(existing.join("marker"), b"leave me").unwrap();
    assert!(read_with_media(&path, &existing).is_err());
    assert_eq!(std::fs::read(existing.join("marker")).unwrap(), b"leave me");
    let out = d.path().join("safe");
    let imported = read_with_media(&path, &out).unwrap();
    assert!(imported.doc.tracks[0].regions.is_empty());
    assert!(imported
        .warnings
        .iter()
        .any(|w| w.contains("External audio")));
    assert!(imported.warnings.iter().any(|w| w.contains("Unsafe")));
    assert!(imported.warnings.iter().any(|w| w.contains("missing")));
    assert_eq!(std::fs::read_dir(out.join("media")).unwrap().count(), 0);
    assert_eq!(std::fs::read(source).unwrap(), bytes);
}

#[test]
fn independent_audio_xml_seconds_range_and_mixed_track_are_editable() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("external-structure.dawproject");
    let src = audio_fixture(96_000);
    let xml = fixture(&notes(
        r#"<Clip time="3" contentTimeUnit="seconds" playStart="0.25" playStop="1.25" fadeTimeUnit="seconds" fadeInTime="0.1" name="Audio"><Audio timeUnit="seconds" sampleRate="48000" channels="1" duration="2"><File path="audio/raw.wav"/></Audio></Clip><Clip time="0" duration="3"><Notes><Note time="1" duration="0.5" key="64" channel="0" vel="0.75"/></Notes></Clip>"#,
    ));
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    zip.start_file("project.xml", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(xml.as_bytes()).unwrap();
    zip.start_file("audio/raw.wav", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&src).unwrap();
    zip.finish().unwrap();
    let dir = d.path().join("media-out");
    let imported = read_with_media(&path, &dir).unwrap();
    assert_eq!(imported.doc.tracks.len(), 2);
    assert_eq!(imported.doc.tracks[0].kind, TrackKindDoc::Instrument);
    assert_eq!(imported.doc.tracks[1].kind, TrackKindDoc::Audio);
    let audio = &imported.doc.tracks[1].regions[0];
    assert_eq!(audio.start_bar, 2.0);
    assert!((audio.len_bars - 124.0 / 60.0 / 3.0).abs() < 1e-5);
    assert_eq!(audio.audio_start, 12_000);
    assert_eq!(audio.audio_frames, Some(48_000));
    assert!((audio.fade_in - 0.1 * 124.0 / 60.0).abs() < 1e-5);
    assert_eq!(
        std::fs::read(dir.join(audio.audio.as_ref().unwrap())).unwrap(),
        src
    );
    assert!(imported
        .warnings
        .iter()
        .any(|w| w.contains("Mixed-content")));
}
