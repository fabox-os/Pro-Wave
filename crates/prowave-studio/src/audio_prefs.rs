//! The audio output the user chose in Project Settings > Audio (Logic Pro: Settings > Audio):
//! the output device, the I/O buffer size and the processing threads. Kept in `audio.txt`, next
//! to the recent projects, so the next start opens the same output.
use prowave_engine::available_threads;
use prowave_engine::MAX_THREADS;
use std::path::PathBuf;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering;

/// The smallest and largest buffer size a saved preference may ask for, in frames.
pub const MIN_BUFFER: u32 = 16;
pub const MAX_BUFFER: u32 = 8192;

/// The processing threads in force (0: Automatic), for the engines made from here on: the
/// live output's and the bounces'.
static THREADS_IN_FORCE: AtomicU32 = AtomicU32::new(0);

/// Puts the Processing Threads choice in force for the engines made after this.
pub fn put_threads_in_force(choice: Option<u32>) {
    THREADS_IN_FORCE.store(choice.unwrap_or(0), Ordering::Relaxed);
}

/// The processing threads an engine mixes with now.
pub fn threads_in_force() -> usize {
    let choice = THREADS_IN_FORCE.load(Ordering::Relaxed);
    threads_for((choice > 0).then_some(choice), available_threads())
}

/// What `choice` means on a machine that runs `cores` threads at once: Automatic takes them
/// all, and a number is never more than them.
pub fn threads_for(choice: Option<u32>, cores: usize) -> usize {
    choice.map_or(cores, |n| (n as usize).clamp(1, cores.max(1)))
}

/// What the user asked for. `None` means the system's default output device, and the device's
/// own default buffer size.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioPrefs {
    /// The output device's id (see `prowave_engine::OutputDevice::id`).
    pub device: Option<String>,
    /// The I/O buffer size in frames.
    pub buffer: Option<u32>,
    /// Monitor through Slipstream (one audio thread for the default output and its input; macOS,
    /// Windows and Linux). Off unless asked for.
    pub slipstream: bool,
    /// Logic's Processing Threads: how many threads mix, or `None` for Automatic (one per
    /// core). The mix is the same with any number.
    pub threads: Option<u32>,
}

impl AudioPrefs {
    /// The saved choice, or the defaults when nothing is saved (or the file cannot be read).
    pub fn load() -> Self {
        let text = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .unwrap_or_default();
        Self::parse(&text)
    }

    /// Best effort: a choice that cannot be saved is not worth interrupting the user for.
    pub fn save(&self) {
        let Some(file) = file() else { return };
        let result = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, self.to_text()));
        if let Err(e) = result {
            tracing::warn!("could not save the audio output choice: {e}");
        }
    }

    /// Reads `device=<id>`, `buffer=<frames>` and `threads=<n>` lines. Other lines, and a
    /// number that is not one, are ignored; a buffer size is kept within [`MIN_BUFFER`] and
    /// [`MAX_BUFFER`], the threads within 1 and [`MAX_THREADS`].
    pub fn parse(text: &str) -> Self {
        let mut prefs = Self::default();
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            if let Some(id) = line.strip_prefix("device=") {
                if !id.is_empty() {
                    prefs.device = Some(id.to_string());
                }
            } else if line.trim() == "slipstream=1" {
                prefs.slipstream = true;
            } else if let Some(n) = line.strip_prefix("buffer=") {
                if let Ok(n) = n.trim().parse::<u32>() {
                    prefs.buffer = Some(n.clamp(MIN_BUFFER, MAX_BUFFER));
                }
            } else if let Some(n) = line.strip_prefix("threads=") {
                if let Ok(n) = n.trim().parse::<u32>() {
                    prefs.threads = Some(n.clamp(1, MAX_THREADS as u32));
                }
            }
        }
        prefs
    }

    /// The file's text: one line per setting that is not the default.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        if let Some(id) = self
            .device
            .as_deref()
            .filter(|id| !id.contains(['\n', '\r']))
        {
            text.push_str(&format!("device={id}\n"));
        }
        if let Some(n) = self.buffer {
            text.push_str(&format!("buffer={n}\n"));
        }
        if self.slipstream {
            text.push_str("slipstream=1\n");
        }
        if let Some(n) = self.threads {
            text.push_str(&format!("threads={n}\n"));
        }
        text
    }

    /// The same choice with another output device. The buffer size is kept when `device` can
    /// take it (`range` is the device's buffer range, `None` when it does not say), else it
    /// goes back to the device's default.
    pub fn with_device(&self, device: Option<String>, range: Option<(u32, u32)>) -> Self {
        let buffer = self
            .buffer
            .filter(|n| prowave_engine::buffer_choices(range).contains(n));
        Self {
            device,
            buffer,
            ..self.clone()
        }
    }

    /// The same output with another buffer size (`None`: the device's default).
    pub fn with_buffer(&self, buffer: Option<u32>) -> Self {
        Self {
            buffer,
            ..self.clone()
        }
    }

    /// The same output mixed by another number of threads (`None`: Automatic).
    pub fn with_threads(&self, threads: Option<u32>) -> Self {
        Self {
            threads,
            ..self.clone()
        }
    }

    /// Whether `other` asks for the same output as this choice, so that going from one to the
    /// other needs no new engine.
    pub fn same_output(&self, other: &Self) -> bool {
        self.with_threads(other.threads) == *other
    }

    /// The same output with Slipstream on or off.
    pub fn with_slipstream(&self, slipstream: bool) -> Self {
        Self {
            slipstream,
            ..self.clone()
        }
    }
}

/// `<config folder>/prowave/audio.txt`.
fn file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("audio.txt"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn prefs(device: Option<&str>, buffer: Option<u32>) -> AudioPrefs {
        AudioPrefs {
            device: device.map(str::to_string),
            buffer,
            slipstream: false,
            threads: None,
        }
    }

    #[test]
    fn slipstream_is_off_unless_saved() {
        assert!(!AudioPrefs::parse("device=x\n").slipstream);
        let on = AudioPrefs::default().with_slipstream(true);
        assert_eq!(on.to_text(), "slipstream=1\n");
        assert!(AudioPrefs::parse(&on.to_text()).slipstream);
        assert!(on.with_buffer(Some(64)).slipstream);
        assert!(!on.with_slipstream(false).slipstream);
    }

    #[test]
    fn a_saved_choice_reads_back_the_same() {
        for p in [
            prefs(None, None),
            prefs(Some("coreaudio:BuiltInSpeakers"), None),
            prefs(None, Some(128)),
            prefs(Some("wasapi:{0.0.0.00000000}.{abc}|x=y"), Some(32)),
        ] {
            assert_eq!(AudioPrefs::parse(&p.to_text()), p);
        }
    }

    #[test]
    fn junk_lines_and_bad_numbers_are_ignored() {
        let text = "hello\n\
                    device=Speakers\n\
                    buffer=abc\n\
                    buffer=\n\
                    colour=blue\n\
                    =nothing\n\
                    device=\n";
        assert_eq!(AudioPrefs::parse(text), prefs(Some("Speakers"), None));
        assert_eq!(AudioPrefs::parse(""), prefs(None, None));
    }

    #[test]
    fn the_buffer_is_kept_within_the_saved_limits() {
        assert_eq!(AudioPrefs::parse("buffer=1").buffer, Some(MIN_BUFFER));
        assert_eq!(AudioPrefs::parse("buffer=999999").buffer, Some(MAX_BUFFER));
        assert_eq!(AudioPrefs::parse("buffer=99999999999999").buffer, None);
        assert_eq!(AudioPrefs::parse("buffer=64\r\n").buffer, Some(64));
    }

    #[test]
    fn a_new_device_keeps_the_buffer_only_when_it_supports_it() {
        let p = prefs(None, Some(256));
        assert_eq!(
            p.with_device(Some("b".into()), Some((32, 1024))).buffer,
            Some(256)
        );
        assert_eq!(
            p.with_device(Some("b".into()), Some((32, 128))).buffer,
            None,
            "256 is not in 32..=128"
        );
        assert_eq!(p.with_device(None, None).buffer, Some(256), "unknown range");
    }

    #[test]
    fn the_processing_threads_are_automatic_unless_saved() {
        // A file from before the setting.
        let old = AudioPrefs::parse("device=Speakers\nbuffer=128\n");
        assert_eq!(old.threads, None);
        let two = old.with_threads(Some(2));
        assert_eq!(two.to_text(), "device=Speakers\nbuffer=128\nthreads=2\n");
        assert_eq!(AudioPrefs::parse(&two.to_text()), two);
        assert_eq!(two.with_threads(None).to_text(), old.to_text());
        assert_eq!(two.with_buffer(Some(64)).threads, Some(2));
        assert_eq!(two.with_device(None, None).threads, Some(2));
        assert!(two.same_output(&old) && !two.same_output(&old.with_buffer(Some(64))));
    }

    #[test]
    fn a_hostile_thread_count_is_kept_within_limits() {
        assert_eq!(AudioPrefs::parse("threads=0").threads, Some(1));
        assert_eq!(
            AudioPrefs::parse("threads=4000000000").threads,
            Some(MAX_THREADS as u32)
        );
        assert_eq!(AudioPrefs::parse("threads=99999999999999").threads, None);
        assert_eq!(AudioPrefs::parse("threads=-3").threads, None);
        assert_eq!(AudioPrefs::parse("threads=two").threads, None);
    }

    #[test]
    fn automatic_takes_every_core_and_a_number_never_more() {
        assert_eq!(threads_for(None, 8), 8);
        assert_eq!(threads_for(Some(3), 8), 3);
        assert_eq!(threads_for(Some(12), 4), 4);
        assert_eq!(threads_for(Some(0), 4), 1);
    }

    #[test]
    fn a_new_buffer_keeps_the_device() {
        let p = prefs(Some("a"), None).with_buffer(Some(512));
        assert_eq!(p, prefs(Some("a"), Some(512)));
        assert_eq!(p.with_buffer(None), prefs(Some("a"), None));
    }
}
