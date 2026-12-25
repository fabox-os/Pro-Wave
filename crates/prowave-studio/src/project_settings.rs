//! The Project Settings window (Logic Pro: File > Project Settings): one tab each for General,
//! Synchronization, Metronome, Recording, Tuning, Audio and MIDI.
//!
//! Every control changes something the project or the engine really uses:
//! - General: the project's name.
//! - Synchronization: the SMPTE frame rate and start time, and the MIDI Time Code ports (the
//!   same entries as the right-click menu of the SMPTE time).
//! - Metronome: the click's volume and whether the first beat of a bar clicks higher.
//! - Recording: the bars of count-in before recording.
//! - Tuning: the reference pitch of software instruments, A4 = 427 to 453 Hz.
//! - Audio: the output device and the I/O buffer size the engine plays on, with the latency
//!   they give (applied at once: the engine restarts on the choice). Inputs are still chosen on
//!   each audio track. One page, as the Devices page of Logic Pro's Settings > Audio.
//! - MIDI: which MIDI input plays live notes.

use crate::audio_prefs::{threads_for, AudioPrefs};
use crate::i18n::tr;
use crate::ViewState;

/// The longest project name the window accepts.
pub const MAX_NAME_CHARS: usize = 128;

/// The choice that plays on `device` (`None`: the system's default), keeping the buffer size
/// when that device takes it.
pub fn device_choice(prefs: &AudioPrefs, device: Option<String>) -> AudioPrefs {
    let range = prowave_engine::buffer_range(device.as_deref());
    prefs.with_device(device, range)
}

/// The output device in use, as its pop-up names it.
pub fn device_text(s: &ViewState) -> String {
    let chosen = s.audio_prefs.device.as_deref();
    chosen
        .and_then(|id| s.audio_devices.iter().find(|d| d.id == id))
        .map_or_else(|| tr("System Default").to_string(), |d| d.name.clone())
}

/// The I/O buffer size in use, as its pop-up names it: the size chosen, or else the one the
/// engine runs at.
pub fn buffer_text(s: &ViewState) -> String {
    let running = s.audio_info.as_ref().and_then(|i| i.buffer_frames);
    let effective = s.audio_prefs.buffer.or(running);
    effective.map_or_else(|| tr("Default").to_string(), |n| n.to_string())
}

/// The processing threads in use, as their pop-up names them. A number saved on a larger
/// machine shows as the threads that run here.
pub fn threads_text(s: &ViewState, cores: usize) -> String {
    s.audio_prefs.threads.map_or_else(
        || tr("Automatic").to_string(),
        |n| threads_for(Some(n), cores).to_string(),
    )
}

/// The Audio tab reads the system's outputs when it is opened, not every frame. Returns
/// whether the lists were read now.
pub fn follow_audio_tab(s: &mut ViewState) -> bool {
    let open = s.settings_tab == Some(SettingsTab::Audio);
    let opened = open && !s.audio_tab_open;
    if opened {
        s.refresh_audio_list();
    }
    s.audio_tab_open = open;
    opened
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Synchronization,
    Metronome,
    Recording,
    Tuning,
    Audio,
    Midi,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 7] = [
        Self::General,
        Self::Synchronization,
        Self::Metronome,
        Self::Recording,
        Self::Tuning,
        Self::Audio,
        Self::Midi,
    ];

    /// The tab a menu entry opens ("Metronome…" opens the Metronome tab).
    pub fn from_menu(label: &str) -> Option<Self> {
        Some(match label {
            "General…" => Self::General,
            "Synchronization…" => Self::Synchronization,
            "Metronome…" => Self::Metronome,
            "Recording…" => Self::Recording,
            "Tuning…" => Self::Tuning,
            "Audio…" => Self::Audio,
            "MIDI…" => Self::Midi,
            _ => return None,
        })
    }

    pub fn title(self) -> String {
        match self {
            Self::General => tr("General"),
            Self::Synchronization => tr("Synchronization"),
            Self::Metronome => tr("Metronome"),
            Self::Recording => tr("Recording"),
            Self::Tuning => tr("Tuning"),
            Self::Audio => tr("Audio"),
            Self::Midi => tr("MIDI"),
        }
        .to_string()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
