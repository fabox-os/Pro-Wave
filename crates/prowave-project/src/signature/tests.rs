use super::*;
use crate::{load, save, MediaFile, ProjectDoc, TrackDoc, PROJECT_JSON};
use std::path::PathBuf;

/// RFC 8032 §7.1, test 1.
const SEED: &str = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
const PUBLIC: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";

fn identity() -> Identity {
    Identity::from_seed(&from_hex::<32>(SEED).unwrap()).unwrap()
}

fn project(dir: &Path) -> PathBuf {
    let audio = dir.join("take.wav");
    std::fs::write(&audio, vec![7u8; 200_000]).unwrap();
    let path = dir.join("song.prowave");
    let doc = ProjectDoc {
        name: "Song".into(),
        tracks: vec![TrackDoc {
            name: "Keys".into(),
            ..TrackDoc::default()
        }],
        ..ProjectDoc::default()
    };
    let media = MediaFile {
        zip_path: "media/0_take.wav".into(),
        source: audio,
    };
    save(&path, &doc, &[media]).unwrap();
    path
}

/// Writes `path` again, letting `edit` change the bytes of each entry or drop it, then adds
/// `extra`.
fn rewrite(path: &Path, edit: impl Fn(&str, Vec<u8>) -> Option<Vec<u8>>, extra: Option<&str>) {
    let mut zip = ZipArchive::new(File::open(path).unwrap()).unwrap();
    let mut entries = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        let name = entry.name().unwrap().into_owned();
        entries.push((name, bytes));
    }
    let mut out = ZipWriter::new(File::create(path).unwrap());
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let added = extra.map(|name| (name.to_string(), vec![1, 2, 3]));
    for (name, bytes) in entries {
        if let Some(bytes) = edit(&name, bytes) {
            out.start_file(name.as_str(), stored).unwrap();
            out.write_all(&bytes).unwrap();
        }
    }
    if let Some((name, bytes)) = added {
        out.start_file(name.as_str(), stored).unwrap();
        out.write_all(&bytes).unwrap();
    }
    out.finish().unwrap();
}

fn valid(signer: &str, signed_at: u64) -> Status {
    Status::Valid {
        signer: signer.into(),
        public_key: identity().public_key(),
        signed_at,
    }
}

#[test]
fn the_key_is_the_one_of_the_standard() {
    assert_eq!(to_hex(&identity().public_key()), PUBLIC);
    assert_eq!(fingerprint(&identity().public_key()).len(), 39);
    assert_ne!(new_seed().unwrap(), new_seed().unwrap());
}

#[test]
fn a_signed_file_verifies_and_still_opens() {
    let dir = tempfile::tempdir().unwrap();
    let path = project(dir.path());
    assert_eq!(verify(&path).unwrap(), Status::Unsigned);
    sign(&path, &identity(), "Ada", 1000).unwrap();
    assert_eq!(verify(&path).unwrap(), valid("Ada", 1000));
    // Signing again replaces the signature.
    sign(&path, &identity(), "Grace", 2000).unwrap();
    assert_eq!(verify(&path).unwrap(), valid("Grace", 2000));
    let media = dir.path().join("out");
    let doc = load(&path, &media).unwrap();
    assert_eq!(doc.tracks[0].name, "Keys");
    assert_eq!(
        std::fs::read(media.join("media/0_take.wav")).unwrap().len(),
        200_000
    );
    // A new save has no signature.
    save(&path, &doc, &[]).unwrap();
    assert_eq!(verify(&path).unwrap(), Status::Unsigned);
}

#[test]
fn every_kind_of_change_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let signed = project(dir.path());
    sign(&signed, &identity(), "Ada", 1000).unwrap();
    let copy = dir.path().join("copy.prowave");
    type Edit = fn(&str, Vec<u8>) -> Option<Vec<u8>>;
    let keep: Edit = |_, b| Some(b);
    let cases: [(Edit, Option<&str>, Fault); 5] = [
        (
            |name, mut b| {
                if name != PROJECT_JSON && name != ENTRY {
                    b[100_000] ^= 1;
                }
                Some(b)
            },
            None,
            Fault::Changed("media/0_take.wav".into()),
        ),
        (
            |name, mut b| {
                if name == PROJECT_JSON {
                    b.push(b' ');
                }
                Some(b)
            },
            None,
            Fault::Changed(PROJECT_JSON.into()),
        ),
        (
            |name, b| (name == ENTRY || name == PROJECT_JSON).then_some(b),
            None,
            Fault::Removed("media/0_take.wav".into()),
        ),
        (
            keep,
            Some("media/extra.wav"),
            Fault::Added("media/extra.wav".into()),
        ),
        (
            // The name is part of what is signed.
            |name, b| {
                Some(if name == ENTRY {
                    String::from_utf8(b).unwrap().replace("Ada", "Eve").into()
                } else {
                    b
                })
            },
            None,
            Fault::BadSignature,
        ),
    ];
    for (edit, extra, fault) in cases {
        std::fs::copy(&signed, &copy).unwrap();
        rewrite(&copy, edit, extra);
        assert_eq!(verify(&copy).unwrap(), Status::Broken(fault));
    }
    // Rewriting without a change keeps it valid: the signature is of the contents.
    std::fs::copy(&signed, &copy).unwrap();
    rewrite(&copy, keep, None);
    assert_eq!(verify(&copy).unwrap(), valid("Ada", 1000));
    std::fs::copy(&signed, &copy).unwrap();
    rewrite(
        &copy,
        |name, b| Some(if name == ENTRY { b"{}".to_vec() } else { b }),
        None,
    );
    assert_eq!(verify(&copy).unwrap(), Status::Broken(Fault::Unreadable));
}

#[test]
fn hexadecimal_is_exact() {
    assert_eq!(from_hex::<2>("0aFf"), Some([10, 255]));
    assert_eq!(from_hex::<2>("0af"), None);
    assert_eq!(from_hex::<2>("0agg"), None);
    assert_eq!(from_hex::<1>("é"), None);
}
