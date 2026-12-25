//! Audio tracks that follow the Groove Track (Logic: the Groove Track's followers): Flex Time
//! markers put the hits of their regions where the groove plays them. Taking the follow away
//! (or the groove) takes those markers away again.
use crate::flex_edit::{self, Command};
use crate::groove::Template;
use crate::model::{Project, TrackKind};
use crate::ViewState;

/// What the markers of a following region depend on.
fn key(p: &Project, t: usize, r: usize, groove: &Template) -> u64 {
    let start = crate::flex_edit::file_origin(p, t, r);
    let at = p.tempo_map().seconds_at(start);
    [start.to_bits(), at.to_bits(), u64::from(p.tempo.to_bits())]
        .into_iter()
        .fold(groove.fingerprint(), |h, w| {
            (h ^ w).wrapping_mul(0x0000_0100_0000_01b3)
        })
        .max(1)
}

/// Starts or undoes the quantizing of following audio regions when the song changed. Call
/// once per frame.
pub fn poll(p: &mut Project, s: &mut ViewState) {
    let watched = (p.song_rev, p.groove_key);
    if s.groove.followed == Some(watched) {
        return;
    }
    s.groove.followed = Some(watched);
    let follows = |p: &Project, t: usize| {
        let track = &p.tracks[t];
        track.kind == TrackKind::Audio && track.params.follow_groove && !track.params.groove
    };
    let any = (0..p.tracks.len()).any(|t| follows(p, t));
    let groove = any.then(|| crate::groove::template(p)).flatten();
    // Nothing to do while the audio groove track is still being read.
    let reading = crate::groove::groove_track(p)
        .is_some_and(|g| p.tracks[g].kind == TrackKind::Audio && p.groove_key == 0);
    let mut start = Vec::new();
    let mut undone = false;
    for t in 0..p.tracks.len() {
        let following = follows(p, t) && crate::groove::groove_track(p).is_some();
        for r in 0..p.tracks[t].regions.len() {
            let Some(a) = p.tracks[t].regions[r].audio.as_ref() else {
                continue;
            };
            let done = a.flex.as_ref().and_then(|f| f.groove);
            if following {
                if let Some(g) = groove.as_ref() {
                    let k = key(p, t, r, g);
                    if done != Some(k) {
                        start.push((t, r, k));
                    }
                }
            } else if done.is_some() && !reading {
                if let Some(f) = p.tracks[t].regions[r]
                    .audio
                    .as_mut()
                    .and_then(|a| a.flex.as_mut())
                {
                    f.groove = None;
                    f.markers.clear();
                    undone = true;
                }
            }
        }
    }
    if undone {
        p.song_rev += 1;
    }
    for (t, r, k) in start {
        flex_edit::start(p, s, t, r, Command::FollowGroove(k));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::Note;
    use crate::waker::Waker;

    fn settle(p: &mut Project, s: &mut ViewState) {
        let waker = crate::waker::Waker::default();
        let began = std::time::Instant::now();
        loop {
            poll(p, s);
            flex_edit::poll(&waker, false, p, s);
            if !s.flex.busy() {
                break;
            }
            assert!(began.elapsed().as_secs() < 60, "never finished");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn an_audio_track_follows_the_groove_track_and_stops_again() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("hats.wav");
        // Straight eighths at 120 BPM.
        let times: Vec<f64> = (1..8).map(|k| k as f64 * 0.25).collect();
        flex_edit::tests::write_clicks(&wav, &times, 2.5);
        let mut p = Project::empty();
        p.tempo = 120.0;
        crate::import::import_audio(&mut p, &wav, &Waker::default()).unwrap();
        let t = p.tracks.len() - 1;
        p.tracks[t].regions[0].start_bar = 1.0;
        // A MIDI groove track whose off-beats are a twelfth of a beat late.
        let g = p.add_track(TrackKind::Instrument);
        let r = p.add_empty_region(g, 1.0).unwrap();
        p.tracks[g].regions[r].notes = (0..8)
            .map(|k| Note {
                start: k as f32 * 0.5 + if k % 2 == 1 { 1.0 / 12.0 } else { 0.0 },
                len: 0.25,
                pitch: 40,
                vel: 100,
                ..Default::default()
            })
            .collect();
        crate::groove::set_groove_track(&mut p, Some(g));
        p.tracks[t].params.follow_groove = true;
        let mut s = ViewState::new();
        settle(&mut p, &mut s);
        let audio = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let f = audio.flex.as_ref().unwrap();
        assert!(f.groove.is_some());
        // The made sound has its off-beat hits late by a twelfth of a beat (41.7 ms).
        let found = audio.file.analyze().unwrap().onsets;
        for (k, t) in times.iter().enumerate() {
            let want = if k % 2 == 0 { t + 1.0 / 24.0 } else { *t };
            assert!(
                found.iter().any(|o| (o - want).abs() < 0.012),
                "hit {k} at {want}: {found:?}"
            );
        }
        // Following off: the markers go and the recording plays again.
        p.tracks[t].params.follow_groove = false;
        p.song_rev += 1;
        settle(&mut p, &mut s);
        let audio = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let f = audio.flex.as_ref().unwrap();
        assert!(f.markers.is_empty() && f.groove.is_none());
        assert_eq!(audio.file.path, f.original.path);
    }
}
