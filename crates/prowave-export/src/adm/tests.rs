//! The writer: the samples of every channel in their places, and what it refuses.
use super::*;

pub(super) fn chunk<'a>(bytes: &'a [u8], id: &[u8; 4]) -> &'a [u8] {
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        if &bytes[at..at + 4] == id {
            return &bytes[at + 8..at + 8 + len];
        }
        at += 8 + len + (len & 1);
    }
    panic!("no {id:?} chunk");
}

/// Gives out `frames`, then silence.
pub(super) fn feed(frames: Vec<f32>) -> impl FnMut(&mut [f32]) -> io::Result<()> {
    let mut at = 0;
    move |out| {
        for v in out {
            *v = frames.get(at).copied().unwrap_or(0.0);
            at += 1;
        }
        Ok(())
    }
}

/// `frames` long: two objects, one of which crosses the room.
pub(super) fn programme(frames: u64) -> Programme {
    let at = |frame, position| Move { frame, position };
    Programme {
        sample_rate: 48_000,
        frames,
        objects: vec![
            Object {
                name: "A <voice> & more".into(),
                size: 0.0,
                moves: (0..frames / 480)
                    .map(|i| {
                        let x = -1.0 + 2.0 * i as f32 / (frames / 480) as f32;
                        at(i * 480, [x, 0.5, 0.25])
                    })
                    .collect(),
            },
            Object {
                name: String::new(),
                size: 0.4,
                moves: vec![at(0, [0.0, -1.0, 1.0])],
            },
        ],
        created: 1_800_000_000,
    }
}

#[test]
fn channels_are_interleaved_in_24_bits_after_the_bed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.wav");
    // Three frames: the bed's left, and both objects in the first two.
    let mut audio = vec![0.0; 3 * 12];
    for frame in 0..3 {
        audio[frame * 12] = 0.5;
        audio[frame * 12 + 11] = -0.25;
    }
    audio[10] = 0.25;
    audio[12 + 10] = 0.25;
    let report = write(&path, &programme(3), &mut feed(audio), Dither::None).unwrap();
    assert_eq!(report.clipped, 0);
    assert_eq!(report.peak, 0.5);
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    let size = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    assert_eq!(size, bytes.len() - 8);
    let data = chunk(&bytes, b"data");
    assert_eq!(data.len(), 3 * 12 * 3);
    let sample = |frame: usize, channel: usize| {
        let at = (frame * 12 + channel) * 3;
        i32::from_le_bytes([0, data[at], data[at + 1], data[at + 2]]) >> 8
    };
    let half = 1 << 22;
    assert_eq!([sample(0, 0), sample(0, 1), sample(0, 9)], [half, 0, 0]);
    assert_eq!([sample(1, 10), sample(1, 11)], [half / 2, -half / 2]);
    // The third frame of the file object is past its end.
    assert_eq!(sample(2, 10), 0);
    assert_eq!(chunk(&bytes, b"chna").len(), 4 + 12 * 40);
    assert!(!chunk(&bytes, b"dbmd").is_empty());
    let axml = std::str::from_utf8(chunk(&bytes, b"axml")).unwrap();
    assert!(axml.contains("A &lt;voice&gt; &amp; more"));
    assert!(axml.contains("\"Atmos_Obj_12\""));
}

#[test]
fn samples_past_full_scale_are_cut_and_counted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.wav");
    let mut audio = feed(vec![1.5, f32::NAN]);
    let report = write(&path, &programme(2), &mut audio, Dither::None).unwrap();
    assert_eq!((report.peak, report.clipped), (1.5, 1));
}

#[test]
fn what_the_profile_does_not_allow_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.wav");
    let ok = programme(48);
    let mut low = ok.clone();
    low.sample_rate = 44_100;
    let mut empty = ok.clone();
    empty.frames = 0;
    let mut many = ok.clone();
    many.objects = vec![ok.objects[1].clone(); MAX_OBJECTS + 1];
    for p in [low, empty, many] {
        assert!(write(&path, &p, &mut feed(Vec::new()), Dither::None).is_err());
        assert!(!path.exists());
    }
}
