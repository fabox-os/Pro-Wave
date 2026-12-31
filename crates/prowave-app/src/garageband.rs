//! Open GarageBand projects without changing their original bundles.
//!
//! Modern projects share the Logic binary arrangement; older and iOS archives can
//! recover source audio until their NSKeyedArchiver arrangement is understood.

use crate::logicx::Report;
use crate::model::{Project, MAX_BPM, MIN_BPM};
use prowave_garageband_import::{self as band, Bundle, Family};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MAX_ENTRIES: usize = 200_000;
const MAX_UNPACKED: u64 = 32 * 1024 * 1024 * 1024;

pub fn is_bundle(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let name = name.to_ascii_lowercase();
    if name.ends_with(".band") || name.ends_with(".band.zip") {
        return true;
    }
    // iOS Files can omit the .band portion of a compressed project's filename.
    // Accept an ordinary ZIP only after checking its central-directory names.
    if !name.ends_with(".zip") || !path.is_file() {
        return false;
    }
    matches!(band::detect(path), Ok(Bundle::Zip { .. }))
}

/// Resolve a bundle or the one .band directory in an enclosing folder.
fn folder(path: &Path) -> Result<PathBuf, String> {
    if matches!(band::detect(path), Ok(Bundle::Folder { .. })) {
        return Ok(path.to_path_buf());
    }
    let mut found = None;
    for entry in std::fs::read_dir(path).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let candidate = entry.path();
        if entry.file_type().map_err(|e| e.to_string())?.is_dir()
            && is_bundle(&candidate)
            && matches!(band::detect(&candidate), Ok(Bundle::Folder { .. }))
        {
            if found.is_some() {
                return Err("select one GarageBand project".into());
            }
            found = Some(candidate);
        }
    }
    found.ok_or_else(|| "not a GarageBand project".into())
}

/// Extract an iOS export into this session's media cache. The paths remain valid
/// until the project is saved (then the media is embedded) or the session ends.
fn unpack(path: &Path) -> Result<PathBuf, String> {
    let output = crate::project_io::media_dir_for(path);
    let parent = output.parent().ok_or("no session media directory")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    std::fs::create_dir(&output).map_err(|e| e.to_string())?;
    let result = (|| {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        if zip.len() > MAX_ENTRIES {
            return Err("too many entries in GarageBand archive".into());
        }
        let layout = band::zip_layout(&mut zip)?;
        let mut budget = MAX_UNPACKED;
        let mut names = std::collections::HashSet::new();
        let mut media_case = None;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            let rel = entry
                .enclosed_name()
                .ok_or("unsafe GarageBand archive path")?;
            if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
                return Err("unsafe GarageBand archive path".into());
            }
            let name = entry.name().map_err(|e| e.to_string())?;
            if name.contains(['\\', ':', '\0']) || entry.is_symlink() || entry.encrypted() {
                return Err("unsafe GarageBand archive entry".into());
            }
            // ZIP paths use slash-separated raw names; reject aliases instead of letting
            // Path normalisation rename two entries to the same target.
            let raw = name.strip_suffix('/').unwrap_or(&name);
            if !band::safe_name(raw) {
                return Err("unsafe GarageBand archive path".into());
            }
            let declared = entry.size();
            if declared > budget {
                return Err("GarageBand archive is too large".into());
            }
            budget -= declared;
            let Some(relative) = name.strip_prefix(&layout.prefix) else {
                continue; // Do not extract unrelated exports, thumbnails or sibling data.
            };
            if relative.is_empty() {
                continue;
            }
            // Reject distinct source roots before touching disk. On a case-insensitive
            // filesystem Media and media would otherwise silently merge.
            if let Some(case) = ["Media/", "media/"]
                .into_iter()
                .find(|case| relative.starts_with(case))
            {
                if media_case.is_some_and(|old| old != case) {
                    return Err("ambiguous GarageBand Media directories".into());
                }
                media_case = Some(case);
            }
            let target = output.join(relative);
            if entry.is_dir() {
                std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
                continue;
            }
            // Avoid filename collisions across case-sensitive and case-insensitive filesystems.
            if !entry.is_file() || !names.insert(relative.to_lowercase()) {
                return Err("duplicate or unsafe GarageBand archive entry".into());
            }
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            // Never make links or overwrite duplicate archive entries.
            let mut dest = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
                .map_err(|e| e.to_string())?;
            let copied = std::io::copy(&mut (&mut entry).take(declared + 1), &mut dest)
                .map_err(|e| e.to_string())?;
            if copied != declared {
                return Err("GarageBand archive size does not match its directory".into());
            }
        }
        if !matches!(band::detect(&output), Ok(Bundle::Folder { .. })) {
            return Err("no GarageBand project in selected archive root".into());
        }
        Ok(output.clone())
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&output);
    }
    result
}

/// Imports the arrangement when the common chunk reader can decode it. As a
/// clearly labelled fallback, recover audio for legacy or undecodable projects.
pub fn import(p: &mut Project, path: &Path, ctx: &egui::Context) -> Result<Report, String> {
    let root = if path.is_dir() {
        folder(path)?
    } else {
        unpack(path)?
    };
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    // The fallback and compatible chunk reader must agree about the one physical media root.
    // Never follow a linked directory or arbitrarily choose between Media and media.
    band::media_directory(&root)?;
    let bundle = band::detect(&root)?;
    let summary = band::summary(&bundle)?;
    let first_track = p.tracks.len();
    let mut staged = p.clone();
    let mut report = Report {
        garageband: true,
        ..Report::default()
    };
    let mut arrangement_recovered = false;
    if summary.family == Family::GarageBand10 {
        match crate::logicx::import_into(&mut staged, &root, ctx) {
            Ok(mut decoded) => {
                decoded.garageband = true;
                report = decoded;
                arrangement_recovered = true;
            }
            Err(error) => report
                .notes
                .push(format!("GarageBand arrangement not decoded: {error}")),
        }
    }
    if !arrangement_recovered {
        let bytes = if summary.family == Family::GarageBand10 {
            band::modern_project_data(&root)
        } else {
            band::legacy_project_data(&root)
        };
        match bytes {
            Ok(Some(bytes)) => {
                let info = prowave_logicx_import::Project {
                    name: summary.name.clone(),
                    tempo: summary.tempo.unwrap_or(120.0),
                    key_signature: summary.key_signature.clone(),
                    time_signature: summary.signature.map(|(n, d)| format!("{n}/{d}")),
                    sample_rate: summary.sample_rate.map(f64::from),
                    channels: None,
                    alternative: 0,
                    logic_version: None,
                    project_data_bytes: bytes.len() as u64,
                };
                match crate::logicx::import_legacy_chunk(
                    &mut staged,
                    info,
                    &bytes,
                    &root,
                    summary.tempo.is_some(),
                    ctx,
                ) {
                    Ok(mut decoded) => {
                        decoded.garageband = true;
                        decoded.notes.extend(report.notes);
                        report = decoded;
                        arrangement_recovered = true;
                    }
                    Err(e) => report.notes.push(format!(
                        "Compatible GarageBand arrangement not decoded: {e}"
                    )),
                }
            }
            Ok(None) => {}
            Err(e) => report.notes.push(e),
        }
    }
    if !arrangement_recovered {
        report.notes.extend(summary.warnings);
        report
            .notes
            .push("Some legacy/iOS arrangements use records Pro Wave cannot decode yet.".into());
        if !staged.tracks.iter().any(|t| !t.regions.is_empty()) {
            if let Some(tempo) = summary.tempo {
                staged.tempo = (tempo as f32).clamp(MIN_BPM, MAX_BPM);
            }
            if let Some(sig) = summary.signature {
                staged.sig = sig;
            }
            if let Some(key) = summary
                .key_signature
                .as_deref()
                .and_then(crate::logicx::parse_key)
            {
                staged.key = key;
            }
        }
    }
    let decoded_tracks = staged.tracks.len();
    let mut audio_sources: std::collections::HashSet<PathBuf> = staged.tracks[first_track..]
        .iter()
        .flat_map(|t| &t.regions)
        .filter_map(|r| r.audio.as_ref())
        .filter_map(|audio| audio.file.path.canonicalize().ok())
        .collect();
    let has_midi = staged.tracks[first_track..]
        .iter()
        .flat_map(|t| &t.regions)
        .any(|r| !r.notes.is_empty());
    let mut recovered = 0;
    // Recover standalone MIDI before audio so that an archive with no project-level timing can
    // use identifiable MIDI timing. If a valid arrangement exists, only missing media types
    // become muted recovery tracks: no unknown project positions are invented or played.
    let mut media = summary.media.iter().collect::<Vec<_>>();
    media.sort_by_key(|m| !crate::midi_file::is_midi_path(Path::new(&m.path)));
    for media in media {
        if staged.tracks.len() >= prowave_engine::MAX_TRACKS {
            report
                .notes
                .push("The track limit was reached; remaining media was not imported.".into());
            break;
        }
        let file = root.join(&media.path);
        let is_midi = crate::midi_file::is_midi_path(&file);
        if !crate::import::is_audio_path(&file) && !is_midi {
            continue;
        }
        if arrangement_recovered && is_midi && has_midi {
            // A standalone MIDI export could duplicate the decoded notes; without an explicit
            // identity or original placement do not import a guessed second MIDI arrangement.
            continue;
        }
        let Ok(file) = file.canonicalize() else {
            report.notes.push(format!("{}: missing media", media.path));
            continue;
        };
        if !file.starts_with(&root) {
            report
                .notes
                .push(format!("{}: outside the project, skipped", media.path));
            continue;
        }
        if !is_midi && audio_sources.contains(&file) {
            continue;
        }
        let before = staged.tracks.len();
        if is_midi {
            let mut midi_project = staged.clone();
            // Bundle timing takes precedence over an unrelated standalone MIDI track.
            let allow_timing =
                !arrangement_recovered && summary.tempo.is_none() && summary.signature.is_none();
            match crate::midi_file::import_path_with_timing(&mut midi_project, &file, allow_timing)
            {
                Ok(n) => {
                    staged = midi_project;
                    recovered += n;
                    report.tracks += n;
                    report
                        .notes
                        .push(format!("{}: standalone MIDI file recovered", media.path));
                }
                Err(e) => report.notes.push(format!("{}: {e}", media.path)),
            }
        } else {
            match crate::import::import_audio(&mut staged, &file, ctx) {
                Ok(()) => {
                    audio_sources.insert(file.clone());
                    recovered += 1;
                    report.tracks += 1;
                }
                Err(e) => report.notes.push(format!("{}: {e}", media.path)),
            }
        }
        if arrangement_recovered {
            for track in &mut staged.tracks[before..] {
                track.mute = true;
                track.name = format!("Recovered: {}", track.name);
            }
        }
    }
    if arrangement_recovered && recovered > 0 {
        report.notes.push("The recognized arrangement was kept. Additional source media with unknown positions is on muted recovery tracks; unmute or move those regions to use it.".into());
        if decoded_tracks > first_track {
            staged.selected_track = first_track;
        }
    }
    if report.tracks == 0 {
        return Err(format!(
            "No playable GarageBand tracks could be imported. {}",
            report.notes.join(" ")
        ));
    }
    if !arrangement_recovered {
        report
            .notes
            .push("Recovered source media only; the original arrangement was not restored.".into());
    }
    *p = staged;
    Ok(report)
}

pub fn new_project(path: &Path, ctx: &egui::Context) -> Result<(Project, Report), String> {
    let mut p = Project::empty();
    p.tracks.clear();
    p.selected_track = 0;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("GarageBand Project");
    let lower = name.to_ascii_lowercase();
    let suffix = if lower.ends_with(".band.zip") {
        9
    } else if lower.ends_with(".band") {
        5
    } else if lower.ends_with(".zip") {
        4
    } else {
        0
    };
    p.name = name[..name.len() - suffix].to_string();
    let report = import(&mut p, path, ctx)?;
    Ok((p, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A 0.1 s, 44.1 kHz, 16-bit mono WAV holding a 440 Hz tone.
    fn wav() -> Vec<u8> {
        let rate = 44_100u32;
        let mut data = Vec::new();
        for i in 0..4_410 {
            let t = i as f32 / rate as f32;
            let value = (f32::sin(std::f32::consts::TAU * 440.0 * t) * 12_000.0) as i16;
            data.extend_from_slice(&value.to_le_bytes());
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        out
    }

    /// A GarageBand 10 bundle folder with one audio file.
    fn band(dir: &Path) -> PathBuf {
        let band = dir.join("Song.band");
        let alternative = band.join("Alternatives").join("000");
        std::fs::create_dir_all(&alternative).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(alternative.join("ProjectData"), [0x23, 0x47, 0xC0, 0xAB])
            .unwrap_or_else(|e| panic!("{e}"));
        let media = band.join("Media").join("Audio Files");
        std::fs::create_dir_all(&media).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(media.join("Take 1.wav"), wav()).unwrap_or_else(|e| panic!("{e}"));
        band
    }

    #[test]
    fn a_band_adds_a_track_for_its_audio_files() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = band(dir.path());
        assert!(prowave_garageband_import::detect(&path).is_ok());
        let ctx = egui::Context::default();
        let mut project = Project::empty();
        let before = project.tracks.len();
        let added = import(&mut project, &path, &ctx).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(added.tracks, 1);
        assert_eq!(project.tracks.len(), before + 1);
        let track = project.tracks.last().unwrap_or_else(|| panic!("a track"));
        assert_eq!(track.kind, crate::model::TrackKind::Audio);
        assert_eq!(track.regions.len(), 1, "one audio region");
        assert!(track.regions[0].audio.is_some());
    }

    #[test]
    fn a_folder_that_is_not_a_project_is_an_error() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        assert!(prowave_garageband_import::detect(dir.path()).is_err());
        let ctx = egui::Context::default();
        let mut project = Project::empty();
        assert!(import(&mut project, dir.path(), &ctx).is_err());
    }

    #[test]
    fn an_ios_zip_opens_audio_from_a_wrapped_bundle() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = dir.path().join("Phone Song.zip");
        let file = std::fs::File::create(&path).unwrap_or_else(|e| panic!("{e}"));
        let mut zip = zip::ZipWriter::new(file);
        use std::io::Write;
        zip.start_file(
            "Phone Song.band/projectData",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        zip.write_all(b"<plist version=\"1.0\"><dict/></plist>")
            .unwrap_or_else(|e| panic!("{e}"));
        zip.start_file(
            "Phone Song.band/Media/Take.wav",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        zip.write_all(&wav()).unwrap_or_else(|e| panic!("{e}"));
        zip.finish().unwrap_or_else(|e| panic!("{e}"));
        let ctx = egui::Context::default();
        assert!(is_bundle(&path), "plain .zip with a .band inside");
        let (project, report) = new_project(&path, &ctx).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(report.tracks, 1);
        assert!(report.notes.iter().any(|note| note.contains("arrangement")));
        assert_eq!(project.name, "Phone Song");
        assert_eq!(project.tracks.len(), 1);
        assert!(project.tracks[0].regions[0].audio.is_some());
    }

    #[test]
    fn modern_band_uses_the_logic_arrangement_reader() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = dir.path().join("Modern.band");
        let alternative = path.join("Alternatives/000");
        std::fs::create_dir_all(&alternative).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(alternative.join("MetaData.plist"), br#"<?xml version="1.0"?><plist version="1.0"><dict><key>BeatsPerMinute</key><real>95</real></dict></plist>"#)
            .unwrap_or_else(|e| panic!("{e}"));
        let mut payload = vec![0u8; 8];
        payload.extend_from_slice(&[0u8, b' ']);
        payload.extend_from_slice(b"Inst 1");
        payload.resize(25, 0);
        payload.extend_from_slice(&[0x29, 0xf5, 0xf7, 0xcf, 0x08, 0, 0, 0]);
        let mut project_data = vec![
            0x23, 0x47, 0xc0, 0xab, 0xcd, 9, 3, 0, 4, 0, 0, 0, 1, 0, 8, 0,
        ];
        project_data.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        project_data.extend_from_slice(&[0; 4]);
        project_data.extend_from_slice(&payload);
        std::fs::write(alternative.join("ProjectData"), project_data)
            .unwrap_or_else(|e| panic!("{e}"));
        let (project, report) =
            new_project(&path, &egui::Context::default()).unwrap_or_else(|e| panic!("{e}"));
        assert!(report.garageband);
        assert_eq!(report.tracks, 1);
        assert_eq!(project.tracks[0].name, "Inst 1");
        assert_eq!(project.tempo, 95.0);
    }

    #[test]
    fn an_ios_archive_with_known_project_data_decodes_its_track() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = dir.path().join("iOS Music.band");
        std::fs::create_dir(&path).unwrap_or_else(|e| panic!("{e}"));
        let xml = br#"<?xml version="1.0"?><plist version="1.0"><dict><key>$objects</key><array><dict><key>NS.data</key><data>I0fAq80JAwAEAAAAAQAIACEAAAAAAAAAAAAAAAAAAAAAIEluc3QgMQAAAAAAAAAAACn1988IAAAA</data></dict></array><key>tempo</key><real>96</real></dict></plist>"#;
        std::fs::write(path.join("projectData"), xml).unwrap_or_else(|e| panic!("{e}"));
        let (p, report) =
            new_project(&path, &egui::Context::default()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(report.tracks, 1);
        assert_eq!(p.tracks[0].name, "Inst 1");
        assert_eq!(p.tempo, 96.0);
    }

    #[test]
    fn actual_ios_keyed_dictionary_audio_placement_and_unplaced_source_remain_editable() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Export.zip");
        // Synthetic known AuRg v2, one source trim and a bar-2 placement event, inside a
        // Foundation keyed dictionary with XML-form UID references. No proprietary content.
        let xml = br#"<plist version="1.0"><dict><key>$archiver</key><string>NSKeyedArchiver</string><key>$top</key><dict><key>root</key><dict><key>CF$UID</key><integer>1</integer></dict></dict><key>$objects</key><array><string>$null</string><dict><key>NS.keys</key><array><dict><key>CF$UID</key><integer>2</integer></dict><dict><key>CF$UID</key><integer>3</integer></dict></array><key>NS.objects</key><array><dict><key>CF$UID</key><integer>4</integer></dict><dict><key>CF$UID</key><integer>5</integer></dict></array></dict><string>ProjectData</string><string>tempo</string><data>I0fAq80JAwAEAAAAAQAIACgBAAAAAAAAZ1J1QQIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAJ0IAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAFAEtub3duAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAkAAAAAJYAAAAAAAAAAAAAAAAAAAEAAIkAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=</data><real>97</real></array></dict></plist>"#;
        let known = wav();
        let mut extra = wav();
        extra[44..46].copy_from_slice(&1234i16.to_le_bytes());
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, data) in [
            (
                "iCloud Drive/Exports/Phone.band/projectData",
                xml.as_slice(),
            ),
            (
                "iCloud Drive/Exports/Phone.band/media/Known.wav",
                known.as_slice(),
            ),
            (
                "iCloud Drive/Exports/Phone.band/media/Extra.wav",
                extra.as_slice(),
            ),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.start_file(
            "iCloud Drive/Sibling.wav",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(&extra).unwrap();
        zip.finish().unwrap();
        assert!(
            is_bundle(&path),
            "nested iOS export recognized as a generic ZIP"
        );
        let summary = band::summary(&band::detect(&path).unwrap()).unwrap();
        assert_eq!(summary.name, "Phone");
        assert_eq!(summary.media.len(), 2);
        let original = std::fs::read(&path).unwrap();
        let ctx = egui::Context::default();
        let (mut p, report) = new_project(&path, &ctx).unwrap();
        assert_eq!(p.tempo, 97.0);
        assert_eq!(report.tracks, 2);
        assert_eq!(p.tracks.len(), 2);
        assert_eq!(p.tracks[0].regions[0].start_bar, 2.0);
        assert_eq!(
            p.tracks[0].regions[0].audio.as_ref().unwrap().len_frames,
            Some(2205)
        );
        assert!(p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .file
            .path
            .ends_with("Known.wav"));
        assert!(!p.tracks[0].mute);
        assert!(p.tracks[1].mute);
        assert!(p.tracks[1].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .file
            .path
            .ends_with("Extra.wav"));
        assert!(report
            .notes
            .iter()
            .any(|note| note.contains("muted recovery tracks")));
        p.tracks[0].regions[0].params.gain_db = -4.5;
        p.tracks[1].regions[0].start_bar = 3.0;
        p.tracks[1].mute = false;
        let dest = crate::project_io::save_project(&p, &dir.path().join("Edited")).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), original);
        let (back, warnings) = crate::project_io::open_project(&dest, &ctx).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.tempo, 97.0);
        assert_eq!(back.tracks[0].regions[0].params.gain_db, -4.5);
        assert_eq!(
            back.tracks[0].regions[0].audio.as_ref().unwrap().len_frames,
            Some(2205)
        );
        assert_eq!(back.tracks[1].regions[0].start_bar, 3.0);
        assert!(!back.tracks[1].mute);
        assert_eq!(
            std::fs::read(&back.tracks[0].regions[0].audio.as_ref().unwrap().file.path).unwrap(),
            known
        );
        assert_eq!(
            std::fs::read(&back.tracks[1].regions[0].audio.as_ref().unwrap().file.path).unwrap(),
            extra
        );
    }

    #[test]
    fn legacy_recognized_chunk_keeps_arrangement_and_muted_editable_media() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Edited.band");
        std::fs::create_dir_all(path.join("Media")).unwrap();
        let xml=br#"<?xml version="1.0"?><plist version="1.0"><dict><key>$objects</key><array><dict><key>NS.data</key><data>I0fAq80JAwAEAAAAAQAIACEAAAAAAAAAAAAAAAAAAAAAIEluc3QgMQAAAAAAAAAAACn1988IAAAA</data></dict></array><key>tempo</key><real>96</real><key>keySignature</key><string>G minor</string></dict></plist>"#;
        std::fs::write(path.join("projectData"), xml).unwrap();
        let samples = wav();
        std::fs::write(path.join("Media/Take.wav"), &samples).unwrap();
        let ctx = egui::Context::default();
        let (mut p, report) = new_project(&path, &ctx).unwrap();
        assert_eq!(p.tempo, 96.0);
        assert_eq!(p.key, "Gmin");
        assert_eq!(p.tracks.len(), 2);
        assert_eq!(p.tracks[0].name, "Inst 1");
        assert!(p.tracks[1].mute);
        assert!(report
            .notes
            .iter()
            .any(|n| n.contains("muted recovery tracks")));
        p.tracks[1].mute = false;
        p.tracks[1].regions[0].start_bar = 2.0;
        let saved = crate::project_io::save_project(&p, &dir.path().join("new")).unwrap();
        let (p, warnings) = crate::project_io::open_project(&saved, &ctx).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(p.tracks[1].regions[0].start_bar, 2.0);
        assert!(!p.tracks[1].mute);
        assert_eq!(p.key, "Gmin");
        assert_eq!(std::fs::read(path.join("Media/Take.wav")).unwrap(), samples);
        assert_eq!(std::fs::read(path.join("projectData")).unwrap(), xml);
    }

    #[test]
    fn modern_numbered_alternative_missing_metadata_still_decodes_known_records() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Modern.band");
        let alternative = path.join("Alternatives/003");
        std::fs::create_dir_all(&alternative).unwrap();
        let mut payload = vec![0u8; 8];
        payload.extend([0u8, b' ']);
        payload.extend(b"Inst 1");
        payload.resize(25, 0);
        payload.extend([0x29, 0xf5, 0xf7, 0xcf, 0x08, 0, 0, 0]);
        let mut project_data = vec![
            0x23, 0x47, 0xc0, 0xab, 0xcd, 9, 3, 0, 4, 0, 0, 0, 1, 0, 8, 0,
        ];
        project_data.extend((payload.len() as u32).to_le_bytes());
        project_data.extend([0; 4]);
        project_data.extend(payload);
        std::fs::write(alternative.join("ProjectData"), &project_data).unwrap();
        let (p, report) = new_project(&path, &egui::Context::default()).unwrap();
        assert_eq!(report.tracks, 1);
        assert_eq!(p.tracks[0].name, "Inst 1");
        assert_eq!(
            std::fs::read(alternative.join("ProjectData")).unwrap(),
            project_data
        );
    }

    #[test]
    fn legacy_standalone_midi_does_not_override_explicit_bundle_timing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Timing.band");
        std::fs::create_dir_all(path.join("Media")).unwrap();
        std::fs::write(path.join("projectData"),br#"<plist version="1.0"><dict><key>tempo</key><real>95</real><key>timeSignature</key><string>3/4</string></dict></plist>"#).unwrap();
        let events = [
            0, 0xff, 0x51, 3, 0x07, 0xa1, 0x20, 0, 0xff, 0x58, 4, 4, 2, 24, 8, 0, 0x90, 60, 100,
            0x83, 0x60, 0x80, 60, 0, 0, 0xff, 0x2f, 0,
        ];
        let mut midi = b"MThd".to_vec();
        midi.extend([0, 0, 0, 6, 0, 0, 0, 1, 1, 0xe0]);
        midi.extend(b"MTrk");
        midi.extend((events.len() as u32).to_be_bytes());
        midi.extend(events);
        std::fs::write(path.join("Media/MIDI.mid"), midi).unwrap();
        let (p, report) = new_project(&path, &egui::Context::default()).unwrap();
        assert_eq!(report.tracks, 1);
        assert_eq!(p.tempo, 95.0);
        assert_eq!(p.sig, (3, 4));
        assert_eq!(p.tracks[0].regions[0].notes[0].pitch, 60);
    }

    #[test]
    fn legacy_bundle_recovers_standalone_midi_without_inventing_arrangement() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = dir.path().join("iPad.band");
        std::fs::create_dir_all(path.join("Media")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(path.join("projectData"), b"legacy").unwrap_or_else(|e| panic!("{e}"));
        let midi = [
            0x4d, 0x54, 0x68, 0x64, 0, 0, 0, 6, 0, 0, 0, 1, 1, 0xe0, 0x4d, 0x54, 0x72, 0x6b, 0, 0,
            0, 13, 0, 0x90, 60, 100, 0x83, 0x60, 0x80, 60, 0, 0, 0xff, 0x2f, 0,
        ];
        std::fs::write(path.join("Media/Take.mid"), midi).unwrap_or_else(|e| panic!("{e}"));
        let (p, report) =
            new_project(&path, &egui::Context::default()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(report.tracks, 1);
        assert_eq!(p.tracks[0].regions[0].notes.len(), 1);
        assert_eq!(p.tracks[0].regions[0].notes[0].pitch, 60);
        assert!(report.notes.iter().any(|n| n.contains("standalone MIDI")));
    }

    #[test]
    fn imported_garageband_audio_can_be_edited_and_saved_with_media() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let source = band(dir.path());
        let original_audio = std::fs::read(source.join("Media/Audio Files/Take 1.wav"))
            .unwrap_or_else(|e| panic!("{e}"));
        let ctx = egui::Context::default();
        let (mut p, report) = new_project(&source, &ctx).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(report.tracks, 1);
        let region = &mut p.tracks[0].regions[0];
        region.start_bar = 4.0;
        region.params.gain_db = -5.0;
        let saved = crate::project_io::save_project(&p, &dir.path().join("Edited"))
            .unwrap_or_else(|e| panic!("{e}"));
        let (reopened, warnings) =
            crate::project_io::open_project(&saved, &ctx).unwrap_or_else(|e| panic!("{e}"));
        assert!(warnings.is_empty(), "{warnings:?}");
        let region = &reopened.tracks[0].regions[0];
        assert_eq!(region.start_bar, 4.0);
        assert_eq!(region.params.gain_db, -5.0);
        assert!(region.audio.is_some());
        assert_eq!(
            std::fs::read(source.join("Media/Audio Files/Take 1.wav"))
                .unwrap_or_else(|e| panic!("{e}")),
            original_audio
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_external_media_folder_is_not_followed() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = dir.path().join("External.band");
        std::fs::create_dir(&path).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(path.join("projectData"), b"legacy").unwrap_or_else(|e| panic!("{e}"));
        let outside = dir.path().join("Outside");
        std::fs::create_dir(&outside).unwrap_or_else(|e| panic!("{e}"));
        symlink(&outside, path.join("Media")).unwrap_or_else(|e| panic!("{e}"));
        let mut p = Project::empty();
        assert!(import(&mut p, &path, &egui::Context::default()).is_err());
    }

    #[test]
    fn an_unrelated_zip_is_not_mistaken_for_a_garageband_project() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = dir.path().join("Archive.zip");
        let mut zip =
            zip::ZipWriter::new(std::fs::File::create(&path).unwrap_or_else(|e| panic!("{e}")));
        use std::io::Write;
        zip.start_file("notes.txt", zip::write::SimpleFileOptions::default())
            .unwrap_or_else(|e| panic!("{e}"));
        zip.write_all(b"not a project")
            .unwrap_or_else(|e| panic!("{e}"));
        zip.finish().unwrap_or_else(|e| panic!("{e}"));
        assert!(!is_bundle(&path));
    }

    #[test]
    fn ambiguous_wrappers_and_case_aliases_fail_before_import_changes() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        for (index, entries) in [
            vec!["projectData", "Other.band/projectData", "Media/A.wav"],
            vec![
                "Nested/Song.band/projectData",
                "Nested/Song.band/Media/A.wav",
                "Nested/Song.band/Media/a.wav",
            ],
            vec![
                "Nested/Song.band/projectData",
                "Nested/Song.band/Media/A.wav",
                "../outside.wav",
            ],
            vec![
                "Nested/Song.band/projectData",
                "Nested/Song.band/Media/A.wav",
                "Nested/Song.band/media/B.wav",
            ],
        ]
        .into_iter()
        .enumerate()
        {
            let path = dir.path().join(format!("Unsafe{index}.band.zip"));
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            for name in entries {
                zip.start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                if name.ends_with("projectData") {
                    zip.write_all(b"<plist version=\"1.0\"><dict/></plist>")
                        .unwrap();
                } else {
                    zip.write_all(&wav()).unwrap();
                }
            }
            zip.finish().unwrap();
            let original = std::fs::read(&path).unwrap();
            let mut p = Project::empty();
            let before = crate::file_commands::content(&p);
            assert!(import(&mut p, &path, &ctx).is_err(), "archive {index}");
            assert_eq!(crate::file_commands::content(&p), before);
            assert_eq!(std::fs::read(&path).unwrap(), original);
        }
        assert!(!dir.path().join("outside.wav").exists());
    }

    #[test]
    fn a_bad_archive_does_not_change_the_project() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = dir.path().join("Bad.band");
        std::fs::write(&path, b"not a zip").unwrap_or_else(|e| panic!("{e}"));
        let mut project = Project::empty();
        let before = project.tracks.len();
        assert!(import(&mut project, &path, &egui::Context::default()).is_err());
        assert_eq!(project.tracks.len(), before);
    }
}
