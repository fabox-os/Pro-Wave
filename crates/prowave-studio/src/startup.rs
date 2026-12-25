//! What a program gives its new [`Session`] when it starts: the audio and MIDI devices, the
//! recovery copies and the user's settings. A test or a measuring run takes only part of it.
use crate::audio_engine;
use crate::audio_prefs::AudioPrefs;
use crate::engine_sync::EngineSync;
use crate::i18n::{tr, trf};
use crate::session::Session;
use crate::tidemark::Tidemark;
use crate::waker::Waker;
use crate::{control_bar, customize_toolbar, keys, low_latency, midi_in, mtc_in};
use crate::{quick_access, recent_files, recording_delay};

impl Session {
    /// Opens the audio output the user chose, with the MIDI output that goes with it if
    /// `midi_out`. Without an output, or when another one stands in, the status line says so.
    pub fn start_audio(&mut self, midi_out: bool) {
        let prefs = AudioPrefs::load();
        match audio_engine::open_output(&prefs) {
            Ok((engine, fell_back)) => {
                if fell_back {
                    self.ui.status = Some(
                        tr("The saved output device is not available; using the system default")
                            .to_string(),
                    );
                }
                let mut sync = EngineSync::new(engine, &self.project);
                if midi_out {
                    self.midi_out = audio_engine::start_midi_out(&mut sync);
                }
                self.sync = Some(sync);
            }
            Err(err) => {
                tracing::warn!("audio disabled: {err}");
                self.ui.status = Some(trf("No sound: {}. Check your audio device.", &[&err]));
            }
        }
        self.ui.audio_prefs = prefs;
    }

    /// Recovery copies, the MIDI keyboard and the time code input.
    pub fn start_inputs(&mut self, waker: Waker) {
        self.tidemark = Tidemark::start();
        self.midi = Some(midi_in::MidiIn::new());
        self.mtc_in = Some(mtc_in::MtcIn::new(waker));
    }

    /// The settings the program works with, as they were saved.
    pub fn load_settings(&mut self) {
        self.ui.low_latency = low_latency::LowLatency::load();
        self.ui.recording_delay = recording_delay::RecordingDelay::load();
        self.ui.quick_access = quick_access::QuickAccess::load();
    }

    /// What the user left behind: recent projects, the interface size and their key commands.
    pub fn load_user_state(&mut self) {
        self.ui.recent = recent_files::Recent::load();
        self.ui.ui_scale = crate::ui_scale::load();
        self.ui.toolbar = customize_toolbar::load();
        self.ui.lcd_mode = control_bar::LcdMode::load();
        keys::load_saved();
    }
}
