//! Signed project files: a `signature.json` entry in the `.prowave` archive holds an Ed25519
//! signature (RFC 8032) over the SHA-256 digest of every other entry.
//!
//! A valid signature says that the file has not changed since someone holding the private key
//! signed it. It does not say who that is: the signer's name is what they typed, so a key is
//! recognised by comparing its [`fingerprint`] with its owner.
use crate::{ProjectError, MAX_JSON_BYTES, MAX_MEDIA_BYTES};
use ring::digest::{Context, SHA256};
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// The archive entry that holds the signature.
pub const ENTRY: &str = "signature.json";
const ALGORITHM: &str = "Ed25519";
/// Version of the signature entry and of the message signed.
const VERSION: u32 = 1;
const DOMAIN: &[u8] = b"prowave project signature 1";
const MAX_ENTRY_BYTES: u64 = 8 << 20;
const MAX_FILES: usize = 65_535;
/// The longest signer name kept.
pub const MAX_SIGNER_CHARS: usize = 100;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
struct FileDigest {
    path: String,
    size: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize, Debug)]
struct SignatureDoc {
    version: u32,
    algorithm: String,
    signer: String,
    public_key: String,
    /// Seconds since 1970 (UTC), by the signer's clock.
    signed_at: u64,
    files: Vec<FileDigest>,
    signature: String,
}

/// The private key a user signs with.
pub struct Identity {
    pair: Ed25519KeyPair,
}

impl Identity {
    /// The identity of a 32-byte secret seed (RFC 8032's private key).
    pub fn from_seed(seed: &[u8; 32]) -> Option<Self> {
        Ed25519KeyPair::from_seed_unchecked(seed)
            .ok()
            .map(|pair| Self { pair })
    }

    pub fn public_key(&self) -> [u8; 32] {
        let mut out = [0; 32];
        out.copy_from_slice(self.pair.public_key().as_ref());
        out
    }
}

/// Thirty-two new secret bytes from the system's random numbers.
pub fn new_seed() -> Option<[u8; 32]> {
    let mut seed = [0; 32];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut seed).ok()?;
    Some(seed)
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Exactly `N` bytes written in hexadecimal.
pub fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.as_bytes();
    if text.len() != 2 * N {
        return None;
    }
    let digit = |c: u8| (c as char).to_digit(16);
    let mut out = [0; N];
    for (byte, pair) in out.iter_mut().zip(text.chunks(2)) {
        *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
    }
    Some(out)
}

/// A public key as people compare it: the first 16 bytes of its SHA-256 digest, in groups.
pub fn fingerprint(public_key: &[u8; 32]) -> String {
    let digest = ring::digest::digest(&SHA256, public_key);
    let hex = to_hex(&digest.as_ref()[..16]);
    let groups: Vec<&str> = (0..hex.len()).step_by(4).map(|i| &hex[i..i + 4]).collect();
    groups.join(" ")
}

/// Why a signed file does not check out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// The signature entry cannot be read.
    Unreadable,
    /// The signature is not the key's signature of what the entry lists.
    BadSignature,
    /// This file is not what was signed.
    Changed(String),
    /// This file was added after signing.
    Added(String),
    /// This file was removed after signing.
    Removed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Unsigned,
    Valid {
        signer: String,
        public_key: [u8; 32],
        signed_at: u64,
    },
    Broken(Fault),
}

fn message(signer: &str, public_key: &str, signed_at: u64, files: &[FileDigest]) -> Vec<u8> {
    // Every field carries its length, so no two documents give the same bytes.
    fn field(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    let mut out = Vec::new();
    field(&mut out, DOMAIN);
    field(&mut out, signer.as_bytes());
    field(&mut out, public_key.as_bytes());
    out.extend_from_slice(&signed_at.to_le_bytes());
    out.extend_from_slice(&(files.len() as u64).to_le_bytes());
    for f in files {
        field(&mut out, f.path.as_bytes());
        out.extend_from_slice(&f.size.to_le_bytes());
        field(&mut out, f.sha256.as_bytes());
    }
    out
}

/// The digest of every entry but the signature, in the order of their names.
fn digests(zip: &mut ZipArchive<File>) -> Result<Vec<FileDigest>, ProjectError> {
    if zip.len() > MAX_FILES {
        return Err(ProjectError::TooLarge(MAX_FILES as u64));
    }
    let limit = MAX_JSON_BYTES + MAX_MEDIA_BYTES;
    let mut budget = limit;
    let mut block = vec![0; 1 << 16];
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let path = entry.name()?.into_owned();
        if path == ENTRY {
            continue;
        }
        let mut hash = Context::new(&SHA256);
        let mut size = 0u64;
        loop {
            let n = entry.read(&mut block)?;
            if n == 0 {
                break;
            }
            budget = budget
                .checked_sub(n as u64)
                .ok_or(ProjectError::TooLarge(limit))?;
            hash.update(&block[..n]);
            size += n as u64;
        }
        out.push(FileDigest {
            path,
            size,
            sha256: to_hex(hash.finish().as_ref()),
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// Signs the project file at `path` as `signer`, replacing any signature it has. The file is
/// written next to it and renamed, so that a failure leaves it as it was.
pub fn sign(
    path: &Path,
    identity: &Identity,
    signer: &str,
    signed_at: u64,
) -> Result<(), ProjectError> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    let signer: String = signer.chars().take(MAX_SIGNER_CHARS).collect();
    let public_key = to_hex(&identity.public_key());
    let files = digests(&mut zip)?;
    let signature = identity
        .pair
        .sign(&message(&signer, &public_key, signed_at, &files));
    let doc = SignatureDoc {
        version: VERSION,
        algorithm: ALGORITHM.into(),
        signer,
        public_key,
        signed_at,
        files,
        signature: to_hex(signature.as_ref()),
    };
    let json = serde_json::to_vec_pretty(&doc).map_err(|e| ProjectError::Json(e.to_string()))?;

    let tmp = path.with_extension("signing.tmp");
    let written = (|| {
        let mut out = ZipWriter::new(File::create(&tmp)?);
        for i in 0..zip.len() {
            // Copied as stored: the entries are not compressed again.
            let entry = zip.by_index_raw(i)?;
            if entry.name()? != ENTRY {
                out.raw_copy_file(entry)?;
            }
        }
        // Stored, so that the signer can be read with any tool.
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        out.start_file(ENTRY, stored)?;
        out.write_all(&json)?;
        out.finish()?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// Checks the signature of the project file at `path`. An error means the file cannot be read
/// as an archive at all.
pub fn verify(path: &Path) -> Result<Status, ProjectError> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    let mut json = Vec::new();
    let read = match zip.by_name(ENTRY) {
        Ok(entry) => entry.take(MAX_ENTRY_BYTES + 1).read_to_end(&mut json),
        Err(zip::result::ZipError::FileNotFound) => return Ok(Status::Unsigned),
        Err(e) => return Err(e.into()),
    };
    // A signed file with a part that cannot be read does not check out.
    let status = read
        .map_err(ProjectError::from)
        .and_then(|_| check(&json, &mut zip));
    Ok(status.unwrap_or(Status::Broken(Fault::Unreadable)))
}

fn check(json: &[u8], zip: &mut ZipArchive<File>) -> Result<Status, ProjectError> {
    let broken = |fault| Ok(Status::Broken(fault));
    if json.len() as u64 > MAX_ENTRY_BYTES {
        return broken(Fault::Unreadable);
    }
    let Ok(doc) = serde_json::from_slice::<SignatureDoc>(json) else {
        return broken(Fault::Unreadable);
    };
    let keys = (
        from_hex::<32>(&doc.public_key),
        from_hex::<64>(&doc.signature),
    );
    let (Some(public_key), Some(signature)) = keys else {
        return broken(Fault::Unreadable);
    };
    if doc.version != VERSION
        || doc.algorithm != ALGORITHM
        || doc.signer.chars().count() > MAX_SIGNER_CHARS
    {
        return broken(Fault::Unreadable);
    }
    let signed = message(&doc.signer, &doc.public_key, doc.signed_at, &doc.files);
    if UnparsedPublicKey::new(&ED25519, public_key)
        .verify(&signed, &signature)
        .is_err()
    {
        return broken(Fault::BadSignature);
    }
    let found = digests(zip)?;
    for now in &found {
        match doc.files.iter().find(|f| f.path == now.path) {
            None => return broken(Fault::Added(now.path.clone())),
            Some(then) if then != now => return broken(Fault::Changed(now.path.clone())),
            Some(_) => {}
        }
    }
    if let Some(gone) = doc
        .files
        .iter()
        .find(|f| !found.iter().any(|now| now.path == f.path))
    {
        return broken(Fault::Removed(gone.path.clone()));
    }
    Ok(Status::Valid {
        signer: doc.signer,
        public_key,
        signed_at: doc.signed_at,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
