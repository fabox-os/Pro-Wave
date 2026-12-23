//! Which audio input Pro Wave records from (Logic Pro: Settings > Audio > Input Device).
use prowave_engine::input_devices;
use prowave_engine::InputInfo;
use prowave_engine::JACK_DEVICE;
use std::path::PathBuf;

/// The audio input device of this computer that Pro Wave records from. It belongs to the
/// computer, not to a project. `default()` never touches the disk (used by tests);
/// [`InputChoice::load`] is the real, remembered one.
#[derive(Default)]
pub struct InputChoice {
    /// The list as of the last [`InputChoice::refresh`].
    pub devices: Vec<InputInfo>,
    /// The chosen device's id; `None` is the system's default input.
    pub device: Option<String>,
    /// The output is one of our JACK or PipeWire clients: "the default input" is then the
    /// same server's.
    follow: Option<&'static str>,
    changed: bool,
    file: Option<PathBuf>,
}

impl InputChoice {
    pub fn load() -> Self {
        let file = crate::recent_files::config_dir().map(|d| d.join("audio-input"));
        let device = file
            .as_deref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|text| text.trim().to_string())
            .filter(|id| !id.is_empty());
        Self {
            device,
            file,
            ..Self::default()
        }
    }

    /// Asks the system for the inputs (this can take a moment, so not on every frame).
    pub fn refresh(&mut self) {
        self.devices = input_devices();
    }

    /// Records from `device` from now on, and remembers it. Best effort: a choice that cannot
    /// be saved is not worth interrupting the user for.
    pub fn pick(&mut self, device: Option<String>) {
        if device == self.device {
            return;
        }
        self.device = device;
        self.changed = true;
        let Some(file) = &self.file else { return };
        let result = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(file, self.device.as_deref().unwrap_or_default()));
        if let Err(e) = result {
            tracing::warn!("could not save the audio input: {e}");
        }
    }

    /// The output now goes through `server` (`None`: not through one of our clients).
    pub fn follow(&mut self, server: Option<&'static str>) {
        if server != self.follow {
            self.follow = server;
            self.changed |= self.device.is_none();
        }
    }

    /// The device to record from; `None` is the system's default input.
    pub fn effective(&self) -> Option<&str> {
        self.device.as_deref().or(self.follow)
    }

    /// The output is JACK's, whose callback also brings JACK's own inputs.
    pub fn on_jack(&self) -> bool {
        self.follow == Some(JACK_DEVICE)
    }

    /// Whether the choice or the server changed since the last call.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// How many inputs the chosen device has, for the track's Input menu.
    pub fn channels(&self) -> u16 {
        let chosen = self.devices.iter().find(|d| match self.effective() {
            Some(id) => d.id == id,
            None => d.is_default,
        });
        chosen
            .or(self.devices.first())
            .map_or(2, |d| d.channels)
            .min(prowave_engine::MAX_INPUT_CHANNELS as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_engine::PIPEWIRE_DEVICE;

    #[test]
    fn the_default_input_follows_the_output_s_server() {
        let mut choice = InputChoice::default();
        assert_eq!(choice.effective(), None);
        choice.follow(Some(JACK_DEVICE));
        assert!(choice.take_changed() && choice.on_jack());
        assert_eq!(choice.effective(), Some(JACK_DEVICE));
        choice.follow(Some(JACK_DEVICE));
        assert!(!choice.take_changed(), "the same server again");
        choice.pick(Some(PIPEWIRE_DEVICE.into()));
        assert_eq!(choice.effective(), Some(PIPEWIRE_DEVICE), "a pick wins");
        assert!(choice.take_changed());
        choice.follow(None);
        assert!(!choice.take_changed(), "the pick stays where it was");
        choice.pick(None);
        assert_eq!(choice.effective(), None);
    }

    #[test]
    fn the_channels_of_the_chosen_device_or_of_the_default() {
        let info = |id: &str, channels, is_default| InputInfo {
            id: id.into(),
            name: id.into(),
            channels,
            is_default,
        };
        let mut c = InputChoice {
            devices: vec![info("a", 2, true), info("b", 8, false)],
            ..InputChoice::default()
        };
        assert_eq!(c.channels(), 2);
        c.pick(Some("b".into()));
        assert_eq!(c.channels(), 8);
        c.pick(Some("gone".into()));
        assert_eq!(c.channels(), 2, "a device that left");
        assert_eq!(
            InputChoice::default().channels(),
            2,
            "before the first look"
        );
    }

    #[test]
    fn a_new_device_reopens_the_input_only_when_it_changed() {
        let mut c = InputChoice::default();
        c.pick(None);
        assert!(!c.take_changed(), "the same choice");
        c.pick(Some("b".into()));
        assert!(c.take_changed());
    }
}
