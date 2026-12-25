//! MIDI coming in that moves the song or plays it: time code, clock and the keyboard.
use super::Session;
use crate::musical_typing::Typed;
use crate::waker::Waker;
use crate::{audio_rec, clock_follow, i18n, live_keys, model, mtc_in, recorder, step_editor};

impl Session {
    /// MIDI Time Code in: the transport follows the port the project chases, if any.
    pub(super) fn follow_time_code(&mut self, waker: &Waker) {
        let Some(input) = self.mtc_in.as_mut() else {
            return;
        };
        input.sync(self.project.mtc_in.as_deref());
        // The keyboard input does not take the port the time code comes from.
        if let Some(midi) = self.midi.as_mut() {
            midi.avoid(self.project.mtc_in.as_deref());
            // The selected track's own port, else the project's.
            let track = self.project.tracks.get(self.project.selected_track);
            let port = track
                .and_then(|t| t.midi_in_port.as_deref())
                .or(self.project.midi_in_port.as_deref());
            midi.prefer(port);
        }
        let mut events = Vec::new();
        input.poll(&mut events);
        self.chase
            .update(&mut self.project, &events, std::time::Instant::now());
        if self.chase.is_following() {
            // Look again soon enough to notice when the time code stops.
            waker.wake_after(mtc_in::STALL / 3);
        }
    }

    /// Follow MIDI Clock: the transport starts, continues, stops and jumps as the clock input
    /// says, and the tempo is the clock's. Arrivals are read on every tick even when no port is
    /// followed, so the queue does not fill up.
    pub(super) fn follow_clock(&mut self, waker: &Waker) {
        self.clock_in.sync(self.project.midi_clock_in.as_deref());
        let mut arrivals = Vec::new();
        self.clock_in.poll(&mut arrivals);
        if self.project.midi_clock_in.is_none() {
            return;
        }
        for a in arrivals {
            let Some(event) = self.clock_follow.message(a.at_us, a.data()) else {
                continue;
            };
            clock_follow::apply(&mut self.project, event);
            waker.wake();
        }
    }

    /// MIDI keyboard and Musical Typing notes: plays them on the selected instrument and, while
    /// recording, puts them into the new region.
    pub(super) fn play_and_record_midi(&mut self, waker: &Waker, typed: &Typed) {
        let mut input = Vec::new();
        let mut controllers = Vec::new();
        if let Some(midi) = self.midi.as_mut() {
            // The Track Inspector's MIDI In Port and Channel of the track that plays.
            let ti = self
                .ui
                .rec
                .target()
                .map_or(self.project.selected_track, |(t, _)| t);
            let track = self.project.tracks.get(ti);
            midi.listen_to(track.map_or(0, |t| t.params.midi_in_channel));
            midi.poll(&mut input);
            midi.poll_controllers(&mut controllers);
            let wanted = track.and_then(|t| t.midi_in_port.as_deref());
            if wanted.is_some() && midi.port_name() != wanted {
                input.clear();
            }
        }
        let now = std::time::Instant::now();
        self.ui
            .quick_access
            .update(&mut self.project, &controllers, now);
        if self.ui.quick_access.holding() {
            waker.wake_after(std::time::Duration::from_millis(100));
        }
        // Musical Typing makes the same live notes.
        self.ui.typing.read(typed);
        input.extend(self.ui.typing.take());
        step_editor::live::hear(&mut self.project, &mut self.ui, &input);
        let p = &mut self.project;
        let s = &mut self.ui;
        let track = s.rec.target().map_or(p.selected_track, |(t, _)| t);
        let plays = p
            .tracks
            .get(track)
            .is_some_and(|t| t.kind != model::TrackKind::Audio);
        let external = p
            .tracks
            .get(track)
            .is_some_and(|t| t.kind == model::TrackKind::ExternalMidi);
        let mut keys = live_keys::LiveKeys::new(track, external, s.rec.mpe());
        for note in input.iter().filter(|_| plays) {
            keys.forward(*note, &mut s.audition);
        }
        // Record on an audio track is the audio recorder's (see `record_audio`).
        let midi = if s.rec.active() || s.rec.takes_a_new_take() || !audio_rec::takes_over(p) {
            recorder::update(&mut s.rec, p, &input)
        } else {
            recorder::Outcome::Nothing
        };
        match midi {
            recorder::Outcome::Started(t, r) => {
                s.tracks.select_only(t, r);
                s.piano.selected.clear();
            }
            recorder::Outcome::Finished(kept) => {
                s.tracks.set_primary(kept);
                s.piano.selected.clear();
            }
            recorder::Outcome::NoTrack => {
                s.status = Some(i18n::tr("Record: there is no instrument track").into());
            }
            recorder::Outcome::Nothing => {}
        }
        if std::mem::take(&mut s.capture_cmd) {
            match recorder::capture(&mut s.rec, p) {
                Some(region) => s.tracks.select_only(region.0, region.1),
                None => s.status = Some(i18n::tr("Capture Recording: nothing was played").into()),
            }
        }
        if s.rec.active() || !input.is_empty() {
            waker.wake();
        }
    }
}
