//! Live Loops and the Remix FX on the engine: the launcher of `prowave_live` plays into the
//! tracks' strips and instruments, and the pads change the mix after the master effects.
use super::{EngineCore, Garbage, NoteEvent, MAX_TRACKS};
use prowave_live::{Command, Event, Launcher, RemixProcessor};

pub(super) struct Live {
    launcher: Launcher,
    remix: RemixProcessor,
}

impl Live {
    /// Allocates: made with the engine.
    pub(super) fn new(sample_rate: f32) -> Box<Self> {
        Box::new(Self {
            launcher: Launcher::new(MAX_TRACKS as u16),
            remix: RemixProcessor::new(sample_rate),
        })
    }
}

impl EngineCore {
    pub(super) fn live_command(&mut self, command: Command) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        match command {
            Command::Remix(pads) => live.remix.set(pads),
            Command::Release { row } => {
                live.launcher.apply(Command::Release { row });
                self.release_track(row);
            }
            other => live.launcher.apply(other),
        }
    }

    /// Whether `track` plays its Live Loops instead of its regions.
    pub(super) fn live_owns(&self, track: u16) -> bool {
        self.live.as_ref().is_some_and(|l| l.launcher.owns(track))
    }

    /// Plays one frame of the loops.
    pub(super) fn live_tick(&mut self, frame_secs: f64) {
        // Taken out while it plays into the rest of the engine; moving the box allocates nothing.
        let Some(mut live) = self.live.take() else {
            return;
        };
        let beat = self.beat;
        let frame_beats = self.tempo_map.advance(beat, frame_secs) - beat;
        live.launcher
            .tick(beat, frame_beats, &mut |event| self.live_event(event));
        self.live = Some(live);
    }

    fn live_event(&mut self, event: Event) {
        match event {
            Event::Audio { row, left, right } => {
                let t = usize::from(row).min(MAX_TRACKS - 1);
                if self.track_audible[t] {
                    self.in_l[t] += f64::from(left);
                    self.in_r[t] += f64::from(right);
                    if !self.touched[t] {
                        self.touched[t] = true;
                        self.dirty.push(t as u16);
                    }
                }
            }
            Event::NoteOn {
                row,
                pitch,
                vel,
                end_beat,
            } => {
                self.trigger(NoteEvent {
                    start_beat: self.beat,
                    end_beat,
                    pitch,
                    vel,
                    track: row,
                });
            }
            Event::Silence { row } => self.release_track(row),
        }
    }

    /// Lets go of the notes of the song and of the loops that sound on `track`; notes played
    /// from a keyboard stay.
    fn release_track(&mut self, track: u16) {
        for v in self
            .voices
            .iter_mut()
            .filter(|v| v.active && !v.live && v.track == track)
        {
            v.releasing = true;
        }
        for n in self
            .sf_notes
            .iter_mut()
            .filter(|n| n.active && !n.live && n.track == track)
        {
            n.released = true;
        }
        let mut i = 0;
        while i < self.ext_notes.len() {
            let note = &self.ext_notes[i];
            if note.live || note.track != track {
                i += 1;
            } else {
                let note = self.ext_notes.swap_remove(i);
                self.send_midi(note.track, false, note.pitch, 0, note.chan);
            }
        }
    }

    /// The Remix FX on the frame of the mix at `beat`.
    pub(super) fn live_remix(&mut self, l: f64, r: f64, beat: f64) -> (f64, f64) {
        let frames_per_beat = f64::from(self.sr) * 60.0 / f64::from(self.host_bpm.max(1.0));
        let Some(live) = self.live.as_mut() else {
            return (l, r);
        };
        let out = live
            .remix
            .process(beat, frames_per_beat, [l as f32, r as f32]);
        // The mix is left exactly as it was while no pad changes it.
        if live.remix.idle() {
            (l, r)
        } else {
            (f64::from(out[0]), f64::from(out[1]))
        }
    }

    /// Sends the loops no longer played to be freed off this thread.
    pub(super) fn live_retire(&mut self) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        while !self.trash.is_full() {
            let Some(clip) = live.launcher.take_retired() else {
                break;
            };
            let _ = self.trash.push(Garbage::LiveClip(clip));
        }
    }
}
