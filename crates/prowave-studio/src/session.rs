//! The running program without its window: the open project, the devices and background jobs
//! around it, and what happens to them as time passes. An interface owns one [`Session`] and
//! drives it.
//!
//! What goes in is plain data ([`Input`]). Waking is asked of the [`Waker`]: the interface
//! comes back no later than the delay it gets, and the transport, the meters and the jobs move
//! on then. Everything else comes back in [`Tick`]; which windows are open is in
//! [`ViewState`].
//!
//! An interface that does not change the project while it draws calls [`Session::tick`] once
//! for each frame. egui edits the project as it draws, so it calls the stages of a tick between
//! its panels, in the order `tick` does them: the order matters to the engine and to Undo.
//!
//! **Undo.** An edit is recorded when the gesture that made it ends: the interface says so with
//! [`Session::end_gesture`] (a button let go, a key, a menu entry), and a key command says so
//! by itself. [`Session::record_edits`] also looks every [`QUIET_TICKS`] ticks, for what no
//! gesture announced. Nothing is recorded while the pointer is down or a take is running.
use crate::bounce::Bounce;
use crate::clock_follow::ClockFollower;
use crate::clock_in::ClockIn;
use crate::engine_sync::EngineSync;
use crate::file_commands::{content, FileCmd};
use crate::keys::dispatch::{self, Dispatched, Presses};
use crate::midi_file::MidiCmd;
use crate::midi_in::MidiIn;
use crate::midi_out::MidiOut;
use crate::mixer::Meters;
use crate::model::Project;
use crate::mtc_in::{Chase, MtcIn};
use crate::musical_typing::Typed;
use crate::score_import::ImportCmd;
use crate::semaphore::Semaphore;
use crate::tidemark::Tidemark;
use crate::undo::History;
use crate::waker::Waker;
use crate::{
    aria_track, automation, flex_edit, groove, groove_follow, groups, hosted_plugins, i18n, live,
    loops, low_latency, movie_jobs, pre_fader, redraw, smart_tempo, tracks_area, web_remote,
    ViewState,
};
use prowave_project::ProjectDoc;
use std::path::PathBuf;

mod bounce;
mod files;
mod history;
mod midi;
mod record;
#[cfg(test)]
pub(crate) mod tests;
pub use history::QUIET_TICKS;

/// The program's state and everything it keeps running.
pub struct Session {
    pub project: Project,
    pub ui: ViewState,
    /// The audio engine, while there is an output device.
    pub sync: Option<EngineSync>,
    /// File > Bounce in progress.
    pub bounce: Option<Bounce>,
    /// The `.prowave` file the project was opened from or last saved to.
    pub path: Option<PathBuf>,
    /// Content at the last open/save, to detect unsaved changes.
    pub saved: ProjectDoc,
    /// The control interface for other programs (Semaphore).
    pub semaphore: Semaphore,
    /// Recovery copies of unsaved changes.
    pub tidemark: Tidemark,
    /// Edit > Undo / Redo.
    pub history: History,
    /// The MIDI keyboard.
    pub midi: Option<MidiIn>,
    /// Sends the notes of External MIDI tracks to their ports.
    pub midi_out: Option<MidiOut>,
    /// Reads MIDI Time Code from the project's port.
    pub mtc_in: Option<MtcIn>,
    /// The input port whose MIDI Clock the song follows.
    clock_in: ClockIn,
    clock_follow: ClockFollower,
    /// Makes the transport follow the time code.
    chase: Chase,
    /// A gesture ended since the history last looked.
    gesture_ended: bool,
    /// Ticks since the history last looked for an edit.
    ticks_since_record: u32,
}

/// What the interface saw since the last tick.
#[derive(Default)]
pub struct Input {
    /// Seconds since the last tick, for what runs on the interface's clock: the transport when
    /// there is no audio device, and the falling load meters.
    pub dt: f64,
    /// Seconds on a clock that only goes forward.
    pub time: f64,
    /// A button or finger is down: an edit may be in progress.
    pub pointer_down: bool,
    /// Escape went down.
    pub escape: bool,
    /// The keys that went down, for the key commands.
    pub keys: Presses,
    /// The keys as Musical Typing hears them.
    pub typed: Typed,
    /// Files dropped on the window that none of its windows took.
    pub dropped: Vec<PathBuf>,
}

/// What the meters show.
#[derive(Default)]
pub struct Levels {
    pub meters: Meters,
    /// The master's peaks for the control bar, when there is a source for them.
    pub master_peaks: Option<(f32, f32)>,
}

/// Commands that need the interface: a file dialog, or the updater.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Requests {
    pub file: Option<FileCmd>,
    pub midi: Option<MidiCmd>,
    /// File > Export > Score as MusicXML….
    pub export_score: bool,
    pub import: Option<ImportCmd>,
    /// File > Import > Audio File….
    pub import_audio: bool,
    /// File > Import > Other Projects….
    pub open_band: bool,
    /// Check for updates now.
    pub check_updates: bool,
}

/// What a tick leaves the interface to do.
#[derive(Default)]
pub struct Tick {
    pub levels: Levels,
    /// The presses of [`Input::keys`] that were used, and whether to claim the clipboard.
    pub keys: Dispatched,
    pub requests: Requests,
}

impl Session {
    /// A session on `project` with no devices and no recovery copies; the program adds what it
    /// has. `app_version` is what the control interface answers with.
    pub fn new(project: Project, app_version: &'static str) -> Self {
        Self {
            saved: content(&project),
            semaphore: Semaphore::new(app_version),
            tidemark: Tidemark::off(),
            history: History::new(&project),
            project,
            ui: ViewState::new(),
            sync: None,
            bounce: None,
            path: None,
            midi: None,
            midi_out: None,
            mtc_in: None,
            clock_in: ClockIn::default(),
            clock_follow: ClockFollower::default(),
            chase: Chase::default(),
            gesture_ended: false,
            ticks_since_record: 0,
        }
    }

    /// One whole tick. See the module for the other way, stage by stage.
    pub fn tick(&mut self, waker: &Waker, mut input: Input) -> Tick {
        self.poll_jobs(waker, input.pointer_down);
        if self.ui.chooser.is_some() {
            return self.tick_chooser(waker, &input);
        }
        // A Key Commands entry waiting for its key takes this tick's keys.
        let learning = self.ui.key_commands.is_capturing();
        let mut used = Vec::new();
        if learning {
            self.ui.key_commands.capture(&input.keys.pressed);
            used.extend(0..input.keys.pressed.len());
            input.keys.pressed.clear();
            input.typed.edges.clear();
        }
        self.import_all(&input.dropped, waker);
        let levels = self.drive(waker, input.dt);
        self.serve_remotes(waker, input.time, &levels.meters);
        self.feed_fx_tap();
        hosted_plugins::idle();
        self.after_panels(waker, input.pointer_down, input.escape, &input.typed);
        let check_updates = std::mem::take(&mut self.ui.update_check);
        self.forward_audition(waker);
        let mut keys = self.dispatch_keys(&input.keys);
        keys.taken.append(&mut used);
        let mut requests = self.take_requests();
        requests.check_updates = check_updates;
        self.start_queued_bounce();
        if std::mem::take(&mut self.ui.reveal_cmd) {
            self.reveal_project();
        }
        self.refresh_audio_info();
        self.apply_audio_request();
        self.follow_typing_track();
        self.write_due_recovery_copy(waker);
        self.record_edits(input.pointer_down, waker);
        Tick {
            levels,
            keys,
            requests,
        }
    }

    /// While the Project Chooser covers the window only the File commands work.
    fn tick_chooser(&mut self, waker: &Waker, input: &Input) -> Tick {
        let keys = self.dispatch_keys(&input.keys);
        self.sync_engine();
        self.drop_on_chooser(&input.dropped, waker);
        Tick {
            keys,
            requests: Requests {
                file: self.ui.file_cmd.take(),
                ..Requests::default()
            },
            ..Tick::default()
        }
    }

    /// Takes the results of the background jobs that change the song. The first stage of a
    /// tick, before anything is drawn.
    pub fn poll_jobs(&mut self, waker: &Waker, pointer_down: bool) {
        self.ui.has_path = self.path.is_some();
        let (p, s) = (&mut self.project, &mut self.ui);
        tracks_area::poll_normalize(waker, p, s);
        smart_tempo::poll(waker, p, s);
        flex_edit::poll(waker, pointer_down, p, s);
        aria_track::poll(waker, p, s);
        groove::poll(waker, p, s);
        groove_follow::poll(p, s);
    }

    /// Imports files, one after another.
    pub fn import_all(&mut self, paths: &[PathBuf], waker: &Waker) {
        for path in paths {
            self.import(path, waker);
        }
    }

    /// Files dropped on the Project Chooser go into the open project.
    pub fn drop_on_chooser(&mut self, paths: &[PathBuf], waker: &Waker) {
        if !paths.is_empty() {
            self.ui.chooser = None;
            self.import_all(paths, waker);
        }
    }

    /// Sends the engine what changed.
    pub fn sync_engine(&mut self) {
        if let Some(sync) = self.sync.as_mut() {
            sync.sync(&mut self.project);
        }
    }

    /// MIDI out and in, the engine, the transport and the meters.
    pub fn drive(&mut self, waker: &Waker, dt: f64) -> Levels {
        let panic = std::mem::take(&mut self.ui.midi_panic);
        if let Some(out) = self.midi_out.as_mut() {
            out.sync(&self.project);
            if panic {
                out.panic();
            }
        }
        self.follow_time_code(waker);
        self.follow_clock(waker);
        // Pattern and Drummer regions and Drum Machine pad tracks follow what they are made of.
        self.project.follow();
        let bouncing = self.bounce.is_some();
        low_latency::apply(&mut self.project, self.ui.low_latency, bouncing);
        if let Some(sync) = self.sync.as_mut() {
            sync.sync(&mut self.project);
            automation::tick(&mut self.project);
            groups::propagate(&mut self.project, &mut self.ui.group_watch);
            if sync.needs_retry() {
                waker.wake();
            }
            let load = sync.take_dsp_load();
            self.ui.cpu_load = load.max(self.ui.cpu_load - dt as f32 * 0.8);
            // The HD meter holds its peak for about a second, like the CPU meter.
            self.ui.hd_load = sync.disk_load().max(self.ui.hd_load - dt as f32 * 0.8);
            if sync.underruns() > 0 {
                self.ui.status = Some(i18n::trf(
                    "disk too slow: {} underruns",
                    &[&sync.underruns()],
                ));
            }
        } else if self.project.playing && !cfg!(target_arch = "wasm32") {
            // No audio device: fall back to the interface's clock.
            let map = self.project.tempo_map();
            self.project.position_beats = map.advance(self.project.position_beats, dt);
        }
        if self.project.playing {
            waker.wake_after(redraw::moving_interval());
        }
        let master_peaks = self.sync.as_mut().map(|s| s.master_peaks());
        let mut meters = match self.sync.as_mut() {
            Some(sync) => Meters {
                tracks: sync.track_meters(self.project.tracks.len()),
                reduction: sync.gain_reduction(self.project.tracks.len()),
                fx_input: sync.fx_inputs(self.project.tracks.len()),
                pitch: sync.pitches(self.project.tracks.len()),
                master_reduction: sync.master_fx_meters().0,
                master_fx_input: sync.master_fx_meters().1,
                master: sync.master_peaks(),
            },
            None => Meters::default(),
        };
        if let Some(sync) = self.sync.as_mut() {
            pre_fader::fill(&mut meters, sync, &self.ui);
        }
        self.ui
            .audio_rec
            .show_levels(&self.project, &mut meters.tracks);
        Levels {
            meters,
            master_peaks,
        }
    }

    /// The control interface and the Web Remote, with the meters the window shows.
    pub fn serve_remotes(&mut self, waker: &Waker, time: f64, meters: &Meters) {
        let (p, s) = (&mut self.project, &mut self.ui);
        self.semaphore.tick(waker, p, s, meters);
        web_remote::tick(waker, time, p, &mut s.remote, meters);
    }

    /// Takes what the engine measured for the effect windows that are open.
    pub fn feed_fx_tap(&mut self) {
        self.ui.fx_tap.update(self.sync.as_mut());
    }

    /// What follows the panels: what they asked to import or add, the jobs, the audio device,
    /// recording, the bounce and the notes played.
    pub fn after_panels(&mut self, waker: &Waker, pointer_down: bool, escape: bool, typed: &Typed) {
        for path in std::mem::take(&mut self.ui.open_paths) {
            self.import(&path, waker);
        }
        if let Some(path) = self.ui.loop_pick.take() {
            let bar = self
                .project
                .beats_to_bar(self.project.position_beats)
                .floor() as f32
                + 1.0;
            let target = loops::Target { track: None, bar };
            loops::place::add(&self.project, &mut self.ui, &path, target);
        }
        let cells_added = live::add::poll(&mut self.project, &mut self.ui, waker);
        live::feed::drive(
            &mut self.project,
            &mut self.ui,
            self.sync.as_mut().map(|s| &mut s.engine),
        );
        let movie_added = movie_jobs::poll(&mut self.project, &mut self.ui, waker, escape);
        let engine = self.sync.as_mut().map(|s| &mut s.engine);
        loops::preview::drive(&self.project, &mut self.ui, engine);
        if loops::place::poll(&mut self.project, &mut self.ui, waker, pointer_down)
            || movie_added
            || cells_added && !pointer_down
        {
            self.history.record(&self.project);
        }
        self.watch_audio(waker);
        self.record_audio(waker);
        self.run_bounce(waker, escape);
        self.play_and_record_midi(waker, typed);
    }

    /// Forwards the live notes (piano keys, note auditioning) to the engine. Notes on tracks
    /// past the engine's limit are silent, like the rest of those tracks. A rejected event
    /// stays queued (with everything after it, to keep On/Off order) and is retried on the
    /// next tick, so a Note Off is never lost.
    pub fn forward_audition(&mut self, waker: &Waker) {
        use crate::piano_roll::Audition;
        use prowave_engine::Command;
        let Some(sync) = self.sync.as_mut() else {
            self.ui.audition.clear();
            return;
        };
        let mut sent = 0;
        for ev in &self.ui.audition {
            let cmd = match *ev {
                Audition::On { track, .. } if usize::from(track) >= prowave_engine::MAX_TRACKS => {
                    None
                }
                Audition::On { pitch, vel, track } => Some(Command::NoteOn { pitch, vel, track }),
                Audition::Off { pitch } => Some(Command::NoteOff { pitch }),
                Audition::Control { track, .. }
                    if usize::from(track) >= prowave_engine::MAX_TRACKS =>
                {
                    None
                }
                Audition::Control {
                    track,
                    number,
                    value,
                } => Some(Command::LiveControl {
                    track,
                    number,
                    value,
                }),
            };
            if cmd.is_some_and(|cmd| !sync.engine.send(cmd)) {
                break;
            }
            sent += 1;
        }
        self.ui.audition.drain(..sent);
        if !self.ui.audition.is_empty() {
            waker.wake();
        }
    }

    /// Runs the key commands of the presses. A command that ran ends a gesture.
    pub fn dispatch_keys(&mut self, keys: &Presses) -> Dispatched {
        let done = dispatch::dispatch(&mut self.project, &mut self.ui, keys);
        if !done.taken.is_empty() {
            self.end_gesture();
        }
        done
    }

    /// Takes the queued commands that need the interface.
    pub fn take_requests(&mut self) -> Requests {
        let s = &mut self.ui;
        Requests {
            file: s.file_cmd.take(),
            midi: s.midi_cmd.take(),
            export_score: std::mem::take(&mut s.export_xml_cmd),
            import: s.import_cmd.take(),
            import_audio: std::mem::take(&mut s.import_audio_cmd),
            open_band: std::mem::take(&mut s.open_band_cmd),
            check_updates: false,
        }
    }

    /// The Audio tab shows the running output, its buffer size included, so it is read on each
    /// tick.
    pub fn refresh_audio_info(&mut self) {
        if self.ui.settings_tab == Some(crate::project_settings::SettingsTab::Audio) {
            self.ui.audio_info = self.sync.as_mut().map(|s| s.audio_info());
        }
    }

    /// Restarts the engine as Project Settings > Audio asked.
    pub fn apply_audio_request(&mut self) {
        if let Some(prefs) = self.ui.audio_request.take() {
            self.restart_audio(prefs);
        }
    }

    /// Tells Musical Typing which track it plays. Returns the track's name.
    pub fn follow_typing_track(&mut self) -> Option<String> {
        let track = self.project.tracks.get(self.project.selected_track);
        let name = track.map(|t| t.name.clone());
        let drum_kit = track.is_some_and(|t| {
            t.drums.is_some()
                || t.acoustic.is_some()
                || t.soundfont.as_ref().is_some_and(|sf| sf.bank == 128)
        });
        self.ui
            .typing
            .follow_track(name.as_ref().map(|_| self.project.selected_track), drum_kit);
        name
    }
}
