//! The running audio engine: opening it as Project Settings > Audio says, restarting it on
//! another output, handing it the input it monitors, and starting it again when its audio
//! server (JACK or PipeWire) went away and came back.
use crate::audio_prefs::{self, AudioPrefs};
use crate::engine_sync::EngineSync;
use crate::session::Session;
use crate::waker::Waker;
use crate::{i18n, midi_out};
use prowave_engine::{Command, Engine, EngineError, InputFeed, PIPEWIRE_DEVICE};
use std::time::{Duration, Instant};

/// What [`Session::watch_audio`] remembers between ticks.
#[derive(Default)]
pub struct Watch {
    /// The server went away: when a new engine is tried next.
    pub retry: Option<Instant>,
    /// The output is JACK's but the recording comes from another input, which monitoring then
    /// hears too, in place of what JACK's callback brings.
    pub other_input: bool,
}

impl Watch {
    /// Whether the server is gone: its message stays up until it is back.
    pub fn server_is_away(&self) -> bool {
        self.retry.is_some()
    }
}

/// How often a server that went away is looked for.
const RETRY: Duration = Duration::from_secs(2);

/// Starts the engine as the choice says, mixing with the processing threads it asks for.
fn start_engine(prefs: &AudioPrefs) -> Result<Engine, EngineError> {
    let mut engine = start_output(prefs)?;
    mix_with(&mut engine, prefs.threads);
    Ok(engine)
}

/// Gives `engine`, and every engine made from now on, the Processing Threads choice.
fn mix_with(engine: &mut Engine, choice: Option<u32>) {
    audio_prefs::put_threads_in_force(choice);
    engine.set_processing_threads(audio_prefs::threads_in_force());
}

/// Starts the output: on Slipstream when asked for (macOS, Windows and Linux, default output),
/// falling back to the usual way if that cannot start.
fn start_output(prefs: &AudioPrefs) -> Result<Engine, EngineError> {
    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    if prefs.slipstream && prefs.device.is_none() {
        match Engine::start_slipstream(prefs.buffer) {
            Ok(engine) => return Ok(engine),
            Err(e) => tracing::warn!("Slipstream could not start ({e}); using the usual output"),
        }
    }
    Engine::start_on(prefs.device.as_deref(), prefs.buffer)
}

/// Opens the output the saved choice asks for. A saved device that is gone, or will not start,
/// gives the system's default output instead; the flag tells the caller that happened.
pub fn open_output(prefs: &AudioPrefs) -> Result<(Engine, bool), EngineError> {
    match start_engine(prefs) {
        Ok(engine) => Ok((engine, false)),
        Err(e) if prefs.device.is_some() => {
            tracing::warn!("saved audio output failed ({e}); using the system default");
            let mut engine = Engine::start_on(None, prefs.buffer)?;
            mix_with(&mut engine, prefs.threads);
            Ok((engine, true))
        }
        Err(e) => Err(e),
    }
}

/// The MIDI sender for one engine: it plays the engine's note, time code and clock queues out
/// on the project's ports.
pub fn start_midi_out(sync: &mut EngineSync) -> Option<midi_out::MidiOut> {
    sync.take_midi_out()
        .zip(sync.take_mtc_out())
        .zip(sync.take_clock_out())
        .map(|((notes, mtc), clock)| {
            midi_out::MidiOut::start(midi_out::Queues { notes, mtc, clock })
        })
}

impl Session {
    /// Project Settings > Audio chose another output device or buffer size: the engine restarts
    /// on it. Playback stops and the playhead stays where it was; the MIDI sender and the audio
    /// input are started again on the new engine. Refused while recording or bouncing. If the
    /// new output cannot be opened, the current one keeps playing.
    pub fn restart_audio(&mut self, prefs: AudioPrefs) {
        if prefs == self.ui.audio_prefs {
            return;
        }
        // The threads change under the running output, without stopping it.
        if prefs.same_output(&self.ui.audio_prefs) {
            match self.sync.as_mut() {
                Some(sync) => mix_with(&mut sync.engine, prefs.threads),
                // No output now: the next engine takes the choice.
                None => audio_prefs::put_threads_in_force(prefs.threads),
            }
            self.ui.audio_prefs = prefs;
            self.ui.audio_prefs.save();
            return;
        }
        if self.bounce.is_some() || self.ui.rec.active() || self.ui.audio_rec.active() {
            self.ui.status = Some(
                i18n::tr("Stop the recording or the bounce before changing the audio output.")
                    .to_string(),
            );
            return;
        }
        let engine = match start_engine(&prefs) {
            Ok(engine) => engine,
            Err(e) => {
                tracing::warn!("audio output change refused: {e}");
                self.ui.status = Some(i18n::trf(
                    "Cannot use that audio output: {}. The current output keeps playing.",
                    &[&e],
                ));
                return;
            }
        };
        self.adopt_engine(engine);
        self.ui.audio_watch.retry = None;
        self.ui.audio_buffer_range = prowave_engine::buffer_range(prefs.device.as_deref());
        self.ui.audio_prefs = prefs;
        self.ui.audio_prefs.save();
    }

    /// The transport stops and the playhead stays where it was.
    fn halt_transport(&mut self) {
        if self.project.playing {
            if let Some(old) = self.sync.as_mut() {
                self.project.position_beats = old.engine.state().position_beats;
            }
            self.project.playing = false;
            self.project.counting_in = false;
        }
    }

    /// Plays through `engine` from now on. It starts stopped, so the transport stops too.
    fn adopt_engine(&mut self, engine: Engine) {
        self.halt_transport();
        // The MIDI sender goes first: its Drop ends its thread before the old engine is dropped.
        self.midi_out = None;
        let mut sync = EngineSync::new(engine, &self.project);
        self.midi_out = start_midi_out(&mut sync);
        // Dropping the old engine stops its stream.
        let _ = self.sync.replace(sync);
        self.ui.live.engine_changed();
        // The monitoring feed of an open input went to the old engine: the input is opened again.
        self.ui.audio_rec.forget_input();
        self.ui.audio_info = self.sync.as_mut().map(|s| s.audio_info());
        self.ui.audition.clear();
    }

    /// Once a tick, before the recorder: notices a server that went away, starts the sound
    /// again when it is back, and keeps the input on the output's server.
    pub(crate) fn watch_audio(&mut self, waker: &Waker) {
        let now = Instant::now();
        if self.sync.as_ref().is_some_and(|s| s.engine.is_lost()) {
            // A recording in progress ends here, with what it has.
            self.halt_transport();
            self.project.recording = false;
            self.midi_out = None;
            self.sync = None;
            self.ui.live.engine_changed();
            self.ui.audio_info = None;
            self.ui.audio_rec.wait_for_input();
            self.ui.audio_watch.retry = Some(now + RETRY);
            self.ui.status = Some(
                i18n::tr(
                    "The audio server stopped. Pro Wave starts the sound again when it is back.",
                )
                .to_string(),
            );
        } else if self.ui.audio_watch.retry.is_some_and(|at| now >= at) {
            match start_engine(&self.ui.audio_prefs) {
                Ok(engine) => {
                    self.adopt_engine(engine);
                    self.ui.audio_watch.retry = None;
                    self.ui.status = Some(
                        i18n::tr("The audio server is back: the sound has started again.")
                            .to_string(),
                    );
                }
                Err(e) => {
                    tracing::debug!("no audio server yet: {e}");
                    self.ui.audio_watch.retry = Some(now + RETRY);
                }
            }
        }
        if self.ui.audio_watch.retry.is_some() {
            waker.wake_after(RETRY);
        }
        if let Some(sync) = self.sync.as_ref() {
            self.ui.mixer.inputs.follow(sync.engine.native_device());
        }
        let inputs = &self.ui.mixer.inputs;
        let other = inputs.on_jack() && inputs.effective() != Some(prowave_engine::JACK_DEVICE);
        let idle = !self.ui.rec.active() && !self.ui.audio_rec.active();
        if other != self.ui.audio_watch.other_input && idle {
            self.ui.audio_watch.other_input = other;
            // Back on JACK's own inputs: only a new engine brings their monitoring back.
            if !other && inputs.on_jack() {
                match start_engine(&self.ui.audio_prefs) {
                    Ok(engine) => self.adopt_engine(engine),
                    Err(e) => tracing::warn!("could not restart the audio output: {e}"),
                }
            }
        }
    }

    /// Gives the engine the live input it monitors. On a callback that carries the input too
    /// (Slipstream, JACK) that is the engine's own, and `recorder` (on another clock) is
    /// dropped instead of replacing it.
    pub(crate) fn feed_input(&mut self, mut recorder: Option<Box<InputFeed>>) {
        let other = self.ui.audio_watch.other_input;
        let from_pipewire = self.ui.audio_rec.input_id() == Some(PIPEWIRE_DEVICE);
        let Some(sync) = self.sync.as_mut() else {
            return;
        };
        // PipeWire in and out run in one graph: monitoring need not keep a margin for drift.
        if from_pipewire && sync.engine.native_device() == Some(PIPEWIRE_DEVICE) {
            if let Some(feed) = recorder.as_mut() {
                feed.same_graph();
            }
        }
        let feed = match sync.engine.take_slipstream_feed() {
            Some(own) if !other => Some(own),
            None if sync.engine.is_slipstream() && !other => None,
            _ => recorder,
        };
        if let Some(feed) = feed {
            sync.engine.send(Command::SetInput(Some(feed)));
        }
    }
}
