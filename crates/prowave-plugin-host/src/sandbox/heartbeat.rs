//! The plug-in process's heartbeat, watched while nothing plays: a plug-in whose main thread
//! is stuck (an endless loop in loading a preset, say) answers no request again, though no
//! audio block shows it.

use std::time::{Duration, Instant};

/// How long the count may stand still. Long, because loading a large library is main-thread
/// work too.
const STOPPED: Duration = Duration::from_secs(15);

/// What was last seen of one process's count.
#[derive(Default)]
pub(super) struct Heartbeat {
    /// The count, and when it was first seen.
    seen: Option<(u32, Instant)>,
}

impl Heartbeat {
    /// Whether the count has stood still for [`STOPPED`] over the looks at it, the last one
    /// being `beats` at `now`. While `excused`, standing still is not counted.
    pub(super) fn stopped(&mut self, beats: u32, excused: bool, now: Instant) -> bool {
        match self.seen {
            _ if excused => self.seen = None,
            Some((count, since)) if count == beats => {
                if now.duration_since(since) >= STOPPED {
                    self.seen = None;
                    return true;
                }
            }
            _ => self.seen = Some((beats, now)),
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_count_that_stands_still_long_enough_stops() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut beat = Heartbeat::default();
        assert!(!beat.stopped(1, false, at(0)));
        assert!(!beat.stopped(2, false, at(60)), "it moved");
        assert!(!beat.stopped(2, false, at(74)));
        assert!(beat.stopped(2, false, at(75)));
        // Told once; the process's successor starts afresh.
        assert!(!beat.stopped(2, false, at(76)));
    }

    #[test]
    fn an_open_window_is_an_excuse() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut beat = Heartbeat::default();
        assert!(!beat.stopped(5, false, at(0)));
        assert!(!beat.stopped(5, true, at(100)));
        // The wait starts again when the window is gone.
        assert!(!beat.stopped(5, false, at(101)));
        assert!(beat.stopped(5, false, at(120)));
    }
}
