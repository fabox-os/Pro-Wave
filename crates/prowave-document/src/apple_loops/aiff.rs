//! The AIFF form of an Apple Loop: a `basc` chunk with the beat count, root note, scale, time
//! signature and loop type (the layout libsndfile reads), and a `cate` chunk whose texts name
//! the instrument, genre and descriptors. The tempo is the beat count over the duration of the
//! `COMM` chunk. The layout of `cate` is not documented, so its texts are recognised by name.
use super::{LoopTags, TEMPO_RANGE};
use std::io::{Read, Seek, SeekFrom};

/// The most of a metadata chunk that is read.
const MAX_CHUNK_READ: u64 = 4096;
const MAX_CHUNKS: usize = 64;
/// Texts taken from a `cate` chunk.
const MAX_TEXTS: usize = 32;
const NOTES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const GENRES: [&str; 11] = [
    "Rock/Blues",
    "Electronic",
    "Jazz",
    "Urban",
    "World",
    "Country",
    "Orchestral",
    "Cinematic",
    "Experimental",
    "New Age",
    "Other Genre",
];
const CATEGORIES: [&str; 17] = [
    "Bass",
    "Drums",
    "Drum Kit",
    "Percussion",
    "Guitars",
    "Keyboards",
    "Strings",
    "Woodwind",
    "Horn",
    "Brass",
    "Vocals",
    "Mallets",
    "Texture",
    "FX",
    "Mixed",
    "Other Inst",
    "Jingles",
];

struct Basc {
    beats: u32,
    root: u16,
    scale: u16,
    numerator: u16,
    denominator: u16,
    one_shot: bool,
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The 80-bit extended number AIFF writes its sample rate in.
fn extended(b: &[u8]) -> Option<f64> {
    let exponent = i32::from(be16(b, 0)? & 0x7fff);
    let mantissa = u64::from_be_bytes(b.get(2..10)?.try_into().ok()?);
    let value = mantissa as f64 * 2f64.powi(exponent - 16383 - 63);
    value.is_finite().then_some(value)
}

fn parse_basc(b: &[u8]) -> Option<Basc> {
    Some(Basc {
        beats: be32(b, 4)?,
        root: be16(b, 8)?,
        scale: be16(b, 10)?,
        numerator: be16(b, 12)?,
        denominator: be16(b, 14)?,
        one_shot: be16(b, 16)? == 1,
    })
}

/// The duration in seconds of the `COMM` chunk, for uncompressed audio.
fn parse_comm(b: &[u8], compressed_form: bool) -> Option<f64> {
    if compressed_form {
        let kind = b.get(18..22)?;
        let pcm = [b"NONE", b"sowt", b"fl32", b"FL32", b"fl64"];
        if !pcm.iter().any(|k| kind == k.as_slice()) {
            return None;
        }
    }
    let frames = f64::from(be32(b, 2)?);
    let rate = extended(b.get(8..18)?)?;
    (rate >= 1.0 && frames > 0.0).then(|| frames / rate)
}

/// The printable texts of a chunk, separated by the bytes that are not.
fn texts(b: &[u8]) -> Vec<String> {
    b.split(|&c| !(0x20..0x7f).contains(&c))
        .filter_map(|run| {
            let text = std::str::from_utf8(run).ok()?.trim();
            (text.len() >= 2 && text.chars().any(|c| c.is_ascii_alphabetic()))
                .then(|| text.to_string())
        })
        .take(MAX_TEXTS)
        .collect()
}

fn categorise(tags: &mut LoopTags, chunk: &[u8]) {
    let known = |list: &[&str], text: &str| list.iter().any(|k| k.eq_ignore_ascii_case(text));
    for text in texts(chunk) {
        if tags.genre.is_empty() && known(&GENRES, &text) {
            tags.genre = text;
        } else if tags.category.is_empty() && known(&CATEGORIES, &text) {
            tags.category = text;
        } else if tags.subcategory.is_empty() && !tags.category.is_empty() {
            tags.subcategory = text;
        } else if !tags.descriptors.contains(&text) {
            tags.descriptors.push(text);
        }
    }
}

/// The Apple Loop tags of an AIFF stream: `None` if it is not AIFF, has no `basc` or `cate`
/// chunk, or is too damaged to read. Never panics, whatever the bytes.
pub fn read_tags<R: Read + Seek>(r: &mut R) -> Option<LoopTags> {
    let len = r.seek(SeekFrom::End(0)).ok()?;
    r.seek(SeekFrom::Start(0)).ok()?;
    let mut head = [0u8; 12];
    r.read_exact(&mut head).ok()?;
    let compressed_form = match &head[8..12] {
        b"AIFF" => false,
        b"AIFC" => true,
        _ => return None,
    };
    if &head[..4] != b"FORM" {
        return None;
    }
    let mut pos = 12u64;
    let (mut basc, mut cate, mut seconds) = (None, None, None);
    for _ in 0..MAX_CHUNKS {
        if pos.checked_add(8)? > len {
            break;
        }
        r.seek(SeekFrom::Start(pos)).ok()?;
        let mut h = [0u8; 8];
        r.read_exact(&mut h).ok()?;
        let size = u64::from(be32(&h, 4)?);
        let end = pos.checked_add(8)?.checked_add(size)?;
        if end > len {
            break;
        }
        if matches!(&h[..4], b"basc" | b"cate" | b"COMM") {
            let mut body = vec![0u8; size.min(MAX_CHUNK_READ) as usize];
            r.read_exact(&mut body).ok()?;
            match &h[..4] {
                b"basc" => basc = parse_basc(&body),
                b"cate" => cate = Some(body),
                _ => seconds = parse_comm(&body, compressed_form),
            }
        }
        // Chunks start on even offsets.
        pos = end.checked_add(size & 1)?;
    }
    if basc.is_none() && cate.is_none() {
        return None;
    }
    let mut tags = LoopTags::default();
    if let Some(cate) = cate {
        categorise(&mut tags, &cate);
    }
    if let Some(b) = basc {
        if (1..128).contains(&b.root) {
            tags.key = NOTES[usize::from(b.root % 12)].to_string();
            tags.key_type = match b.scale {
                1 => "minor",
                2 => "major",
                3 => "neither",
                4 => "both",
                _ => "",
            }
            .to_string();
        }
        let denominator = if b.denominator.is_power_of_two() && b.denominator <= 32 {
            b.denominator
        } else {
            4
        };
        if (1..=32).contains(&b.numerator) {
            tags.time_signature = format!("{}/{denominator}", b.numerator);
        }
        if !b.one_shot && b.beats > 0 {
            tags.beats = Some(b.beats);
            tags.tempo = seconds
                .map(|s| (f64::from(b.beats) * 4.0 / f64::from(denominator) * 60.0 / s) as f32)
                .filter(|t| TEMPO_RANGE.contains(t));
        }
    }
    Some(tags)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = kind.to_vec();
        v.extend_from_slice(&(body.len() as u32).to_be_bytes());
        v.extend_from_slice(body);
        if body.len() % 2 == 1 {
            v.push(0);
        }
        v
    }

    /// 44 100 Hz as an 80-bit extended number.
    const RATE: [u8; 10] = [0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0];

    fn comm(frames: u32) -> Vec<u8> {
        let mut b = 2u16.to_be_bytes().to_vec();
        b.extend_from_slice(&frames.to_be_bytes());
        b.extend_from_slice(&16u16.to_be_bytes());
        b.extend_from_slice(&RATE);
        b
    }

    fn basc(beats: u32, root: u16, scale: u16, kind: u16) -> Vec<u8> {
        let mut b = 1u32.to_be_bytes().to_vec();
        b.extend_from_slice(&beats.to_be_bytes());
        for v in [root, scale, 4, 4, kind] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        b.resize(84, 0);
        b
    }

    fn file(chunks: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = chunks.concat();
        let mut v = b"FORM".to_vec();
        v.extend_from_slice(&(body.len() as u32 + 4).to_be_bytes());
        v.extend_from_slice(b"AIFF");
        v.extend(body);
        v
    }

    fn read(bytes: Vec<u8>) -> Option<LoopTags> {
        read_tags(&mut Cursor::new(bytes))
    }

    #[test]
    fn the_extended_sample_rate_reads() {
        assert_eq!(extended(&RATE), Some(44_100.0));
    }

    #[test]
    fn a_loop_gives_its_key_tempo_and_names() {
        // Two bars of 4/4 in four seconds: 120 BPM. A3 minor.
        let cate = b"\0\0Bass\0\0Electric Bass\0Urban\0\0Grooving\0".to_vec();
        let tags = read(file(&[
            chunk(b"COMM", &comm(44_100 * 4)),
            chunk(b"basc", &basc(8, 57, 1, 0)),
            chunk(b"cate", &cate),
        ]))
        .unwrap();
        assert_eq!(tags.tempo, Some(120.0));
        assert_eq!(tags.key_text(), "Am");
        assert_eq!(tags.beats, Some(8));
        assert_eq!(tags.time_signature, "4/4");
        assert_eq!(tags.category, "Bass");
        assert_eq!(tags.subcategory, "Electric Bass");
        assert_eq!(tags.genre, "Urban");
        assert_eq!(tags.descriptors, ["Grooving"]);
    }

    #[test]
    fn a_one_shot_has_no_tempo() {
        let tags = read(file(&[
            chunk(b"COMM", &comm(44_100)),
            chunk(b"basc", &basc(4, 0, 3, 1)),
        ]))
        .unwrap();
        assert_eq!((tags.tempo, tags.beats), (None, None));
        assert_eq!(tags.key, "");
    }

    #[test]
    fn plain_and_damaged_files_have_no_tags_and_never_panic() {
        assert_eq!(read(file(&[chunk(b"COMM", &comm(10))])), None);
        assert_eq!(read(b"FORM".to_vec()), None);
        let whole = file(&[
            chunk(b"COMM", &comm(44_100)),
            chunk(b"basc", &basc(8, 57, 1, 0)),
            chunk(b"cate", b"Bass\0"),
        ]);
        for end in 0..whole.len() {
            let _ = read(whole[..end].to_vec());
        }
        for at in 0..whole.len() {
            let mut bad = whole.clone();
            bad[at] = 0xff;
            let _ = read(bad);
        }
    }
}
