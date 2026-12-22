//! Hosted instrument plug-ins (CLAP, VST3, Audio Unit) as a track's software instrument
//! (Logic: a third-party Audio Unit in the Instrument slot).
//!
//! Like an effect ([`crate::BlockEffect`]) a plug-in works on blocks and the engine on frames:
//! [`InstrumentSlot`] gathers the notes and controllers of [`PLUGIN_BLOCK`] frames with their
//! frame, renders them as one block and plays it one block later. That is [`PLUGIN_BLOCK`]
//! samples of latency, which delay compensation makes up for.

use crate::plugin::{HostPosition, Moves, PLUGIN_BLOCK};
use crate::soundfont::PITCH_BEND_CONTROL;
use prowave_instruments::PRESSURE;

/// An instrument plug-in, as the engine sees it: MIDI in, stereo out. Every method is called
/// on the audio thread and must not allocate or block for long.
pub trait BlockInstrument: Send {
    /// A MIDI channel message at frame `offset` of the block [`BlockInstrument::process`] gets
    /// next.
    fn midi(&mut self, offset: u32, message: [u8; 3]);

    /// Automation: parameter `index` goes to `norm` (0..1 along its range) at frame `offset`
    /// of the block [`BlockInstrument::process`] gets next.
    fn param(&mut self, _offset: u32, _index: usize, _norm: f32) {}

    /// Where the song is at that block's first frame.
    fn set_position(&mut self, _pos: &HostPosition) {}

    /// Renders one block of [`PLUGIN_BLOCK`] frames into `left` and `right`, which come in
    /// silent.
    fn process(&mut self, left: &mut [f32], right: &mut [f32]);

    /// Clears the plug-in's memory (tails, filters).
    fn reset(&mut self) {}

    /// See [`crate::BlockEffect::set_offline`].
    fn set_offline(&mut self, _offline: bool) {}
}

/// The audio thread's side of a hosted instrument.
pub(crate) struct InstrumentSlot {
    /// `None` for a plug-in that could not be loaded: the track is silent.
    plugin: Option<Box<dyn BlockInstrument>>,
    left: [f32; PLUGIN_BLOCK],
    right: [f32; PLUGIN_BLOCK],
    /// The frame of the block being gathered (and of the last block being played).
    pos: usize,
    /// The keys that are down, one bit each.
    held: u128,
    /// The values automation last gave the parameters.
    moves: Moves,
    clock: HostPosition,
    rate: f32,
    /// Frames rendered since `clock` was told.
    since: u32,
    block_start: HostPosition,
}

impl InstrumentSlot {
    pub(crate) fn new(plugin: Option<Box<dyn BlockInstrument>>) -> Self {
        Self {
            plugin,
            left: [0.0; PLUGIN_BLOCK],
            right: [0.0; PLUGIN_BLOCK],
            pos: 0,
            held: 0,
            moves: Moves::NONE,
            clock: HostPosition::default(),
            rate: 48_000.0,
            since: 0,
            block_start: HostPosition::default(),
        }
    }

    /// Where the song is at the first frame the engine renders next, and at what rate.
    pub(crate) fn set_clock(&mut self, clock: &HostPosition, rate: f32) {
        self.clock = *clock;
        self.rate = rate;
        self.since = 0;
    }

    pub(crate) fn set_offline(&mut self, offline: bool) {
        if let Some(p) = self.plugin.as_mut() {
            p.set_offline(offline);
        }
    }

    fn send(&mut self, message: [u8; 3]) {
        let offset = self.pos as u32;
        if let Some(p) = self.plugin.as_mut() {
            p.midi(offset, message);
        }
    }

    /// Automation moves a parameter from the frame being gathered on. Allocation free.
    pub(crate) fn set_param(&mut self, index: usize, norm: f32) {
        let norm = norm.clamp(0.0, 1.0);
        let Some(p) = self.plugin.as_mut() else {
            return;
        };
        if u16::try_from(index).map_or(true, |i| self.moves.tell(self.pos, i, norm)) {
            p.param(self.pos as u32, index, norm);
        }
    }

    pub(crate) fn note_on(&mut self, pitch: u8, vel: u8) {
        let pitch = pitch.min(127);
        self.held |= 1 << pitch;
        self.send([0x90, pitch, vel.clamp(1, 127)]);
    }

    pub(crate) fn note_off(&mut self, pitch: u8) {
        let pitch = pitch.min(127);
        self.held &= !(1 << pitch);
        self.send([0x80, pitch, 0]);
    }

    /// A controller as [`crate::SfPlayer::control`] takes it.
    pub(crate) fn control(&mut self, number: u8, value: u16) {
        let low = value.min(127) as u8;
        match number {
            0..=127 => self.send([0xB0, number, low]),
            PITCH_BEND_CONTROL => {
                let bend = value.min(16_383);
                self.send([0xE0, (bend & 0x7f) as u8, (bend >> 7) as u8]);
            }
            PRESSURE => self.send([0xD0, low, 0]),
            _ => {}
        }
    }

    /// Releases every held key, then says "all notes off" for a plug-in that counts for
    /// itself.
    pub(crate) fn all_notes_off(&mut self) {
        while self.held != 0 {
            let pitch = self.held.trailing_zeros() as u8;
            self.note_off(pitch);
        }
        self.send([0xB0, 123, 0]);
    }

    /// The next stereo frame.
    #[inline]
    pub(crate) fn render(&mut self) -> (f32, f32) {
        let out = (self.left[self.pos], self.right[self.pos]);
        if self.pos == 0 {
            self.block_start = self.clock.advanced(self.since, self.rate);
        }
        self.since = self.since.saturating_add(1);
        self.pos += 1;
        if self.pos == PLUGIN_BLOCK {
            self.pos = 0;
            self.left.fill(0.0);
            self.right.fill(0.0);
            if let Some(p) = self.plugin.as_mut() {
                p.set_position(&self.block_start);
                p.process(&mut self.left, &mut self.right);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Puts a 1.0 at the frame of every note-on and keeps the last messages, without
    /// allocating.
    #[derive(Default)]
    struct Clicker {
        clicks: u128,
        log: std::sync::Arc<Log>,
    }

    #[derive(Default)]
    struct Log {
        count: std::sync::atomic::AtomicUsize,
        messages: [std::sync::atomic::AtomicU32; 16],
        /// Parameter moves, as frame and hundredths, two to a word.
        moved: std::sync::atomic::AtomicUsize,
        moves: [std::sync::atomic::AtomicU32; 16],
    }

    impl Log {
        fn all(&self) -> Vec<[u8; 3]> {
            use std::sync::atomic::Ordering::Relaxed;
            (0..self.count.load(Relaxed).min(16))
                .map(|i| {
                    let w = self.messages[i].load(Relaxed);
                    [(w >> 16) as u8, (w >> 8) as u8, w as u8]
                })
                .collect()
        }
    }

    impl BlockInstrument for Clicker {
        fn param(&mut self, offset: u32, _index: usize, norm: f32) {
            use std::sync::atomic::Ordering::Relaxed;
            let at = self.log.moved.fetch_add(1, Relaxed);
            if let Some(slot) = self.log.moves.get(at) {
                slot.store((offset << 16) | (norm * 100.0) as u32, Relaxed);
            }
        }

        fn midi(&mut self, offset: u32, message: [u8; 3]) {
            use std::sync::atomic::Ordering::Relaxed;
            if message[0] == 0x90 {
                self.clicks |= 1 << offset;
            }
            let at = self.log.count.fetch_add(1, Relaxed);
            if let Some(slot) = self.log.messages.get(at) {
                let [a, b, c] = message.map(u32::from);
                slot.store((a << 16) | (b << 8) | c, Relaxed);
            }
        }

        fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
            for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
                if self.clicks >> i & 1 == 1 {
                    *l = 1.0;
                    *r = 1.0;
                }
            }
            self.clicks = 0;
        }
    }

    #[test]
    fn a_note_sounds_one_block_after_its_frame() {
        let mut slot = InstrumentSlot::new(Some(Box::<Clicker>::default()));
        let mut heard = Vec::new();
        for frame in 0..PLUGIN_BLOCK * 3 {
            if frame == 37 || frame == PLUGIN_BLOCK + 5 {
                slot.note_on(60, 100);
            }
            heard.push(slot.render().0);
        }
        let at: Vec<usize> = (0..heard.len()).filter(|i| heard[*i] != 0.0).collect();
        assert_eq!(at, [PLUGIN_BLOCK + 37, 2 * PLUGIN_BLOCK + 5]);
    }

    #[test]
    fn controllers_and_all_notes_off_become_midi() {
        let clicker = Clicker::default();
        let log = clicker.log.clone();
        let mut slot = InstrumentSlot::new(Some(Box::new(clicker)));
        slot.note_on(60, 100);
        slot.note_on(64, 90);
        slot.note_off(64);
        slot.control(1, 300);
        slot.control(PITCH_BEND_CONTROL, 8192);
        slot.control(PRESSURE, 5);
        slot.all_notes_off();
        assert_eq!(
            log.all(),
            [
                [0x90, 60, 100],
                [0x90, 64, 90],
                [0x80, 64, 0],
                [0xB0, 1, 127],
                [0xE0, 0, 64],
                [0xD0, 5, 0],
                [0x80, 60, 0],
                [0xB0, 123, 0],
            ]
        );
    }

    #[test]
    fn automation_reaches_the_instrument_at_its_frame() {
        use std::sync::atomic::Ordering::Relaxed;
        let clicker = Clicker::default();
        let log = clicker.log.clone();
        let mut slot = InstrumentSlot::new(Some(Box::new(clicker)));
        for i in 0..PLUGIN_BLOCK {
            if i % 16 == 5 {
                slot.set_param(0, if i < 60 { 0.25 } else { 0.75 });
            }
            slot.render();
        }
        let moves: Vec<(u32, u32)> = (0..log.moved.load(Relaxed))
            .map(|i| log.moves[i].load(Relaxed))
            .map(|w| (w >> 16, w & 0xffff))
            .collect();
        assert_eq!(moves, [(5, 25), (21, 25), (69, 75)]);
    }

    #[test]
    fn a_slot_without_its_plug_in_is_silent() {
        let mut slot = InstrumentSlot::new(None);
        slot.note_on(60, 100);
        assert!((0..PLUGIN_BLOCK * 2).all(|_| slot.render() == (0.0, 0.0)));
    }

    #[test]
    fn the_hosted_instrument_does_not_allocate() {
        let mut slot = InstrumentSlot::new(Some(Box::<Clicker>::default()));
        assert_no_alloc::assert_no_alloc(|| {
            slot.set_clock(&HostPosition::default(), 48_000.0);
            for i in 0..PLUGIN_BLOCK * 4 {
                if i % 50 == 0 {
                    slot.note_on(60, 100);
                    slot.control(1, 3);
                    slot.set_param(3, 0.5);
                    slot.all_notes_off();
                }
                slot.render();
            }
        });
    }
}
