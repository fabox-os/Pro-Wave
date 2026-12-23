//! The running audio engine: opening it as Project Settings > Audio says, restarting it on
//! another output, handing it the input it monitors, and starting it again when its audio
//! server (JACK or PipeWire) went away and came back.
use web_time::Instant;

/// What [`App::watch_audio`] remembers between frames.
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
