use super::{parse, write};
use crate::file::{FileControl, FileNote, FileTrack, KeySig, MidiFile};
use crate::kind::{PITCH_BEND, POLY_PRESSURE, PROGRAM_CHANGE, SYSEX_BYTE};

fn note(start: u64, len: u64, pitch: u8, chan: u8, art: u8) -> FileNote {
    FileNote {
        start,
        len,
        pitch,
        vel: 90,
        chan,
        art,
    }
}

fn control(tick: u64, num: u8, val: u16, chan: u8) -> FileControl {
    FileControl {
        tick,
        num,
        val,
        chan,
    }
}

fn everything() -> MidiFile {
    let mut controls = vec![
        control(0, 1, 40, 2),
        control(0, 11, 100, 2),
        control(120, PITCH_BEND, 9000, 2),
        control(240, POLY_PRESSURE, (60 << 8) | 77, 2),
        control(960, PROGRAM_CHANGE, 5, 2),
    ];
    controls.extend([0xf0, 0x7d, 1, 0xf7].map(|b| control(960, SYSEX_BYTE, b, 0)));
    MidiFile {
        ppq: 480,
        tempos: vec![(0, 120.0)],
        signatures: vec![(0, 3, 4)],
        markers: vec![(480, "Verse".into())],
        keys: vec![
            KeySig {
                tick: 0,
                sharps: -3,
                minor: true,
            },
            KeySig {
                tick: 1440,
                sharps: 2,
                minor: false,
            },
        ],
        tracks: vec![FileTrack {
            name: "Voice".into(),
            channel: 2,
            notes: vec![note(0, 480, 60, 2, 7), note(480, 480, 62, 2, 0)],
            controls,
            program: Some(52),
            lyrics: vec![(0, "Hel".into()), (480, "lo".into())],
            ..FileTrack::default()
        }],
        ..MidiFile::default()
    }
}

#[test]
fn lyrics_keys_articulations_and_every_event_are_written_and_read_back() {
    let file = everything();
    let got = parse(&write(&file)).expect("our own file");
    assert_eq!(got, file);
}

#[test]
fn an_mpe_zone_keeps_its_channels_in_one_track() {
    let file = MidiFile {
        ppq: 480,
        tracks: vec![FileTrack {
            name: "Seaboard".into(),
            channel: 0,
            notes: vec![note(0, 960, 60, 1, 0), note(0, 960, 64, 2, 0)],
            controls: vec![
                control(100, PITCH_BEND, 8300, 1),
                control(100, 74, 90, 2),
                control(200, super::super::kind::CHANNEL_PRESSURE, 60, 2),
            ],
            mpe: true,
            own_channels: true,
            ..FileTrack::default()
        }],
        ..MidiFile::default()
    };
    let got = parse(&write(&file)).expect("our own file");
    assert_eq!(got.tracks.len(), 1, "not split by channel");
    let t = &got.tracks[0];
    assert!(t.mpe && t.own_channels);
    assert_eq!(t.notes, file.tracks[0].notes);
    // The configuration message is there, on the manager channel, with the rest.
    let rest: Vec<_> = t.controls.iter().filter(|c| c.chan != 0).copied().collect();
    assert_eq!(rest, file.tracks[0].controls);
    assert!(t
        .controls
        .iter()
        .any(|c| c.chan == 0 && c.num == 6 && c.val == 15));
}

#[test]
fn without_a_zone_channels_become_tracks() {
    let mut file = MidiFile {
        ppq: 96,
        tracks: vec![FileTrack {
            name: "Two".into(),
            notes: vec![note(0, 96, 60, 0, 0), note(0, 96, 40, 1, 0)],
            own_channels: true,
            ..FileTrack::default()
        }],
        ..MidiFile::default()
    };
    let got = parse(&write(&file)).expect("our own file");
    assert_eq!(
        got.tracks
            .iter()
            .map(|t| (t.channel, t.name.as_str()))
            .collect::<Vec<_>>(),
        [(0, "Two 1"), (1, "Two 2")]
    );
    // Without `own_channels` everything goes out on the track's channel.
    file.tracks[0].own_channels = false;
    file.tracks[0].channel = 4;
    let got = parse(&write(&file)).expect("our own file");
    assert_eq!(got.tracks.len(), 1);
    assert!(got.tracks[0].notes.iter().all(|n| n.chan == 4));
}

#[test]
fn damaged_files_never_panic() {
    let bytes = write(&everything());
    for cut in 0..bytes.len() {
        let _ = parse(&bytes[..cut]);
    }
    for i in 14..bytes.len() {
        for b in [0u8, 0x7f, 0x80, 0xf0, 0xff] {
            let mut bad = bytes.clone();
            bad[i] = b;
            let _ = parse(&bad);
        }
    }
}
