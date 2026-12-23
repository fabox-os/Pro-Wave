//! The loops Pro Wave comes with: drums, basses, chords and an arpeggio that it synthesizes
//! and writes as Apple Loops, so that the Loop Browser has something to show and match. The
//! pitched ones carry their notes: they are software-instrument (green) loops.
use crate::apple_loops::LOOP_UUID;
use std::path::Path;
use std::path::PathBuf;

const RATE: u32 = 44_100;
/// Sixteenth notes in a bar of 4/4.
const STEPS: usize = 16;

#[derive(Clone, Copy)]
enum Voice {
    Kick,
    Snare,
    Hat,
    Bass,
    Keys,
    Pluck,
}

/// (voice, step in sixteenths, length in steps, MIDI note).
type Note = (Voice, usize, usize, u8);

struct Loop {
    name: &'static str,
    bpm: f32,
    bars: u32,
    category: &'static str,
    subcategory: &'static str,
    genre: &'static str,
    /// Root note and scale; empty for drums.
    key: &'static str,
    key_type: &'static str,
    notes: fn() -> Vec<Note>,
}

fn beat_one() -> Vec<Note> {
    let mut out = Vec::new();
    for bar in [0, STEPS] {
        out.extend([0, 7, 10].map(|s| (Voice::Kick, bar + s, 2, 36)));
        out.extend([4, 12].map(|s| (Voice::Snare, bar + s, 2, 38)));
        out.extend((0..STEPS).step_by(2).map(|s| (Voice::Hat, bar + s, 1, 42)));
    }
    out
}

fn beat_two() -> Vec<Note> {
    let mut out: Vec<_> = (0..4).map(|b| (Voice::Kick, b * 4, 2, 36)).collect();
    out.extend([4, 12].map(|s| (Voice::Snare, s, 2, 38)));
    out.extend([2, 6, 10, 14, 15].map(|s| (Voice::Hat, s, 1, 42)));
    out
}

fn bass_one() -> Vec<Note> {
    [(0, 3, 33), (3, 3, 33), (6, 2, 40), (8, 4, 36), (12, 4, 38)]
        .iter()
        .flat_map(|&(s, l, n)| [(Voice::Bass, s, l, n), (Voice::Bass, STEPS + s, l, n)])
        .collect()
}

fn bass_two() -> Vec<Note> {
    [36, 36, 48, 36, 41, 41, 43, 47]
        .iter()
        .enumerate()
        .map(|(i, &n)| (Voice::Bass, i * 2, 2, n))
        .collect()
}

fn chords_one() -> Vec<Note> {
    let chords: [[u8; 3]; 4] = [[60, 64, 67], [59, 62, 67], [57, 60, 64], [57, 60, 65]];
    chords
        .iter()
        .enumerate()
        .flat_map(|(i, notes)| notes.map(|n| (Voice::Keys, i * STEPS / 2, STEPS / 2, n)))
        .collect()
}

fn arp_one() -> Vec<Note> {
    [
        69, 72, 76, 81, 76, 72, 69, 72, 67, 71, 74, 79, 74, 71, 67, 71,
    ]
    .iter()
    .enumerate()
    .map(|(i, &n)| (Voice::Pluck, i, 1, n))
    .collect()
}

const LOOPS: [Loop; 6] = [
    Loop {
        name: "Wave Beat 01",
        bpm: 100.0,
        bars: 2,
        category: "Drums",
        subcategory: "Electronic Beats",
        genre: "Urban",
        key: "",
        key_type: "",
        notes: beat_one,
    },
    Loop {
        name: "Wave Beat 02",
        bpm: 125.0,
        bars: 1,
        category: "Drums",
        subcategory: "Electronic Beats",
        genre: "Electronic",
        key: "",
        key_type: "",
        notes: beat_two,
    },
    Loop {
        name: "Wave Bass 01",
        bpm: 100.0,
        bars: 2,
        category: "Bass",
        subcategory: "Synth Bass",
        genre: "Urban",
        key: "A",
        key_type: "minor",
        notes: bass_one,
    },
    Loop {
        name: "Wave Bass 02",
        bpm: 120.0,
        bars: 1,
        category: "Bass",
        subcategory: "Synth Bass",
        genre: "Electronic",
        key: "C",
        key_type: "major",
        notes: bass_two,
    },
    Loop {
        name: "Wave Chords 01",
        bpm: 90.0,
        bars: 2,
        category: "Keyboards",
        subcategory: "Elec Piano",
        genre: "Other Genre",
        key: "C",
        key_type: "major",
        notes: chords_one,
    },
    Loop {
        name: "Wave Arp 01",
        bpm: 120.0,
        bars: 1,
        category: "Keyboards",
        subcategory: "Synths",
        genre: "Electronic",
        key: "A",
        key_type: "minor",
        notes: arp_one,
    },
];

/// White noise from a fixed seed, so that the loops are the same every time.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Adds one note into the mono `out`, starting at frame `at`, `frames` long.
fn play(out: &mut [f32], voice: Voice, at: usize, frames: usize, note: u8) {
    let rate = RATE as f32;
    let hz = 440.0 * 2f32.powf((f32::from(note) - 69.0) / 12.0);
    let mut noise = Noise(0x9e37_79b9 ^ at as u32);
    let mut phase = 0.0f32;
    let mut last = 0.0f32;
    // Drums ring past their step; pitched notes stop with a short release.
    let length = match voice {
        Voice::Kick => (0.3 * rate) as usize,
        Voice::Snare => (0.2 * rate) as usize,
        Voice::Hat => (0.05 * rate) as usize,
        _ => frames,
    };
    for i in 0..length {
        let Some(slot) = out.get_mut(at + i) else {
            break;
        };
        let t = i as f32 / rate;
        let release = ((length - i) as f32 / (0.01 * rate)).min(1.0);
        let attack = (i as f32 / (0.003 * rate)).min(1.0);
        let sample = match voice {
            Voice::Kick => {
                phase += (45.0 + 110.0 * (-t * 30.0).exp()) / rate;
                (std::f32::consts::TAU * phase).sin() * (-t * 9.0).exp() * 0.8
            }
            Voice::Snare => {
                phase += 190.0 / rate;
                let tone = (std::f32::consts::TAU * phase).sin() * 0.4;
                (noise.next() * 0.5 + tone) * (-t * 22.0).exp() * 0.6
            }
            Voice::Hat => {
                let n = noise.next();
                let bright = n - last;
                last = n;
                bright * (-t * 90.0).exp() * 0.22
            }
            Voice::Bass => {
                phase += hz / rate;
                let saw = 2.0 * phase.fract() - 1.0;
                let body = (std::f32::consts::TAU * phase).sin();
                (body * 0.6 + saw * 0.25 * (-t * 8.0).exp()) * (-t * 2.0).exp() * 0.6
            }
            Voice::Keys => {
                phase += hz / rate;
                let turn = std::f32::consts::TAU * phase;
                let bell = (turn + (turn * 2.0).sin() * (-t * 4.0).exp()).sin();
                bell * (-t * 1.2).exp() * 0.18
            }
            Voice::Pluck => {
                phase += hz / rate;
                let square = if phase.fract() < 0.3 { 1.0 } else { -1.0 };
                last += (square - last) * 0.25;
                last * (-t * 12.0).exp() * 0.28
            }
        };
        *slot += sample * attack * release;
    }
}

/// The mono sound of a loop, exactly its bars long.
fn sound(l: &Loop) -> Vec<f32> {
    let step = f64::from(RATE) * 60.0 / f64::from(l.bpm) / 4.0;
    let frames = (step * (STEPS as f64) * f64::from(l.bars)).round() as usize;
    let mut out = vec![0.0f32; frames];
    for (voice, at, len, note) in (l.notes)() {
        let start = (step * at as f64) as usize;
        play(&mut out, voice, start, (step * len as f64) as usize, note);
    }
    out
}

fn chunk(file: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    file.extend_from_slice(kind);
    file.extend_from_slice(&(body.len() as i64).to_be_bytes());
    file.extend_from_slice(body);
}

/// Ticks of a sixteenth note in the MIDI of a loop (480 to the quarter note).
const STEP_TICKS: usize = 120;

/// A MIDI variable-length quantity.
fn quantity(out: &mut Vec<u8>, value: usize) {
    let bytes = [value >> 21, value >> 14, value >> 7, value];
    let from = bytes.iter().position(|&b| b & 0x7f != 0).unwrap_or(3);
    for (i, &b) in bytes.iter().enumerate().skip(from) {
        out.push((b & 0x7f) as u8 | if i < 3 { 0x80 } else { 0 });
    }
}

/// The notes of a loop as a Standard MIDI File of one track.
fn midi(l: &Loop) -> Vec<u8> {
    let mut events: Vec<(usize, u8, u8)> = Vec::new();
    for (_, at, len, note) in (l.notes)() {
        events.push((at * STEP_TICKS, 0x90, note));
        events.push(((at + len) * STEP_TICKS, 0x80, note));
    }
    // Note-offs before note-ons at the same time.
    events.sort_unstable();
    let mut track = Vec::new();
    let mut last = 0;
    for (tick, status, note) in events {
        quantity(&mut track, tick - last);
        last = tick;
        track.extend_from_slice(&[status, note, if status == 0x90 { 100 } else { 0 }]);
    }
    track.extend_from_slice(&[0, 0xff, 0x2f, 0]);
    // Header: 6 bytes, format 0, one track, 480 ticks to the quarter note.
    let mut file = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    file.extend_from_slice(&(track.len() as u32).to_be_bytes());
    file.extend_from_slice(&track);
    file
}

/// An Apple Loop: a 16-bit mono CAF file with the metadata chunk, and the notes of a
/// pitched loop.
fn caf(l: &Loop) -> Vec<u8> {
    let mut desc = f64::from(RATE).to_be_bytes().to_vec();
    desc.extend_from_slice(b"lpcm");
    // Flags 2: little-endian integers; 2 bytes and 1 frame a packet, 1 channel, 16 bits.
    for v in [2u32, 2, 1, 1, 16] {
        desc.extend_from_slice(&v.to_be_bytes());
    }
    let mut data = 0u32.to_be_bytes().to_vec();
    for s in sound(l) {
        data.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    let beats = (l.bars * 4).to_string();
    let pairs = [
        ("category", l.category),
        ("subcategory", l.subcategory),
        ("genre", l.genre),
        ("beat count", beats.as_str()),
        ("time signature", "4/4"),
        ("key signature", l.key),
        ("key type", l.key_type),
    ];
    let present: Vec<_> = pairs.iter().filter(|(_, v)| !v.is_empty()).collect();
    let mut tags = LOOP_UUID.to_vec();
    tags.extend_from_slice(&(present.len() as u32).to_be_bytes());
    for (key, value) in present {
        for text in [key, value] {
            tags.extend_from_slice(text.as_bytes());
            tags.push(0);
        }
    }
    let mut file = b"caff\0\x01\0\0".to_vec();
    chunk(&mut file, b"desc", &desc);
    chunk(&mut file, b"data", &data);
    chunk(&mut file, b"uuid", &tags);
    if !l.key.is_empty() {
        chunk(&mut file, b"midi", &midi(l));
    }
    file
}

/// Writes the loops that are not there yet into `folder` and returns it.
pub fn write_all(folder: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    for l in &LOOPS {
        let path = folder.join(format!("{}.caf", l.name));
        if !path.exists() {
            std::fs::write(path, caf(l))?;
        }
    }
    Ok(folder.to_path_buf())
}

/// The folder of Pro Wave's own loops, written on first use.
pub fn ensure() -> Option<PathBuf> {
    let folder = crate::recent_files::config_dir()?.join("factory-loops-2");
    write_all(&folder)
        .map_err(|e| tracing::warn!("cannot write the factory loops: {e}"))
        .ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_loop_decodes_and_carries_its_tempo_and_key() {
        let dir = tempfile::tempdir().unwrap();
        write_all(dir.path()).unwrap();
        for l in &LOOPS {
            let path = dir.path().join(format!("{}.caf", l.name));
            let tags = crate::apple_loops::read_file(&path).unwrap();
            let tempo = tags.tempo.unwrap();
            assert!((tempo - l.bpm).abs() < 0.01, "{}: {tempo}", l.name);
            assert_eq!(
                (tags.key.as_str(), tags.category.as_str()),
                (l.key, l.category)
            );
            let audio = prowave_engine::AudioFile::open(&path).unwrap();
            let samples = audio.read_stereo().unwrap();
            let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!((0.2..1.0).contains(&peak), "{}: peak {peak}", l.name);
            assert_eq!(audio.frames as usize, sound(l).len(), "{}", l.name);
            assert_eq!(tags.midi, !l.key.is_empty(), "{}", l.name);
            if let Some(bytes) = crate::apple_loops::read_midi(&path) {
                let file = prowave_midi::smf::parse(&bytes).unwrap();
                let notes = super::super::notes::read(&file, &tags).unwrap();
                assert_eq!(notes.notes.len(), (l.notes)().len(), "{}", l.name);
                assert_eq!(notes.beats, f64::from(l.bars * 4));
            }
        }
    }
}
