//! The interface of [`prowave_studio::smart_tempo`].
pub(crate) use prowave_studio::smart_tempo::*;

pub(crate) use crate::smart_tempo_editor::{contents, show};

#[cfg(test)]
use crate::model::Project;
#[cfg(test)]
use crate::smart_tempo_beats::Beats;
#[cfg(test)]
use crate::waker::Waker;
#[cfg(test)]
use crate::UiState;

#[cfg(test)]
mod tests {
    use super::*;

    /// A stereo 16-bit WAV with a noise burst on every beat of `bpm`.
    fn write_clicks(path: &std::path::Path, bpm: f64, seconds: f64) {
        const RATE: u32 = 44_100;
        let frames = (seconds * f64::from(RATE)) as usize;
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
        let beat = (60.0 / bpm * f64::from(RATE)) as usize;
        let mut seed = 1u32;
        for f in 0..frames {
            let into = (f + beat - 9000) % beat;
            let v = if into < 500 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let n = (seed >> 16) as i32 - 32_768;
                (n as f32 * 0.5 * (-(into as f32) / 120.0).exp()) as i16
            } else {
                0
            };
            b.extend_from_slice(&v.to_le_bytes());
            b.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    fn wait(p: &mut Project, s: &mut UiState) {
        let waker = Waker::default();
        let began = std::time::Instant::now();
        while !s.tracks.tempo_jobs.is_empty() {
            assert!(
                began.elapsed().as_secs() < 20,
                "the analysis never finished"
            );
            poll(&waker, p, s);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn project_with(bpm: f64) -> (Project, tempfile::TempDir, usize) {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("loop.wav");
        write_clicks(&wav, bpm, 12.0);
        let mut p = Project::empty();
        crate::import::import_audio(&mut p, &wav, &Waker::default()).unwrap();
        let t = p.tracks.len() - 1;
        (p, dir, t)
    }

    #[test]
    fn detect_says_the_tempo_and_leaves_the_project_alone() {
        let (mut p, _dir, t) = project_with(132.0);
        let before = p.tempo;
        let mut s = UiState::new();
        start(&p, &mut s, t, 0, false);
        assert_eq!(s.tracks.tempo_jobs.len(), 1);
        assert_eq!(s.status.as_deref(), Some("Smart Tempo: analysing…"));
        start(&p, &mut s, t, 0, false);
        assert_eq!(s.tracks.tempo_jobs.len(), 1, "one analysis per region");
        wait(&mut p, &mut s);
        assert_eq!(p.tempo, before);
        let said = s.status.clone().unwrap();
        assert!(
            said.starts_with("Smart Tempo: this region is at 13") && said.ends_with(" BPM"),
            "{said}"
        );
    }

    #[test]
    fn adapt_sets_the_project_tempo() {
        let (mut p, _dir, t) = project_with(96.0);
        let mut s = UiState::new();
        start(&p, &mut s, t, 0, true);
        wait(&mut p, &mut s);
        // The pickup aside, the bars play at the loop's tempo.
        let at = p.tempo_map().tempo_at(8.0);
        assert!((at - 96.0).abs() < 1.0, "{at}");
        assert!(s
            .status
            .as_deref()
            .is_some_and(|m| m.starts_with("Smart Tempo: the project tempo is now ")));
    }

    #[test]
    fn silence_regions_without_audio_and_gone_regions_are_handled() {
        // No tempo in silence.
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("quiet.wav");
        write_clicks(&wav, 120.0, 6.0);
        let mut bytes = std::fs::read(&wav).unwrap();
        bytes[44..].fill(0);
        std::fs::write(&wav, bytes).unwrap();
        let mut p = Project::empty();
        crate::import::import_audio(&mut p, &wav, &Waker::default()).unwrap();
        let (t, mut s) = (p.tracks.len() - 1, UiState::new());
        let before = p.tempo;
        start(&p, &mut s, t, 0, true);
        wait(&mut p, &mut s);
        assert_eq!(p.tempo, before);
        assert_eq!(
            s.status.as_deref(),
            Some("Smart Tempo: no steady tempo found")
        );
        // A MIDI region has nothing to analyse.
        let mut s = UiState::new();
        start(&Project::demo(), &mut s, 0, 0, true);
        assert!(s.tracks.tempo_jobs.is_empty());
        assert_eq!(
            s.status.as_deref(),
            Some("Smart Tempo: this region has no recorded audio")
        );
        // The region is deleted while the file is read: nothing changes.
        let (mut p, _dir, t) = project_with(110.0);
        let (mut s, before) = (UiState::new(), p.tempo);
        start(&p, &mut s, t, 0, true);
        p.tracks[t].regions.clear();
        wait(&mut p, &mut s);
        assert_eq!(p.tempo, before);
    }

    #[test]
    fn fitting_follows_a_tempo_change_and_keeps_the_audio_in_time() {
        let (mut p, _dir, t) = project_with(120.0);
        let map = p.tempo_map();
        let start_secs = map.seconds_at(p.region_start_beats(&p.tracks[t].regions[0]));
        // Eight beats at 100 BPM, then eight at 140, starting 0.3 s into the song.
        let mut beats = vec![0.3];
        for k in 1..16 {
            let gap = if k <= 8 { 0.6 } else { 60.0 / 140.0 };
            beats.push(beats[k - 1] + gap);
        }
        let first = fit_tempo(&mut p, &beats).expect("a tempo");
        assert!((first - 100.0).abs() < 0.5, "{first}");
        let map = p.tempo_map();
        // Every beat is on a whole beat of the project now.
        let k0 = map.beat_at(beats[0]);
        for (k, b) in beats.iter().enumerate() {
            let at = map.beat_at(*b);
            assert!(
                (at - (k0 + k as f64)).abs() < 0.02,
                "beat {k}: {at} vs {}",
                k0 + k as f64
            );
        }
        assert!(
            (k0 - k0.round()).abs() < 0.02
                && (p.beats_to_bar(k0) - p.beats_to_bar(k0).round()).abs() < 0.02
        );
        // The second half plays at 140.
        assert!((map.tempo_at(k0 + 12.0) - 140.0).abs() < 0.5);
        // The audio region starts at the same second as before.
        let now = map.seconds_at(p.region_start_beats(&p.tracks[t].regions[0]));
        assert!((now - start_secs).abs() < 0.002, "{now} vs {start_secs}");
        assert!(fit_tempo(&mut p, &[1.0]).is_none());
        assert!(fit_tempo(&mut p, &[f64::NAN, 2.0]).is_none());
    }

    #[test]
    fn all_audio_regions_are_analysed_together() {
        let (mut p, _dir, _) = project_with(120.0);
        let (q, _dir2, t2) = project_with(120.0);
        // A second copy of the loop on its own track, half a beat later: the beats of both
        // together are still at 120 (and the count of beats grows, not the tempo).
        let mut track = q.tracks[t2].clone();
        track.regions[0].start_bar += 0.125;
        p.tracks.push(track);
        let mut s = UiState::new();
        start_all(&p, &mut s);
        assert!(s.tracks.tempo_all.is_some());
        let began = std::time::Instant::now();
        while s.tracks.tempo_all.is_some() {
            assert!(began.elapsed().as_secs() < 30);
            poll(&Waker::default(), &mut p, &mut s);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let said = s.status.clone().unwrap_or_default();
        assert!(
            said.starts_with("Smart Tempo: the project tempo is now"),
            "{said}"
        );
        // No audio at all: said so.
        let mut s = UiState::new();
        start_all(&Project::empty(), &mut s);
        assert!(s.tracks.tempo_all.is_none());
        assert_eq!(
            s.status.as_deref(),
            Some("Smart Tempo: the project has no audio regions")
        );
    }

    #[test]
    fn the_editor_doubles_halves_and_moves_the_downbeat() {
        let mut e = Beats::new(vec![0.0, 0.5, 1.0, 1.5, 2.0]);
        assert_eq!(e.tempo().map(|t| t.round()), Some(120.0));
        e.scale = 2;
        assert_eq!(e.edited().len(), 9);
        assert_eq!(e.tempo().map(|t| t.round()), Some(240.0));
        e.scale = -2;
        assert_eq!(e.edited(), [0.0, 1.0, 2.0]);
        e.scale = 1;
        e.downbeat = 2;
        assert_eq!(e.edited(), [1.0, 1.5, 2.0]);
        assert_eq!(Beats::default().tempo(), None);
    }

    #[test]
    fn the_editor_opens_on_a_region_and_draws() {
        let (mut p, _dir, t) = project_with(120.0);
        let mut s = UiState::new();
        open_editor(&p, &mut s, t, 0);
        assert!(s.tracks.tempo_editor.waiting);
        wait(&mut p, &mut s);
        let e = &s.tracks.tempo_editor;
        assert!(
            !e.waiting && e.edited_beats().len() > 10,
            "{}",
            e.edited_beats().len()
        );
        let mut h = crate::ui_test::Harness::new(1000.0, 700.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert!(s.tracks.tempo_editor.target.is_some(), "still open");
        // The region goes away: the editor closes.
        p.tracks[t].regions.clear();
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        assert!(s.tracks.tempo_editor.target.is_none());
    }
}
