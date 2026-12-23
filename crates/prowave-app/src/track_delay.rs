//! The Track Inspector's Delay (Logic's track Delay, in milliseconds): everything a MIDI
//! track's regions play comes that much later, or earlier.

use prowave_engine::{ControlEvent, NoteEvent, TempoMap};

use crate::model::{Project, Track};

/// The longest delay, either way.
pub const MAX_MS: i16 = 500;

/// A track's delay, ready to move beats by. `None` when it has none.
pub struct Delay {
    map: TempoMap,
    seconds: f64,
}

impl Delay {
    pub fn of(p: &Project, t: &Track) -> Option<Self> {
        let ms = t.params.delay_ms.clamp(-MAX_MS, MAX_MS);
        (ms != 0).then(|| Self {
            map: p.tempo_map(),
            seconds: f64::from(ms) / 1000.0,
        })
    }

    /// `beat` moved by the delay; nothing plays before the start of the song.
    fn moved(&self, beat: f64) -> f64 {
        self.map.advance(beat, self.seconds).max(0.0)
    }

    pub fn notes(&self, notes: &mut [NoteEvent]) {
        for n in notes {
            n.start_beat = self.moved(n.start_beat);
            n.end_beat = self.moved(n.end_beat);
        }
    }

    /// Controllers move as their notes do, so those of one beat stay together.
    pub fn controls(&self, controls: &mut [ControlEvent]) {
        for c in controls {
            c.beat = self.moved(c.beat);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Note, Region, TrackKind};
    use crate::waker::Waker;

    fn project(delay_ms: i16) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        p.tempo_changes.clear();
        let t = p.add_track(TrackKind::Instrument);
        let note = Note {
            start: 0.0,
            len: 1.0,
            pitch: 60,
            vel: 100,
            ..Default::default()
        };
        // Bar 2.
        p.tracks[t].regions = vec![Region {
            name: "part".into(),
            start_bar: 2.0,
            len_bars: 1.0,
            notes: vec![note],
            controls: vec![],
            folder: None,
            audio: None,
            params: Default::default(),
            generated: None,
            aria: None,
            ..Default::default()
        }];
        p.tracks[t].params.delay_ms = delay_ms;
        p
    }

    #[test]
    fn a_tracks_notes_come_later_or_earlier_by_its_delay() {
        let at = |ms| {
            let n = crate::engine_sync::song_notes_for_test(&project(ms))[0];
            (n.start_beat, n.end_beat)
        };
        assert_eq!(at(0), (4.0, 5.0));
        // 250 ms is half a beat at 120 BPM.
        assert_eq!(at(250), (4.5, 5.5));
        assert_eq!(at(-250), (3.5, 4.5));
    }

    #[test]
    fn the_project_file_keeps_the_delay_in_range() {
        let read = |doc: &prowave_project::ProjectDoc| {
            let here = std::path::Path::new(".");
            let (q, _) = crate::project_io::from_doc(doc, here, &Waker::default());
            q.tracks[0].params.delay_ms
        };
        let (mut doc, _) = crate::project_io::to_doc(&project(-20));
        assert_eq!(read(&doc), -20);
        doc.tracks[0].delay_ms = i16::MIN;
        assert_eq!(read(&doc), -MAX_MS);
    }
}
