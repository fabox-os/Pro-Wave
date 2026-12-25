//! MIDI 2.0 Clip Files (`.midi2`): "SMF2CLIP", then Universal MIDI Packets, each timed by a
//! Delta Clockstamp. Notes carry 16-bit velocities and controllers 32-bit values; tempo,
//! signatures, clip names and lyrics are Flex Data messages.
//!
//! A clip file holds one clip: here each track of a [`MidiFile`] goes to a UMP group of its
//! own (the first 16 tracks), and reading splits by group and channel.

mod read;
mod write;

pub use read::parse;
pub use write::write;

/// The first eight bytes of a clip file.
pub const HEADER: &[u8; 8] = b"SMF2CLIP";

/// Flex Data status banks and statuses.
const BANK_SETUP: u8 = 0;
const BANK_METADATA: u8 = 1;
const BANK_PERFORMANCE: u8 = 2;
const SET_TEMPO: u8 = 0;
const SET_TIME_SIGNATURE: u8 = 1;
const SET_KEY_SIGNATURE: u8 = 5;
const CLIP_NAME: u8 = 3;
const LYRICS: u8 = 1;
/// The Note On attribute type "manufacturer specific": an Articulation ID here.
const ARTICULATION_ATTRIBUTE: u8 = 1;
/// The letters (A = 1 ... G = 7) of the major tonics of the keys with -7 to 7 sharps.
const MAJOR_TONICS: [u8; 15] = [3, 7, 4, 1, 5, 2, 6, 3, 7, 4, 1, 5, 2, 6, 3];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{FileControl, FileNote, FileTrack, KeySig, MidiFile};
    use crate::kind::{CHANNEL_PRESSURE, PITCH_BEND, POLY_PRESSURE, PROGRAM_CHANGE, SYSEX_BYTE};

    fn song() -> MidiFile {
        let c = |tick, num, val, chan| FileControl {
            tick,
            num,
            val,
            chan,
        };
        let n = |start, pitch, chan, art| FileNote {
            start,
            len: 960,
            pitch,
            vel: 101,
            chan,
            art,
        };
        let mut controls = vec![
            c(0, 1, 40, 0),
            c(10, PITCH_BEND, 16000, 0),
            c(20, CHANNEL_PRESSURE, 30, 0),
            c(30, POLY_PRESSURE, (60 << 8) | 5, 0),
            c(40, PROGRAM_CHANGE, 9, 0),
        ];
        controls.extend([0xf0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0xf7].map(|b| c(50, SYSEX_BYTE, b, 0)));
        MidiFile {
            ppq: 960,
            tempos: vec![(0, 93.5)],
            signatures: vec![(0, 6, 8)],
            keys: vec![KeySig {
                tick: 0,
                sharps: 1,
                minor: true,
            }],
            tracks: vec![
                FileTrack {
                    name: "A long clip name, past twelve bytes".into(),
                    notes: vec![n(0, 60, 0, 12), n(2_000_000, 62, 0, 0)],
                    controls,
                    program: Some(4),
                    lyrics: vec![(0, "Hallelujah and more".into())],
                    ..FileTrack::default()
                },
                FileTrack {
                    name: "MPE".into(),
                    notes: vec![n(0, 40, 1, 0), n(0, 43, 2, 0)],
                    controls: vec![c(5, PITCH_BEND, 9000, 2)],
                    mpe: true,
                    own_channels: true,
                    ..FileTrack::default()
                },
            ],
            ..MidiFile::default()
        }
    }

    #[test]
    fn a_clip_file_keeps_what_the_song_holds() {
        let file = song();
        let bytes = write(&file);
        assert!(bytes.starts_with(HEADER));
        let got = parse(&bytes).expect("our own file");
        assert_eq!(got.ppq, 960);
        assert_eq!(got.signatures, file.signatures);
        assert_eq!(got.keys, file.keys);
        assert!((got.tempos[0].1 - 93.5).abs() < 0.001, "{:?}", got.tempos);
        assert_eq!(got.tracks.len(), 2);
        assert_eq!(got.tracks[0], file.tracks[0]);
        let mpe = &got.tracks[1];
        assert!(mpe.mpe);
        assert_eq!(mpe.notes, file.tracks[1].notes);
        assert!(mpe.controls.contains(&file.tracks[1].controls[0]));
    }

    #[test]
    fn damaged_clip_files_never_panic() {
        assert!(parse(b"SMF2CLIP").is_ok_and(|f| f.tracks.is_empty()));
        assert!(parse(b"SMF2CLI").is_err());
        assert!(parse(b"MThd\0\0\0\x06").is_err());
        let bytes = write(&song());
        for cut in (8..bytes.len()).step_by(3) {
            let _ = parse(&bytes[..cut]);
        }
        for i in (8..bytes.len()).step_by(5) {
            for b in [0u8, 0x3f, 0x4f, 0xd0, 0xff] {
                let mut bad = bytes.clone();
                bad[i] = b;
                let _ = parse(&bad);
            }
        }
    }
}
