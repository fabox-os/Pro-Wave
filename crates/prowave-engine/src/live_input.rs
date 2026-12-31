//! Live notes from a MIDI keyboard, stamped with the time they were played, straight to the
//! engine.
//!
//! A note that goes by the app's interface thread (and its frame, up to a sixtieth of a second
//! apart) and then by [`crate::Command`], which the engine takes at the start of its next block,
//! sounds late by a different amount each time. Here the thread that receives the MIDI message
//! stamps it with [`clock_us`] and puts it on a queue of its own ([`LiveSender`]); the engine
//! reads the queue at the start of each block and starts each note on the frame its stamp falls
//! on in the block *before*: every note is heard one block late, the same one block late, and the
//! space between notes is as it was played. A note that arrives after its block began (the engine
//! was busy, or stalled) is started on the first frame instead, never lost.
//!
//! [`clock_us`] counts microseconds from the first time anything asked it, in one clock for the
//! whole program, so the thread that stamps a note and the audio callback that places it agree.
//!
//! The queue holds [`LIVE_QUEUE`] events; one that does not fit is refused (`push` says so) and
//! the caller sends the note by [`crate::Command`] instead.
use rtrb::{Consumer, Producer, RingBuffer};

/// Events the queue holds.
pub const LIVE_QUEUE: usize = 256;

/// Microseconds since this was first called (by any thread): one monotonic clock for the whole
/// program.
pub fn clock_us() -> u64 {
    // A browser build has no clock to read (`Instant::now` would panic); it plays no live notes.
    #[cfg(target_arch = "wasm32")]
    return 0;
    #[cfg(not(target_arch = "wasm32"))]
    clock_us_native()
}

#[cfg(not(target_arch = "wasm32"))]
fn clock_us_native() -> u64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static BASE: OnceLock<Instant> = OnceLock::new();
    BASE.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// What was played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveKind {
    On { pitch: u8, vel: u8 },
    Off { pitch: u8 },
}

/// A note played at `stamp_us` ([`clock_us`]) for `track`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveEvent {
    pub stamp_us: u64,
    pub track: u16,
    pub kind: LiveKind,
}

/// The sending end, for the thread that receives MIDI.
pub struct LiveSender(Producer<LiveEvent>);

impl LiveSender {
    /// Queues `event`. `false`: the queue is full and the event was not taken.
    pub fn push(&mut self, event: LiveEvent) -> bool {
        self.0.push(event).is_ok()
    }
}

/// The engine's end: the queue, and the events of the block being played with the frame each
/// starts on.
pub(crate) struct LiveReceiver {
    rx: Consumer<LiveEvent>,
    pending: Vec<(u32, LiveEvent)>,
    next: usize,
    /// When the block before began ([`clock_us`]); 0 until there has been one.
    prev_block_us: u64,
}

/// A queue: the end for the MIDI thread, and the engine's.
pub(crate) fn live_queue() -> (LiveSender, LiveReceiver) {
    let (tx, rx) = RingBuffer::new(LIVE_QUEUE);
    (
        LiveSender(tx),
        LiveReceiver {
            rx,
            pending: Vec::with_capacity(LIVE_QUEUE),
            next: 0,
            prev_block_us: 0,
        },
    )
}

impl LiveReceiver {
    /// Takes what is queued for the block that begins at `now_us` and has `frames` frames at
    /// `rate`, each event placed in the block before (see the module's text). The events that
    /// were not yet used from the last block are dropped: there are none unless the block was
    /// cut short. No allocation.
    pub(crate) fn begin_block(&mut self, now_us: u64, frames: usize, rate: f32) {
        self.pending.clear();
        self.next = 0;
        let last = frames.saturating_sub(1) as u64;
        let mut prev = self.prev_block_us;
        if prev == 0 {
            // The first block: the one before it is as long as this one.
            prev = now_us.saturating_sub((frames as f64 / f64::from(rate) * 1.0e6) as u64);
        }
        let mut floor = 0u64;
        while self.pending.len() < LIVE_QUEUE {
            let Ok(event) = self.rx.pop() else {
                break;
            };
            let late = event.stamp_us.saturating_sub(prev);
            let frame = ((late as f64 * f64::from(rate) / 1.0e6) as u64).clamp(floor, last);
            // Events stay in the order they were played, whatever their stamps came to.
            floor = frame;
            self.pending.push((frame as u32, event));
        }
        self.prev_block_us = now_us;
    }

    /// The next event whose frame has come (`frame` of the block), if there is one.
    #[inline]
    pub(crate) fn due(&mut self, frame: usize) -> Option<LiveEvent> {
        let (at, event) = *self.pending.get(self.next)?;
        if at as usize > frame {
            return None;
        }
        self.next += 1;
        Some(event)
    }

    /// Sets when the block before began, for tests that place events exactly.
    #[cfg(test)]
    pub(crate) fn set_prev_block_us(&mut self, us: u64) {
        self.prev_block_us = us;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(stamp_us: u64, pitch: u8) -> LiveEvent {
        LiveEvent {
            stamp_us,
            track: 0,
            kind: LiveKind::On { pitch, vel: 100 },
        }
    }

    #[test]
    fn an_event_lands_on_the_frame_its_stamp_is_after_the_block_before() {
        let (mut tx, mut rx) = live_queue();
        rx.set_prev_block_us(10_000);
        // 48 kHz: 2 ms is 96 frames, 5 ms is 240.
        assert!(tx.push(on(12_000, 60)));
        assert!(tx.push(on(15_000, 61)));
        rx.begin_block(20_000, 512, 48_000.0);
        assert_eq!(
            rx.pending.iter().map(|(f, _)| *f).collect::<Vec<_>>(),
            [96, 240]
        );
        assert_eq!(rx.due(95), None);
        assert_eq!(
            rx.due(96).map(|e| e.kind),
            Some(LiveKind::On {
                pitch: 60,
                vel: 100
            })
        );
        assert_eq!(rx.due(200), None);
        assert_eq!(
            rx.due(511).map(|e| e.kind),
            Some(LiveKind::On {
                pitch: 61,
                vel: 100
            })
        );
        assert_eq!(rx.due(511), None);
    }

    #[test]
    fn a_late_event_starts_on_the_first_frame_and_a_far_one_on_the_last() {
        let (mut tx, mut rx) = live_queue();
        rx.set_prev_block_us(1_000_000);
        assert!(tx.push(on(500_000, 60)));
        assert!(tx.push(on(5_000_000, 61)));
        rx.begin_block(1_010_000, 480, 48_000.0);
        let frames: Vec<u32> = rx.pending.iter().map(|(f, _)| *f).collect();
        assert_eq!(frames, [0, 479]);
    }

    #[test]
    fn events_keep_their_order_even_when_their_stamps_do_not() {
        let (mut tx, mut rx) = live_queue();
        rx.set_prev_block_us(10_000);
        assert!(tx.push(on(14_000, 60)));
        // Stamped earlier than the one before: it is not put ahead of it.
        assert!(tx.push(on(11_000, 61)));
        rx.begin_block(20_000, 512, 48_000.0);
        let frames: Vec<u32> = rx.pending.iter().map(|(f, _)| *f).collect();
        assert_eq!(frames, [192, 192]);
        assert_eq!(rx.due(192).map(|e| e.stamp_us), Some(14_000));
        assert_eq!(rx.due(192).map(|e| e.stamp_us), Some(11_000));
    }

    #[test]
    fn the_first_block_places_events_as_if_the_block_before_were_as_long() {
        let (mut tx, mut rx) = live_queue();
        // 10 ms blocks at 48 kHz: 480 frames. The block before began at 90 ms.
        assert!(tx.push(on(95_000, 60)));
        rx.begin_block(100_000, 480, 48_000.0);
        assert_eq!(rx.pending[0].0, 240);
        assert_eq!(rx.prev_block_us, 100_000);
    }

    #[test]
    fn a_full_queue_refuses_and_a_block_takes_what_there_is_without_growing() {
        let (mut tx, mut rx) = live_queue();
        let capacity = rx.pending.capacity();
        for i in 0..LIVE_QUEUE {
            assert!(tx.push(on(i as u64, 60)), "{i}");
        }
        assert!(!tx.push(on(1, 60)), "full");
        rx.begin_block(1_000, 128, 48_000.0);
        assert_eq!(rx.pending.len(), LIVE_QUEUE);
        assert_eq!(rx.pending.capacity(), capacity, "no allocation");
        // The queue is empty again.
        assert!(tx.push(on(2, 60)));
    }

    #[test]
    fn the_clock_only_goes_forward() {
        let a = clock_us();
        let b = clock_us();
        assert!(b >= a);
    }
}
