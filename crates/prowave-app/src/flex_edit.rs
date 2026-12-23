//! The interface of [`prowave_studio::flex_edit`].
pub(crate) use prowave_studio::flex_edit::*;

#[cfg(test)]
use crate::model::{Project, TrackKind};
#[cfg(test)]
use crate::{waker::Waker, UiState};
#[cfg(test)]
use prowave_engine::AudioFile;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use prowave_engine::FlexMode;

    pub(crate) use prowave_studio::flex_edit::tests::write_clicks;

    /// A stereo 16-bit WAV of sine notes: (start, end, MIDI pitch).
    pub(crate) fn write_notes(path: &std::path::Path, notes: &[(f64, f64, f32)], seconds: f64) {
        const RATE: u32 = 44_100;
        let frames = (seconds * f64::from(RATE)) as usize;
        let mut v = vec![0i16; frames];
        for (a, b, m) in notes {
            let hz = 440.0 * 2f64.powf((f64::from(*m) - 69.0) / 12.0);
            let (from, to) = (
                (a * f64::from(RATE)) as usize,
                ((b * f64::from(RATE)) as usize).min(frames),
            );
            for (i, s) in v.iter_mut().enumerate().take(to).skip(from) {
                let t = i as f64 / f64::from(RATE);
                *s = ((std::f64::consts::TAU * hz * t).sin() * 12_000.0) as i16;
            }
        }
        let data_len = (frames * 4) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_len).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&RATE.to_le_bytes());
        b.extend_from_slice(&(RATE * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_len.to_le_bytes());
        for s in v {
            b.extend_from_slice(&s.to_le_bytes());
            b.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    fn project_with(path: &std::path::Path) -> (Project, usize) {
        let mut p = Project::empty();
        p.tempo = 120.0;
        crate::import::import_audio(&mut p, path, &Waker::default()).unwrap();
        // The region at bar 1, so seconds and beats are easy: half a second a beat.
        let t = p.tracks.len() - 1;
        p.tracks[t].regions[0].start_bar = 1.0;
        (p, t)
    }

    /// Polls until nothing is running.
    fn settle(p: &mut Project, s: &mut UiState) {
        let waker = Waker::default();
        let began = web_time::Instant::now();
        loop {
            poll(&waker, false, p, s);
            if !s.flex.busy() {
                break;
            }
            assert!(began.elapsed().as_secs() < 60, "Flex never finished");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn old_sounds_are_cleaned_and_other_files_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.wav", "b.wav.part", "notes.txt"] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        clean_cache(dir.path(), 14);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3, "all new");
        // With a limit of zero days everything of ours is old.
        std::thread::sleep(std::time::Duration::from_millis(20));
        clean_cache(dir.path(), 0);
        let left: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["notes.txt"]);
        assert!(clean_cache_missing());
    }

    fn clean_cache_missing() -> bool {
        clean_cache(std::path::Path::new("/no/such/folder"), 1);
        true
    }

    #[test]
    fn a_replaced_recording_is_another_sound() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("r.wav");
        write_clicks(&wav, &[0.5], 2.0);
        let a = FlexEdit::new(AudioFile::open(&wav).unwrap(), FlexMode::Rhythmic);
        write_clicks(&wav, &[0.5], 3.0);
        let b = FlexEdit::new(AudioFile::open(&wav).unwrap(), FlexMode::Rhythmic);
        assert_ne!(a.fingerprint(), b.fingerprint());
    }

    #[test]
    fn markers_stay_in_order() {
        let m = markers_from([
            (1.0, 1.0),
            (0.5, 2.0),
            (2.0, 0.5),
            (3.0, 3.0),
            (f64::NAN, 4.0),
        ]);
        assert_eq!(
            m.iter().map(|m| (m.src, m.dst)).collect::<Vec<_>>(),
            [(1.0, 1.0), (3.0, 3.0)]
        );
        let edit = FlexEdit {
            markers: m,
            ..FlexEdit::new(
                AudioFile {
                    path: "x.wav".into(),
                    sample_rate: 44_100,
                    frames: 1,
                    channels: 2,
                },
                FlexMode::Rhythmic,
            )
        };
        assert_eq!(edit.place_of(0.5), 0.5);
        assert_eq!(edit.place_of(2.0), 2.0);
        assert_eq!(edit.place_of(4.0), 4.0);
        let mut other = edit.clone();
        other.mode = FlexMode::Slicing;
        assert_ne!(edit.fingerprint(), other.fingerprint());
    }

    #[test]
    fn flex_markers_are_found_dragged_added_and_removed() {
        let mut m = markers_from([(1.0, 1.0), (2.0, 2.0)]);
        // A press takes the marker nearest the pointer, within the tolerance.
        assert_eq!(marker_near(&m, 1.04, 0.05), Some(0));
        assert_eq!(marker_near(&m, 2.0, 0.05), Some(1));
        assert_eq!(marker_near(&m, 1.5, 0.05), None);

        // A dragged marker keeps its neighbours' order, and its moment in the recording.
        move_marker(&mut m, 0, 5.0);
        assert!(
            (m[0].dst - 1.998).abs() < 1e-9,
            "stopped before the next one"
        );
        assert_eq!(m[0].src, 1.0);
        move_marker(&mut m, 0, -1.0);
        assert_eq!(m[0].dst, 0.0, "not before the start");
        move_marker(&mut m, 1, f64::NAN);
        assert!((m[1].dst - 2.0).abs() < 1e-9, "a bad value changes nothing");

        // A marker added between two keeps the order; one on top of another is refused.
        let at = add_marker(&mut m, 1.5, 1.5).expect("between the two");
        assert_eq!(at, 1);
        assert!(add_marker(&mut m, 1.5, 1.5).is_none());
        assert!(add_marker(&mut m, f64::NAN, 1.0).is_none());
        assert!(remove_marker(&mut m, at));
        assert_eq!(m.len(), 2);
        assert!(!remove_marker(&mut m, 9));

        // source_at is place_of backwards.
        let edit = FlexEdit {
            markers: markers_from([(1.0, 0.5), (2.0, 2.5)]),
            ..FlexEdit::new(
                AudioFile {
                    path: "x.wav".into(),
                    sample_rate: 44_100,
                    frames: 1,
                    channels: 2,
                },
                FlexMode::Rhythmic,
            )
        };
        for src in [0.25, 0.9, 1.0, 1.4, 2.0, 3.0] {
            let dst = edit.place_of(src);
            assert!(
                (source_at(&edit.markers, dst) - src).abs() < 1e-9,
                "src {src} at {dst}"
            );
        }
    }

    #[test]
    fn the_result_is_as_long_as_the_markers_say() {
        let file = AudioFile {
            path: "x.wav".into(),
            sample_rate: 44_100,
            frames: 88_200,
            channels: 2,
        };
        let mut edit = FlexEdit::new(file, FlexMode::Rhythmic);
        assert_eq!(edit.length(), 2.0, "no markers: the recording's length");
        edit.markers = markers_from([(0.5, 1.0), (1.5, 3.0)]);
        // The last marker plays at 3.0 s; the half second of recording after it follows.
        assert!((edit.length() - 3.5).abs() < 1e-9, "{}", edit.length());
    }

    #[test]
    fn the_key_decides_where_a_note_goes() {
        assert_eq!(nearest_in_key(60.3, 0), 60.0);
        assert_eq!(nearest_in_key(61.2, 0), 62.0, "C# is not in C major");
        assert_eq!(nearest_in_key(66.0, 1), 66.0, "F# is in G major");
        assert_eq!(nearest_in_key(65.8, 1), 66.0);
        assert_eq!(nearest_in_key(70.0, -1), 70.0, "Bb is in F major");
    }

    #[test]
    fn quantize_moves_the_hits_to_the_grid_and_the_region_plays_the_result() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("drums.wav");
        // At 120 BPM the beats are half a second apart: two hits are late, one early.
        write_clicks(&wav, &[0.5, 1.04, 1.47, 2.0, 2.53], 3.5);
        let (mut p, t) = project_with(&wav);
        let original = p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .file
            .path
            .clone();
        let mut s = UiState::new();
        set_mode(&mut p, t, 0, FlexMode::Slicing);
        start(&p, &mut s, t, 0, Command::Quantize { grid: 1.0 });
        settle(&mut p, &mut s);
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let f = a.flex.as_ref().unwrap();
        assert_eq!(f.mode, FlexMode::Slicing);
        assert!(f.markers.len() >= 4, "{:?}", f.markers);
        for m in &f.markers {
            assert!(
                ((m.dst * 2.0) - (m.dst * 2.0).round()).abs() < 0.01,
                "{m:?}"
            );
        }
        // The region now plays a new file; the recording is untouched.
        assert_ne!(a.file.path, original);
        assert_eq!(f.original.path, original);
        assert_eq!(f.rendered, f.fingerprint());
        let found = a.file.analyze().unwrap();
        for o in &found.onsets {
            let off = (o * 2.0 - (o * 2.0).round()).abs() / 2.0;
            assert!(off < 0.012, "a hit at {o}");
        }
        // Removing the edit plays the recording again.
        remove(&mut p, t, 0, &Waker::default());
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        assert!(a.flex.is_none());
        assert_eq!(a.file.path, original);
    }

    #[test]
    fn pitch_is_corrected_to_the_key_and_made_into_midi() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("vocal.wav");
        // A slightly sharp E (64.3), then a C# (61) that is not in C major.
        write_notes(&wav, &[(0.0, 0.8, 64.3), (1.0, 1.8, 61.0)], 2.0);
        let (mut p, t) = project_with(&wav);
        p.key = "Cmaj";
        let mut s = UiState::new();
        start(&p, &mut s, t, 0, Command::CorrectPitch);
        settle(&mut p, &mut s);
        let f = p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .clone()
            .unwrap();
        assert_eq!(f.pitch.len(), 2, "{:?}", f.pitch);
        assert!((f.pitch[0].semitones + 0.3).abs() < 0.1, "{:?}", f.pitch);
        assert!(
            (f.pitch[1].semitones.abs() - 1.0).abs() < 0.1,
            "C# goes to C or D: {:?}",
            f.pitch
        );
        // The made sound has the new pitches.
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let stereo = a.file.read_stereo().unwrap();
        let mono: Vec<f32> = stereo.chunks(2).map(|c| (c[0] + c[1]) * 0.5).collect();
        let notes = prowave_engine::detect_notes(&mono, 44_100, &[1.0]);
        assert!((notes[0].pitch - 64.0).abs() < 0.15, "{notes:?}");

        // Create MIDI: a new track under it with the two notes.
        let tracks = p.tracks.len();
        start(&p, &mut s, t, 0, Command::MidiFromPitch);
        settle(&mut p, &mut s);
        assert_eq!(p.tracks.len(), tracks + 1);
        let midi = &p.tracks[t + 1];
        assert_eq!(midi.kind, TrackKind::Instrument);
        let n = &midi.regions[0].notes;
        assert_eq!(n.len(), 2, "{n:?}");
        assert_eq!(n[0].pitch, 64);
        assert!(
            (n[1].start - 2.0).abs() < 0.1,
            "second note on beat 3: {n:?}"
        );
    }

    #[test]
    fn a_region_can_follow_the_project_tempo() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("loop.wav");
        // A loop at 100 BPM in a project at 120.
        let times: Vec<f64> = (0..16).map(|k| 0.3 + k as f64 * 0.6).collect();
        write_clicks(&wav, &times, 10.0);
        let (mut p, t) = project_with(&wav);
        let mut s = UiState::new();
        start(&p, &mut s, t, 0, Command::FollowProjectTempo);
        settle(&mut p, &mut s);
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let found = a.file.analyze().unwrap();
        let tempo = found.tempo.unwrap();
        assert!((tempo.bpm - 120.0).abs() < 1.5, "{}", tempo.bpm);
        // The region got shorter with the faster tempo.
        assert!(
            p.tracks[t].regions[0].len_bars < 4.6,
            "{}",
            p.tracks[t].regions[0].len_bars
        );
    }

    #[test]
    fn a_region_without_audio_and_a_gone_region_change_nothing() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        start(&p, &mut s, 0, 0, Command::CorrectPitch);
        assert!(!s.flex.busy());
        assert_eq!(
            s.status.as_deref(),
            Some("Flex: this region has no recorded audio")
        );
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("x.wav");
        write_clicks(&wav, &[0.5, 1.0], 2.0);
        let (mut q, t) = project_with(&wav);
        start(&q, &mut s, t, 0, Command::Quantize { grid: 1.0 });
        q.tracks[t].regions.clear();
        settle(&mut q, &mut s);
        assert!(q.tracks[t].regions.is_empty());
        settle(&mut p, &mut s);
    }
}
