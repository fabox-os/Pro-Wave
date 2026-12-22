//! Where the song is, for a plug-in: its tempo, position, time signature, bar, loop and whether
//! it plays (Logic: what a tempo-synced delay, LFO or arpeggiator follows).
//!
//! The engine works the position out for the first frame of every block and hands it to
//! [`crate::Processor::set_position`] before the block. Each format is told in its own way: a
//! CLAP plug-in gets a transport event with the block (`clap.rs`), a VST3 plug-in its
//! `ProcessContext` (`vst3.rs`), and an Audio Unit asks for it through the host callbacks
//! (`au.rs`). A plug-in in a process of its own gets it in the shared memory with the block
//! (`sandbox.rs`).

/// The song's position at the first frame of a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SongPosition {
    pub playing: bool,
    pub recording: bool,
    /// Quarter notes from the start of the song.
    pub beat: f64,
    /// Seconds from the start of the song.
    pub seconds: f64,
    /// Beats (quarter notes) per minute.
    pub tempo: f64,
    /// The time signature, as 3/4 is (3, 4).
    pub sig_num: u32,
    pub sig_den: u32,
    /// Quarter notes from the start of the song to the start of the bar `beat` is in.
    pub bar_start: f64,
    /// That bar's number, the first bar being 0.
    pub bar_number: i32,
    /// The cycle (loop), in quarter notes, while it is on.
    pub cycle: Option<(f64, f64)>,
}

impl Default for SongPosition {
    /// Stopped at the start of a 4/4 song at 120 BPM.
    fn default() -> Self {
        Self {
            playing: false,
            recording: false,
            beat: 0.0,
            seconds: 0.0,
            tempo: 120.0,
            sig_num: 4,
            sig_den: 4,
            bar_start: 0.0,
            bar_number: 0,
            cycle: None,
        }
    }
}

/// How many 64-bit words a position takes in shared memory.
pub(crate) const WORDS: usize = 9;

impl SongPosition {
    /// The same position with every number a plug-in could choke on made sensible: finite
    /// times, a tempo from 1 to 999 BPM, a signature of 1 to 64 over a power of two, and a
    /// cycle whose end is after its start.
    pub fn sanitized(&self) -> Self {
        let finite = |x: f64, or: f64| if x.is_finite() { x } else { or };
        let den = if self.sig_den.is_power_of_two() && self.sig_den <= 64 {
            self.sig_den
        } else {
            4
        };
        let cycle = self.cycle.and_then(|(a, b)| {
            (a.is_finite() && b.is_finite() && b > a).then_some((a.max(0.0), b.max(0.0)))
        });
        Self {
            playing: self.playing,
            recording: self.recording,
            beat: finite(self.beat, 0.0).max(0.0),
            seconds: finite(self.seconds, 0.0).max(0.0),
            tempo: finite(self.tempo, 120.0).clamp(1.0, 999.0),
            sig_num: self.sig_num.clamp(1, 64),
            sig_den: den,
            bar_start: finite(self.bar_start, 0.0).max(0.0),
            bar_number: self.bar_number.max(0),
            cycle,
        }
    }

    /// Frames from the start of the song at `rate`.
    pub(crate) fn frames(&self, rate: f64) -> i64 {
        (self.seconds * rate).round() as i64
    }

    /// The seconds of a beat near this position, at this position's tempo.
    pub(crate) fn seconds_of(&self, beat: f64) -> f64 {
        (self.seconds + (beat - self.beat) * 60.0 / self.tempo).max(0.0)
    }

    /// Quarter notes in one bar of this signature.
    #[cfg(test)]
    pub(crate) fn bar_length(&self) -> f64 {
        f64::from(self.sig_num) * 4.0 / f64::from(self.sig_den.max(1))
    }

    /// The position as plain words, for shared memory.
    pub(crate) fn to_words(self) -> [u64; WORDS] {
        let (cycle_on, (a, b)) = match self.cycle {
            Some(c) => (true, c),
            None => (false, (0.0, 0.0)),
        };
        let flags =
            u64::from(self.playing) | (u64::from(self.recording) << 1) | (u64::from(cycle_on) << 2);
        [
            flags,
            self.beat.to_bits(),
            self.seconds.to_bits(),
            self.tempo.to_bits(),
            (u64::from(self.sig_num) << 32) | u64::from(self.sig_den),
            self.bar_start.to_bits(),
            u64::from(self.bar_number as u32),
            a.to_bits(),
            b.to_bits(),
        ]
    }

    /// A position from [`SongPosition::to_words`], made sensible again: the other process may
    /// have written anything.
    pub(crate) fn from_words(w: [u64; WORDS]) -> Self {
        let cycle_on = w[0] & 4 != 0;
        Self {
            playing: w[0] & 1 != 0,
            recording: w[0] & 2 != 0,
            beat: f64::from_bits(w[1]),
            seconds: f64::from_bits(w[2]),
            tempo: f64::from_bits(w[3]),
            sig_num: (w[4] >> 32) as u32,
            sig_den: w[4] as u32,
            bar_start: f64::from_bits(w[5]),
            bar_number: w[6] as u32 as i32,
            cycle: cycle_on.then(|| (f64::from_bits(w[7]), f64::from_bits(w[8]))),
        }
        .sanitized()
    }
}

/// A position that one thread writes and others read: the audio thread writes it once a block,
/// and an Audio Unit asks for it from inside its render, or from another thread (its window
/// drawing a tempo). A sequence number around the words (odd while they are written) lets a
/// reader tell it got a whole position, without a lock or an allocation on either side.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) struct SharedPosition {
    seq: std::sync::atomic::AtomicU32,
    words: [std::sync::atomic::AtomicU64; WORDS],
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl SharedPosition {
    pub(crate) fn new() -> Self {
        let words = SongPosition::default().to_words();
        Self {
            seq: std::sync::atomic::AtomicU32::new(0),
            words: words.map(std::sync::atomic::AtomicU64::new),
        }
    }

    /// Writes a position. One writer at a time.
    pub(crate) fn write(&self, pos: &SongPosition) {
        use std::sync::atomic::Ordering::{Relaxed, Release};
        let start = self.seq.load(Relaxed).wrapping_add(1);
        self.seq.store(start, Relaxed);
        // The marker must be seen before any of the words, which a release store alone does not
        // promise (later stores may move above it); a release fence does.
        std::sync::atomic::fence(Release);
        for (slot, word) in self.words.iter().zip(pos.to_words()) {
            slot.store(word, Relaxed);
        }
        self.seq.store(start.wrapping_add(1), Release);
    }

    /// The position last written, always a whole one. A write takes a few nanoseconds, so a
    /// reader that lands in the middle of one tries again; if the writer somehow never lets go
    /// for 1000 tries, the default position is returned (never a mix of two).
    pub(crate) fn read(&self) -> SongPosition {
        use std::sync::atomic::Ordering::{Acquire, Relaxed};
        let mut words = [0u64; WORDS];
        for _ in 0..1000 {
            let before = self.seq.load(Acquire);
            if !before.is_multiple_of(2) {
                std::hint::spin_loop();
                continue;
            }
            for (word, slot) in words.iter_mut().zip(&self.words) {
                *word = slot.load(Relaxed);
            }
            std::sync::atomic::fence(Acquire);
            if self.seq.load(Relaxed) == before {
                return SongPosition::from_words(words);
            }
        }
        SongPosition::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_position_is_read_whole() {
        let shared = SharedPosition::new();
        assert_eq!(shared.read(), SongPosition::default());
        let a = SongPosition {
            playing: true,
            beat: 12.5,
            seconds: 6.25,
            ..SongPosition::default()
        };
        shared.write(&a);
        assert_eq!(shared.read(), a);
        // A reader on another thread never sees half of one position and half of another.
        let b = SongPosition {
            recording: true,
            beat: 99.0,
            seconds: 49.5,
            tempo: 90.0,
            sig_num: 3,
            ..a
        };
        let shared = std::sync::Arc::new(shared);
        let writer = {
            let shared = std::sync::Arc::clone(&shared);
            std::thread::spawn(move || {
                for i in 0..20_000 {
                    shared.write(if i % 2 == 0 { &a } else { &b });
                }
            })
        };
        for _ in 0..20_000 {
            let got = shared.read();
            assert!(
                got == a || got == b || got == SongPosition::default(),
                "{got:?}"
            );
        }
        assert!(writer.join().is_ok());
    }

    fn sample() -> SongPosition {
        SongPosition {
            playing: true,
            recording: false,
            beat: 37.25,
            seconds: 18.625,
            tempo: 120.0,
            sig_num: 7,
            sig_den: 8,
            bar_start: 35.0,
            bar_number: 10,
            cycle: Some((32.0, 48.0)),
        }
    }

    #[test]
    fn words_carry_a_position_unchanged() {
        let p = sample();
        assert_eq!(SongPosition::from_words(p.to_words()), p);
        let stopped = SongPosition::default();
        assert_eq!(SongPosition::from_words(stopped.to_words()), stopped);
    }

    #[test]
    fn nonsense_is_made_sensible() {
        let p = SongPosition {
            beat: f64::NAN,
            seconds: -3.0,
            tempo: f64::INFINITY,
            sig_num: 0,
            sig_den: 6,
            bar_start: f64::NAN,
            bar_number: -4,
            cycle: Some((8.0, 2.0)),
            ..sample()
        }
        .sanitized();
        assert_eq!((p.beat, p.seconds, p.tempo), (0.0, 0.0, 120.0));
        assert_eq!(
            (p.sig_num, p.sig_den, p.bar_start, p.bar_number),
            (1, 4, 0.0, 0)
        );
        assert_eq!(p.cycle, None);
    }

    #[test]
    fn frames_seconds_and_bars() {
        let p = sample();
        assert_eq!(p.frames(48_000.0), 894_000);
        // Two quarter notes later at 120 BPM: one second.
        assert!((p.seconds_of(39.25) - 19.625).abs() < 1e-12);
        assert_eq!(p.bar_length(), 3.5);
    }
}
