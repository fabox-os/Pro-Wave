//! The notes of a software-instrument (green) Apple Loop: a Standard MIDI File kept inside the
//! audio file. A CAF file holds it in its `midi` chunk, as Apple's Core Audio Format
//! specification says. AIFF has no such chunk, and where Apple puts the data there is not
//! documented, so any chunk whose content starts as a MIDI file does is taken, and so are
//! bytes after the end of the `FORM` container. Files are untrusted: sizes are checked and
//! capped, and the MIDI itself is read by the hardened parser of `prowave_midi`.
use std::io::{Read, Seek, SeekFrom};

/// The most MIDI data read out of a loop.
const MAX_MIDI: u64 = 4 << 20;
/// Chunks looked at before giving up on a file.
const MAX_CHUNKS: usize = 128;
/// The first bytes of a Standard MIDI File.
const SMF: &[u8; 4] = b"MThd";

/// Whether the bytes at `at` start a MIDI file, with room for its header.
fn is_smf<R: Read + Seek>(r: &mut R, at: u64, len: u64) -> bool {
    let mut head = [0u8; 4];
    len >= 14
        && r.seek(SeekFrom::Start(at)).is_ok()
        && r.read_exact(&mut head).is_ok()
        && &head == SMF
}

/// Where the MIDI data of a CAF or AIFF file is (offset and length), if it has any.
pub fn locate<R: Read + Seek>(r: &mut R) -> Option<(u64, u64)> {
    let len = r.seek(SeekFrom::End(0)).ok()?;
    r.seek(SeekFrom::Start(0)).ok()?;
    let mut head = [0u8; 8];
    r.read_exact(&mut head).ok()?;
    match &head[..4] {
        b"caff" => in_caf(r, len),
        b"FORM" => {
            let size = u64::from(u32::from_be_bytes(head[4..8].try_into().ok()?));
            in_aiff(r, len, size)
        }
        _ => None,
    }
}

fn in_caf<R: Read + Seek>(r: &mut R, len: u64) -> Option<(u64, u64)> {
    let mut pos = 8u64;
    for _ in 0..MAX_CHUNKS {
        if pos.checked_add(12)? > len {
            break;
        }
        r.seek(SeekFrom::Start(pos)).ok()?;
        let mut h = [0u8; 12];
        r.read_exact(&mut h).ok()?;
        let raw = i64::from_be_bytes(h[4..12].try_into().ok()?);
        let body = pos + 12;
        // A size of -1 means the chunk runs to the end of the file.
        let size = if raw == -1 {
            len - body
        } else {
            u64::try_from(raw).ok()?
        };
        let end = body.checked_add(size)?;
        if end > len {
            break;
        }
        if &h[..4] == b"midi" && is_smf(r, body, size) {
            return Some((body, size.min(MAX_MIDI)));
        }
        pos = end;
    }
    None
}

fn in_aiff<R: Read + Seek>(r: &mut R, len: u64, form_size: u64) -> Option<(u64, u64)> {
    let form_end = form_size.checked_add(8)?.min(len);
    let mut pos = 12u64;
    for _ in 0..MAX_CHUNKS {
        if pos.checked_add(8)? > form_end {
            break;
        }
        r.seek(SeekFrom::Start(pos)).ok()?;
        let mut h = [0u8; 8];
        r.read_exact(&mut h).ok()?;
        let size = u64::from(u32::from_be_bytes(h[4..8].try_into().ok()?));
        let body = pos + 8;
        let end = body.checked_add(size)?;
        if end > len {
            break;
        }
        // The audio is never searched.
        if &h[..4] != b"SSND" && is_smf(r, body, size) {
            return Some((body, size.min(MAX_MIDI)));
        }
        pos = end.checked_add(size & 1)?;
    }
    // Data appended after the container.
    let tail = form_end.checked_add(form_size & 1)?;
    let size = len.checked_sub(tail)?;
    is_smf(r, tail, size).then_some((tail, size.min(MAX_MIDI)))
}

/// The bytes of the MIDI file inside the CAF or AIFF stream.
pub fn read<R: Read + Seek>(r: &mut R) -> Option<Vec<u8>> {
    let (at, len) = locate(r)?;
    r.seek(SeekFrom::Start(at)).ok()?;
    let mut bytes = vec![0u8; usize::try_from(len).ok()?];
    r.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn smf() -> Vec<u8> {
        let mut v = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk\0\0\0\x0d".to_vec();
        v.extend([0, 0x90, 60, 100, 0x83, 0x60, 0x80, 60, 0, 0, 0xff, 0x2f, 0]);
        v
    }

    fn caf(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = b"caff\0\x01\0\0".to_vec();
        v.extend(b"data");
        v.extend(6i64.to_be_bytes());
        v.extend([0u8; 6]);
        v.extend(kind);
        v.extend((body.len() as i64).to_be_bytes());
        v.extend(body);
        v
    }

    fn aiff(chunks: &[(&[u8; 4], &[u8])], after: &[u8]) -> Vec<u8> {
        let mut body = b"AIFF".to_vec();
        for (id, data) in chunks {
            body.extend(*id);
            body.extend((data.len() as u32).to_be_bytes());
            body.extend(*data);
            if data.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut v = b"FORM".to_vec();
        v.extend((body.len() as u32).to_be_bytes());
        v.extend(body);
        v.extend(after);
        v
    }

    fn found(bytes: Vec<u8>) -> Option<Vec<u8>> {
        read(&mut Cursor::new(bytes))
    }

    #[test]
    fn the_midi_of_a_caf_or_aiff_loop_is_found() {
        assert_eq!(found(caf(b"midi", &smf())), Some(smf()));
        // In an AIFF file, in a chunk of any name or after the container.
        assert_eq!(
            found(aiff(&[(b"COMM", &[0; 18]), (b"APPL", &smf())], &[])),
            Some(smf())
        );
        assert_eq!(found(aiff(&[(b"COMM", &[0; 18])], &smf())), Some(smf()));
        // The parser of prowave_midi reads what is found.
        let midi = prowave_midi::smf::parse(&found(caf(b"midi", &smf())).unwrap()).unwrap();
        assert_eq!(midi.tracks[0].notes.len(), 1);
    }

    #[test]
    fn files_without_midi_and_damaged_files_give_nothing_and_never_panic() {
        assert_eq!(found(caf(b"info", &smf())), None, "not the midi chunk");
        assert_eq!(found(caf(b"midi", b"RIFF, not a MIDI file")), None);
        assert_eq!(
            found(aiff(&[(b"SSND", &smf())], &[])),
            None,
            "audio is not searched"
        );
        assert_eq!(found(Vec::new()), None);
        assert_eq!(found(vec![0xff; 100]), None);
        for whole in [caf(b"midi", &smf()), aiff(&[(b"APPL", &smf())], &smf())] {
            for n in 0..whole.len() {
                let _ = found(whole[..n].to_vec());
            }
            for i in 0..whole.len() {
                let mut bad = whole.clone();
                bad[i] ^= 0xff;
                let _ = found(bad);
            }
        }
        // A chunk that claims more than the file holds, and a negative size.
        for size in [i64::MAX, -5] {
            let mut bad = caf(b"midi", &smf());
            let at = 8 + 12 + 6 + 4;
            bad[at..at + 8].copy_from_slice(&size.to_be_bytes());
            assert_eq!(found(bad), None);
        }
    }
}
