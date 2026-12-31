//! What `ProjectData` holds in plain sight: binary plists, JSON documents and references to
//! files, carved out of a payload that also holds noise and things that only look like them.

use prowave_logicx_import::{read_embedded, read_full};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAGIC: [u8; 4] = [0x23, 0x47, 0xC0, 0xAB];

/// A bundle whose `ProjectData` has `payload` after a valid root header.
fn bundle_with(dir: &Path, payload: &[u8]) -> PathBuf {
    let bundle = dir.join("Song.logicx");
    let alt = bundle.join("Alternatives/000");
    fs::create_dir_all(&alt).expect("alternative");
    fs::write(
        alt.join("MetaData.plist"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>BeatsPerMinute</key><real>120.0</real></dict></plist>"#,
    )
    .expect("plist");
    let mut data = MAGIC.to_vec();
    data.extend_from_slice(&[0xCD, 0x09, 0x03, 0x00, 0x04, 0, 0, 0, 0x01, 0, 0x08, 0]);
    data.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    data.extend_from_slice(&[0; 4]);
    data.extend_from_slice(payload);
    fs::write(alt.join("ProjectData"), data).expect("ProjectData");
    bundle
}

/// A binary plist of `value`.
fn bplist(value: &plist::Value) -> Vec<u8> {
    let mut out = Vec::new();
    value.to_writer_binary(&mut out).expect("bplist");
    out
}

fn file_ref(path: &str, index: u64) -> Vec<u8> {
    let mut d = plist::Dictionary::new();
    d.insert(
        "CFilePathStorage_RelativePath".into(),
        plist::Value::String(path.into()),
    );
    d.insert(
        "CSFPS_FileIndex".into(),
        plist::Value::Integer(index.into()),
    );
    bplist(&plist::Value::Dictionary(d))
}

fn keyed_archive() -> Vec<u8> {
    let mut d = plist::Dictionary::new();
    d.insert(
        "$archiver".into(),
        plist::Value::String("NSKeyedArchiver".into()),
    );
    d.insert(
        "$objects".into(),
        plist::Value::Array(vec![plist::Value::String("$null".into())]),
    );
    bplist(&plist::Value::Dictionary(d))
}

fn noise(n: usize, seed: u32) -> Vec<u8> {
    let mut x = seed | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            // Never the first byte of either marker, so noise cannot spell one.
            (x as u8) % 100 + 128
        })
        .collect()
}

#[test]
fn plists_json_and_file_references_are_found_among_noise() {
    let mut payload = noise(300, 1);
    payload.extend(keyed_archive());
    payload.extend(noise(97, 2));
    payload.extend(file_ref("LOGIC_CONTENT/Samples/Kick.aif", 3));
    payload.extend(noise(11, 3));
    payload.extend(file_ref("LOGIC_CONTENT/Samples/Snare.aif", 4));
    payload.extend(file_ref("LOGIC_CONTENT/Samples/Kick.aif", 5));
    payload.extend(noise(40, 4));
    payload.extend(br#"{"cst":{"name":"a}b{c \" d","n":[1,{"x":2}]}}"#);
    payload.extend(noise(20, 5));
    // A brace-matched object that is not JSON is left out; so is one that is not closed.
    payload.extend(br#"{"cst":{not json}}"#);
    payload.extend(br#"{"cst":{"open":"never closed"#);
    let dir = tempfile::tempdir().expect("dir");
    let bundle = bundle_with(dir.path(), &payload);
    let found = read_embedded(&bundle).expect("scan");
    assert_eq!(found.plists, 4);
    assert_eq!(found.keyed_archives, 1);
    assert_eq!(found.file_refs.len(), 3);
    assert_eq!(
        found.paths(),
        vec![
            "LOGIC_CONTENT/Samples/Kick.aif",
            "LOGIC_CONTENT/Samples/Snare.aif"
        ]
    );
    assert_eq!(found.file_refs[0].index, Some(3));
    assert!(found
        .file_refs
        .windows(2)
        .all(|w| w[0].offset < w[1].offset));
    assert_eq!(found.json_documents.len(), 1);
    assert_eq!(found.json_documents[0].keys, vec!["cst".to_string()]);
    assert!(!found.incomplete);
    // The same through the whole project.
    let full = read_full(&bundle).expect("full");
    assert_eq!(
        full.referenced_files,
        vec![
            "LOGIC_CONTENT/Samples/Kick.aif",
            "LOGIC_CONTENT/Samples/Snare.aif"
        ]
    );
}

#[test]
fn a_bookmark_is_counted_by_its_size_and_not_decoded() {
    let mut d = plist::Dictionary::new();
    d.insert(
        "CFileRef_Bookmark".into(),
        plist::Value::Data(vec![7u8; 972]),
    );
    let payload = bplist(&plist::Value::Dictionary(d));
    let dir = tempfile::tempdir().expect("dir");
    let found = read_embedded(&bundle_with(dir.path(), &payload)).expect("scan");
    assert_eq!(found.file_refs.len(), 1);
    assert_eq!(found.file_refs[0].bookmark_bytes, Some(972));
    assert_eq!(found.file_refs[0].path, None);
    assert!(found.paths().is_empty());
}

#[test]
fn things_that_only_look_like_a_plist_are_passed_over() {
    // The magic with nothing after it, with a trailer that does not fit, and cut off in the
    // middle of a real plist; a real one after each is still found.
    let real = file_ref("a/b.wav", 1);
    let mut payload = b"bplist00".to_vec();
    payload.extend_from_slice(&[0u8; 100]);
    payload.extend_from_slice(b"bplist00");
    let mut trailer = [0u8; 32];
    trailer[6] = 1;
    trailer[8..16].copy_from_slice(&5u64.to_be_bytes());
    payload.extend_from_slice(&trailer);
    payload.extend_from_slice(&real[..real.len() / 2]);
    payload.extend_from_slice(&real);
    payload.extend_from_slice(&real[..real.len() - 5]);
    let dir = tempfile::tempdir().expect("dir");
    let found = read_embedded(&bundle_with(dir.path(), &payload)).expect("scan");
    assert_eq!(found.file_refs.len(), 1);
    assert_eq!(found.paths(), vec!["a/b.wav"]);
}

#[test]
fn a_payload_of_nothing_but_the_magic_is_cut_off_by_the_bound_and_says_so() {
    let payload: Vec<u8> = b"bplist00".repeat(250_000);
    let dir = tempfile::tempdir().expect("dir");
    let bundle = bundle_with(dir.path(), &payload);
    let began = Instant::now();
    let found = read_embedded(&bundle).expect("scan");
    assert!(found.incomplete);
    assert_eq!(found.plists, 0);
    assert!(
        began.elapsed() < Duration::from_secs(60),
        "took {:?}",
        began.elapsed()
    );
}

#[test]
fn a_json_object_that_never_closes_is_not_followed_past_its_bound() {
    let mut payload = Vec::new();
    for _ in 0..200 {
        payload.extend_from_slice(br#"{"cst":{"a":"#);
        payload.extend(noise(50_000, 9));
    }
    let dir = tempfile::tempdir().expect("dir");
    let found = read_embedded(&bundle_with(dir.path(), &payload)).expect("scan");
    assert!(found.json_documents.is_empty());
}

#[test]
fn a_bundle_that_cannot_be_read_is_an_error_here_too() {
    let dir = tempfile::tempdir().expect("dir");
    assert!(read_embedded(dir.path()).is_err());
}
