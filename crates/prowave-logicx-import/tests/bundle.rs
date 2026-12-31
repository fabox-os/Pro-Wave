//! The bundle tools: checking a `.logicx`, copying it exactly, and making a copy with another
//! tempo or time signature. Every test builds its bundle in a temporary folder.

use prowave_logicx_import::{copy, read, set_metadata, verify, BundleError, Changes, TEMPO_RANGE};
use std::fs;
use std::path::{Path, PathBuf};

const MAGIC: [u8; 4] = [0x23, 0x47, 0xC0, 0xAB];

/// The `MetaData.plist` keys of a project Logic wrote, as an XML plist.
fn metadata_xml(audio_files: &[&str]) -> String {
    let files: String = audio_files
        .iter()
        .map(|f| format!("<string>{f}</string>"))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>BeatsPerMinute</key><real>120.0</real>
<key>SongKey</key><string>C</string>
<key>SongGenderKey</key><string>major</string>
<key>SongSignatureNumerator</key><integer>4</integer>
<key>SongSignatureDenominator</key><integer>4</integer>
<key>SampleRate</key><integer>48000</integer>
<key>NumberOfTracks</key><integer>27</integer>
<key>SignatureKey</key><integer>7</integer>
<key>HasGrid</key><false/>
<key>AudioFiles</key><array>{files}</array>
</dict></plist>"#
    )
}

fn info_xml() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>LastSavedFrom</key><string>Logic Pro 11.0</string>
<key>BundleVersion</key><real>2.0</real>
</dict></plist>"#
}

/// A bundle named `name` in `dir`: its plists, a stub `ProjectData`, and some audio.
fn make_bundle(dir: &Path, name: &str, audio_files: &[&str], binary_metadata: bool) -> PathBuf {
    let bundle = dir.join(name);
    let alt = bundle.join("Alternatives/000");
    fs::create_dir_all(&alt).expect("alternative");
    fs::create_dir_all(bundle.join("Resources")).expect("resources");
    fs::create_dir_all(bundle.join("Media/Audio Files")).expect("media");
    let xml = metadata_xml(audio_files);
    if binary_metadata {
        let value: plist::Value = plist::from_bytes(xml.as_bytes()).expect("xml");
        value
            .to_file_binary(alt.join("MetaData.plist"))
            .expect("binary plist");
    } else {
        fs::write(alt.join("MetaData.plist"), xml).expect("plist");
    }
    fs::write(
        bundle.join("Resources/ProjectInformation.plist"),
        info_xml(),
    )
    .expect("info");
    // The root header: the magic, three words, the length of what follows and a word more.
    let payload: Vec<u8> = (0..4096u32)
        .flat_map(|i| (i.wrapping_mul(2_654_435_761)).to_le_bytes())
        .collect();
    let mut data = MAGIC.to_vec();
    data.extend_from_slice(&[0xCD, 0x09, 0x03, 0x00, 0x04, 0, 0, 0, 0x01, 0, 0x08, 0]);
    data.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    data.extend_from_slice(&[0; 4]);
    data.extend_from_slice(&payload);
    fs::write(alt.join("ProjectData"), data).expect("ProjectData");
    for f in audio_files {
        // Only plain names inside the bundle are written: a test must never write elsewhere.
        let plain = Path::new(f)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        if plain {
            fs::write(bundle.join("Media").join(f), b"RIFF....audio").expect("audio");
        }
    }
    bundle
}

/// Every file under `root` with its bytes, by path relative to `root`.
fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .expect("inside")
                    .display()
                    .to_string();
                out.push((rel, fs::read(&path).expect("read")));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn a_copy_is_every_file_byte_for_byte_and_the_report_counts_them() {
    let dir = tempfile::tempdir().expect("dir");
    let src = make_bundle(
        dir.path(),
        "Song.logicx",
        &["Audio Files/a.wav", "Audio Files/b.wav"],
        true,
    );
    let dst = dir.path().join("out/Copy.logicx");
    let report = copy(&src, &dst).expect("copy");
    assert_eq!(tree(&src), tree(&dst));
    assert_eq!(report.files, tree(&src).len());
    assert_eq!(
        report.bytes,
        tree(&src).iter().map(|(_, b)| b.len() as u64).sum::<u64>()
    );
    assert!(report.links_skipped.is_empty());
    // An empty directory is made again, too.
    assert!(dst.join("Media/Audio Files").is_dir());
}

#[test]
fn a_copy_never_replaces_anything_and_cannot_go_inside_what_it_copies() {
    let dir = tempfile::tempdir().expect("dir");
    let src = make_bundle(dir.path(), "Song.logicx", &[], false);
    let there = dir.path().join("There.logicx");
    fs::create_dir_all(&there).expect("dir");
    fs::write(there.join("mine.txt"), "mine").expect("file");
    assert!(matches!(copy(&src, &there), Err(BundleError::Exists(_))));
    assert_eq!(
        fs::read_to_string(there.join("mine.txt")).expect("kept"),
        "mine"
    );
    // A file is not a place for a copy either.
    let file = dir.path().join("file.txt");
    fs::write(&file, "x").expect("file");
    assert!(matches!(copy(&src, &file), Err(BundleError::Exists(_))));
    // Inside the project: refused, and nothing is made there.
    let inside = src.join("Media/Copy.logicx");
    assert!(matches!(copy(&src, &inside), Err(BundleError::Invalid(_))));
    assert!(!inside.exists());
}

#[test]
fn what_is_not_a_bundle_is_not_copied() {
    let dir = tempfile::tempdir().expect("dir");
    let plain = dir.path().join("plain");
    fs::create_dir_all(&plain).expect("dir");
    fs::write(plain.join("a.txt"), "a").expect("file");
    let dst = dir.path().join("out");
    assert!(matches!(copy(&plain, &dst), Err(BundleError::Read(_))));
    assert!(!dst.exists());
}

#[cfg(unix)]
#[test]
fn a_link_in_a_bundle_is_left_out_of_a_copy_and_not_followed() {
    let dir = tempfile::tempdir().expect("dir");
    let secret = dir.path().join("secret.txt");
    fs::write(&secret, "private").expect("secret");
    let src = make_bundle(dir.path(), "Song.logicx", &[], false);
    std::os::unix::fs::symlink(&secret, src.join("Media/leak.txt")).expect("link");
    let dst = dir.path().join("Copy.logicx");
    let report = copy(&src, &dst).expect("copy");
    assert_eq!(report.links_skipped, vec!["Media/leak.txt".to_string()]);
    assert!(!dst.join("Media/leak.txt").exists());
    // The check says so as well.
    let checked = verify(&src).expect("verify");
    assert!(checked
        .problems
        .iter()
        .any(|p| p.contains("leak.txt") && p.contains("link")));
}

#[test]
fn a_copy_with_another_tempo_changes_the_plist_and_nothing_else() {
    for binary in [true, false] {
        let dir = tempfile::tempdir().expect("dir");
        let src = make_bundle(dir.path(), "Song.logicx", &["Audio Files/a.wav"], binary);
        let before = tree(&src);
        let dst = dir.path().join("Faster.logicx");
        let changes = Changes {
            tempo: Some(97.5),
            numerator: Some(7),
            denominator: Some(8),
        };
        let done = set_metadata(&src, &dst, &changes).expect("set");
        // What the copy says now.
        assert_eq!(done.info.tempo, 97.5);
        assert_eq!(done.info.time_signature.as_deref(), Some("7/8"));
        assert_eq!(read(&dst).expect("read").tempo, 97.5);
        // The original is exactly as it was.
        assert_eq!(tree(&src), before);
        // Every other file of the copy is as it was, `ProjectData` included.
        let after = tree(&dst);
        let others = |t: &[(String, Vec<u8>)]| {
            t.iter()
                .filter(|(p, _)| !p.ends_with("MetaData.plist"))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(others(&after), others(&before));
        // In the plist: the three values changed and every other key is the same.
        let load = |root: &Path| -> plist::Dictionary {
            plist::Value::from_file(root.join("Alternatives/000/MetaData.plist"))
                .expect("plist")
                .into_dictionary()
                .expect("dict")
        };
        let (old, new) = (load(&src), load(&dst));
        let changed = [
            "BeatsPerMinute",
            "SongSignatureNumerator",
            "SongSignatureDenominator",
        ];
        assert_eq!(old.len(), new.len(), "binary {binary}");
        for (key, value) in old.iter() {
            if changed.contains(&key.as_str()) {
                assert_ne!(new.get(key), Some(value), "{key} was not changed");
            } else {
                assert_eq!(new.get(key), Some(value), "{key} was changed");
            }
        }
        // The format of the plist is kept.
        let bytes = fs::read(dst.join("Alternatives/000/MetaData.plist")).expect("bytes");
        assert_eq!(bytes.starts_with(b"bplist"), binary);
    }
}

#[test]
fn one_number_of_the_meter_is_changed_alone_and_the_older_keys_follow() {
    let dir = tempfile::tempdir().expect("dir");
    let src = make_bundle(dir.path(), "Song.logicx", &[], false);
    // A plist that also has the older names.
    let path = src.join("Alternatives/000/MetaData.plist");
    let text = fs::read_to_string(&path)
        .expect("plist")
        .replace(
            "<key>HasGrid</key>",
            "<key>tempo</key><real>120</real><key>timeSignature</key><string>4/4</string><key>HasGrid</key>",
        );
    fs::write(&path, text).expect("plist");
    let dst = dir.path().join("Waltz.logicx");
    let done = set_metadata(
        &src,
        &dst,
        &Changes {
            numerator: Some(3),
            ..Changes::default()
        },
    )
    .expect("set");
    assert_eq!(done.info.time_signature.as_deref(), Some("3/4"));
    let new = plist::Value::from_file(dst.join("Alternatives/000/MetaData.plist"))
        .expect("plist")
        .into_dictionary()
        .expect("dict");
    assert_eq!(
        new.get("timeSignature").and_then(|v| v.as_string()),
        Some("3/4")
    );
    assert_eq!(new.get("tempo").and_then(|v| v.as_real()), Some(120.0));
}

#[test]
fn values_out_of_range_and_nothing_to_change_make_no_copy() {
    let dir = tempfile::tempdir().expect("dir");
    let src = make_bundle(dir.path(), "Song.logicx", &[], true);
    let dst = dir.path().join("Never.logicx");
    let bad = [
        Changes::default(),
        Changes {
            tempo: Some(0.0),
            ..Changes::default()
        },
        Changes {
            tempo: Some(TEMPO_RANGE.1 + 1.0),
            ..Changes::default()
        },
        Changes {
            tempo: Some(f64::NAN),
            ..Changes::default()
        },
        Changes {
            numerator: Some(0),
            ..Changes::default()
        },
        Changes {
            numerator: Some(100),
            ..Changes::default()
        },
        Changes {
            denominator: Some(3),
            ..Changes::default()
        },
        Changes {
            denominator: Some(128),
            ..Changes::default()
        },
    ];
    for changes in bad {
        assert!(
            matches!(
                set_metadata(&src, &dst, &changes),
                Err(BundleError::Invalid(_))
            ),
            "{changes:?}"
        );
        assert!(!dst.exists());
    }
}

#[test]
fn a_meter_number_alone_is_refused_when_the_plist_has_no_meter_and_the_copy_is_removed() {
    let dir = tempfile::tempdir().expect("dir");
    let src = make_bundle(dir.path(), "Song.logicx", &[], false);
    let path = src.join("Alternatives/000/MetaData.plist");
    let text = fs::read_to_string(&path).expect("plist");
    let text = text
        .replace(
            "<key>SongSignatureNumerator</key><integer>4</integer>\n",
            "",
        )
        .replace(
            "<key>SongSignatureDenominator</key><integer>4</integer>\n",
            "",
        );
    fs::write(&path, text).expect("plist");
    let dst = dir.path().join("Never.logicx");
    let e = set_metadata(
        &src,
        &dst,
        &Changes {
            numerator: Some(3),
            ..Changes::default()
        },
    )
    .expect_err("no meter to change");
    assert!(matches!(e, BundleError::Invalid(_)), "{e}");
    assert!(!dst.exists(), "the copy is taken away");
    // Both numbers given: the meter is written.
    let ok = set_metadata(
        &src,
        &dst,
        &Changes {
            numerator: Some(3),
            denominator: Some(4),
            ..Changes::default()
        },
    )
    .expect("both");
    assert_eq!(ok.info.time_signature.as_deref(), Some("3/4"));
}

#[test]
fn a_check_counts_what_is_there_and_says_what_is_wrong() {
    let dir = tempfile::tempdir().expect("dir");
    let src = make_bundle(dir.path(), "Song.logicx", &["Audio Files/a.wav"], false);
    let ok = verify(&src).expect("verify");
    assert!(ok.ok(), "{:?}", ok.problems);
    assert_eq!(ok.plists, 2);
    assert_eq!(ok.plists_read, 2);
    assert_eq!(ok.declared_tracks, Some(27));
    assert_eq!((ok.audio_files, ok.audio_files_present), (1, 1));
    assert_eq!(ok.info.tempo, 120.0);
    assert_eq!(ok.files, tree(&src).len());
    // A listed file that is not there, and a plist that does not parse.
    fs::remove_file(src.join("Media/Audio Files/a.wav")).expect("remove");
    fs::write(src.join("Resources/Extra.plist"), "not a plist").expect("bad plist");
    let bad = verify(&src).expect("verify");
    assert!(!bad.ok());
    assert_eq!((bad.audio_files, bad.audio_files_present), (1, 0));
    assert_eq!((bad.plists, bad.plists_read), (3, 2));
    assert!(
        bad.problems.iter().any(|p| p.contains("a.wav")),
        "{:?}",
        bad.problems
    );
    assert!(
        bad.problems.iter().any(|p| p.contains("Extra.plist")),
        "{:?}",
        bad.problems
    );
}

#[test]
fn a_check_of_what_is_not_a_project_or_is_cut_short_is_an_error() {
    let dir = tempfile::tempdir().expect("dir");
    let plain = dir.path().join("plain");
    fs::create_dir_all(&plain).expect("dir");
    assert!(matches!(verify(&plain), Err(BundleError::Read(_))));
    let src = make_bundle(dir.path(), "Song.logicx", &[], false);
    fs::write(src.join("Alternatives/000/ProjectData"), b"nope").expect("data");
    assert!(matches!(verify(&src), Err(BundleError::Read(_))));
}

#[test]
fn audio_file_names_that_lead_out_of_the_bundle_are_not_found() {
    let dir = tempfile::tempdir().expect("dir");
    fs::write(dir.path().join("outside.wav"), b"x").expect("outside");
    let src = make_bundle(
        dir.path(),
        "Song.logicx",
        &["../outside.wav", "/etc/hostname"],
        false,
    );
    // Names that lead out of the bundle are listed, never written by `make_bundle`, and not
    // found even though `../outside.wav` is a file (beside the bundle).
    let report = verify(&src).expect("verify");
    assert_eq!(report.audio_files, 2);
    assert_eq!(report.audio_files_present, 0);
    assert_eq!(
        report
            .problems
            .iter()
            .filter(|p| p.contains("not in the bundle"))
            .count(),
        2
    );
}
