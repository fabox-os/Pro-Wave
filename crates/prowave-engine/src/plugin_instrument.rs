//! Hosted instrument plug-ins (CLAP, VST3, Audio Unit) as a track's software instrument
//! (Logic: a third-party Audio Unit in the Instrument slot).
//!
//! Like an effect ([`crate::BlockEffect`]) a plug-in works on blocks and the engine on frames:
//! [`InstrumentSlot`] gathers the notes and controllers of [`PLUGIN_BLOCK`] frames with their
//! frame, renders them as one block and plays it one block later. That is [`PLUGIN_BLOCK`]
//! samples of latency, which delay compensation makes up for.
//!
//! A multi-output instrument's further pairs are played beside it (`plugin_outputs.rs`).
//!
//! Per-note expression is told as MPE tells it: a note of member channel 2 to 16 is played on
//! that channel, with the channel's pitch bend (±48 semitones), pressure and controller 74.

use crate::plugin::{HostPosition, Moves, PLUGIN_BLOCK};
use crate::plugin_outputs::Outputs;
use crate::soundfont::PITCH_BEND_CONTROL;
use prowave_instruments::{NoteExpression, PRESSURE};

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

    /// The stereo outputs it has beyond the main one. Asked once, when it is given to the
    /// engine.
    fn extra_outputs(&self) -> usize {
        0
    }

    /// The bus extra pair `pair` plays into, or 0: nothing hears it.
    fn extra_bus(&self, _pair: usize) -> u16 {
        0
    }

    /// Extra pair `pair` of the block [`BlockInstrument::process`] rendered last, into
    /// buffers that come in silent.
    fn extra_output(&mut self, _pair: usize, _left: &mut [f32], _right: &mut [f32]) {}

    /// Clears the plug-in's memory (tails, filters).
    fn reset(&mut self) {}

    /// See [`crate::BlockEffect::set_offline`].
    fn set_offline(&mut self, _offline: bool) {}
}

/// The bend range of a member channel in semitones: the MPE default.
const MEMBER_RANGE: f32 = 48.0;
/// A member channel nothing has moved: bend (14 bits), pressure and controller 74.
const UNTOUCHED: [u16; 3] = [8192, 0, 64];

/// A note's expression as the three MIDI values that carry it.
fn midi_values(e: NoteExpression) -> [u16; 3] {
    let bend = (8192.0 + e.bend / MEMBER_RANGE * 8192.0).round();
    [
        bend.clamp(0.0, 16_383.0) as u16,
        (e.pressure * 127.0).round().clamp(0.0, 127.0) as u16,
        (e.timbre * 63.0 + 64.0).round().clamp(0.0, 127.0) as u16,
    ]
}

/// The audio thread's side of a hosted instrument.
pub(crate) struct InstrumentSlot {
    /// `None` for a plug-in that could not be loaded: the track is silent.
    plugin: Option<Box<dyn BlockInstrument>>,
    left: [f32; PLUGIN_BLOCK],
    right: [f32; PLUGIN_BLOCK],
    extra: Outputs,
    /// The frame of the block being gathered (and of the last block being played).
    pos: usize,
    /// The keys that are down on each channel, one bit each.
    held: [u128; 16],
    /// The expression last sent on each member channel.
    expression: [[u16; 3]; 16],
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
        let extra = Outputs::new(plugin.as_deref());
        Self {
            plugin,
            extra,
            left: [0.0; PLUGIN_BLOCK],
            right: [0.0; PLUGIN_BLOCK],
            pos: 0,
            held: [0; 16],
            expression: [UNTOUCHED; 16],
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
        self.press(0, pitch, vel);
    }

    /// Releases a note of the track's own channel.
    pub(crate) fn note_off(&mut self, pitch: u8) {
        self.lift(0, pitch);
    }

    /// A note of MPE member channel `chan` (1 to 15), with its expression.
    pub(crate) fn note_on_member(&mut self, pitch: u8, vel: u8, chan: u8, e: NoteExpression) {
        let chan = chan.min(15);
        self.express(chan, e);
        self.press(chan, pitch, vel);
    }

    pub(crate) fn note_off_member(&mut self, pitch: u8, chan: u8) {
        self.lift(chan.min(15), pitch);
    }

    /// New expression for member channel `chan`: what changed of it is sent.
    pub(crate) fn express(&mut self, chan: u8, e: NoteExpression) {
        let Some(sent) = self
            .expression
            .get_mut(usize::from(chan))
            .filter(|_| chan > 0)
        else {
            return;
        };
        let values = midi_values(e);
        let before = std::mem::replace(sent, values);
        let [bend, pressure, timbre] = values;
        if bend != before[0] {
            self.send([0xE0 | chan, (bend & 0x7f) as u8, (bend >> 7) as u8]);
        }
        if pressure != before[1] {
            self.send([0xD0 | chan, pressure as u8, 0]);
        }
        if timbre != before[2] {
            self.send([0xB0 | chan, 74, timbre as u8]);
        }
    }

    fn press(&mut self, chan: u8, pitch: u8, vel: u8) {
        let pitch = pitch.min(127);
        self.held[usize::from(chan)] |= 1 << pitch;
        self.send([0x90 | chan, pitch, vel.clamp(1, 127)]);
    }

    fn lift(&mut self, chan: u8, pitch: u8) {
        let pitch = pitch.min(127);
        self.held[usize::from(chan)] &= !(1 << pitch);
        self.send([0x80 | chan, pitch, 0]);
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
        for chan in 0..16u8 {
            while self.held[usize::from(chan)] != 0 {
                let pitch = self.held[usize::from(chan)].trailing_zeros() as u8;
                self.lift(chan, pitch);
            }
        }
        self.send([0xB0, 123, 0]);
    }

    /// What the further outputs sent to the buses in the frame rendered last.
    pub(crate) fn extra_frames(&self) -> impl Iterator<Item = (u16, f32, f32)> + '_ {
        self.extra.frames()
    }

    /// The next stereo frame.
    #[inline]
    pub(crate) fn render(&mut self) -> (f32, f32) {
        let out = (self.left[self.pos], self.right[self.pos]);
        self.extra.step(self.pos);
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
                self.extra.take(p.as_mut());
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

    /// Its second output pair says 2 to the left and 3 to the right, to the bus it is given.
    struct Splitter(std::sync::Arc<std::sync::atomic::AtomicU16>);

    impl BlockInstrument for Splitter {
        fn midi(&mut self, _offset: u32, _message: [u8; 3]) {}
        fn process(&mut self, _left: &mut [f32], _right: &mut [f32]) {}
        fn extra_outputs(&self) -> usize {
            2
        }
        fn extra_bus(&self, pair: usize) -> u16 {
            if pair == 1 {
                self.0.load(std::sync::atomic::Ordering::Relaxed)
            } else {
                0
            }
        }
        fn extra_output(&mut self, pair: usize, left: &mut [f32], right: &mut [f32]) {
            left.fill(pair as f32 + 1.0);
            right.fill(pair as f32 + 2.0);
        }
    }

    #[test]
    fn a_further_output_plays_into_its_bus_with_the_instruments_delay() {
        let bus = std::sync::Arc::new(std::sync::atomic::AtomicU16::new(7));
        let mut slot = InstrumentSlot::new(Some(Box::new(Splitter(bus.clone()))));
        let mut frames = |n: usize| -> Vec<Vec<(u16, f32, f32)>> {
            (0..n)
                .map(|_| {
                    slot.render();
                    slot.extra_frames().collect()
                })
                .collect()
        };
        let first = frames(PLUGIN_BLOCK);
        assert!(first.iter().all(Vec::is_empty), "nothing is rendered yet");
        let second = frames(PLUGIN_BLOCK);
        assert!(second.iter().all(|f| f == &[(7, 2.0, 3.0)]), "{second:?}");
        // The routing is asked at every block; a pair without a bus is not heard.
        bus.store(0, std::sync::atomic::Ordering::Relaxed);
        frames(PLUGIN_BLOCK);
        assert!(frames(PLUGIN_BLOCK).iter().all(Vec::is_empty));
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
    fn a_member_notes_expression_is_told_on_its_channel() {
        let clicker = Clicker::default();
        let log = clicker.log.clone();
        let mut slot = InstrumentSlot::new(Some(Box::new(clicker)));
        let lifted = NoteExpression {
            bend: 24.0,
            pressure: 1.0,
            timbre: 1.0,
        };
        slot.note_on_member(60, 90, 2, lifted);
        // Nothing moved, so nothing is said again; then one of the three moves.
        slot.express(2, lifted);
        slot.express(
            2,
            NoteExpression {
                pressure: 0.0,
                ..lifted
            },
        );
        // A note that has not been bent or pressed needs nothing said before it.
        slot.note_on_member(64, 90, 3, NoteExpression::default());
        slot.note_off_member(60, 2);
        slot.all_notes_off();
        assert_eq!(
            log.all(),
            [
                [0xE2, 0, 96],
                [0xD2, 127, 0],
                [0xB2, 74, 127],
                [0x92, 60, 90],
                [0xD2, 0, 0],
                [0x93, 64, 90],
                [0x82, 60, 0],
                [0x83, 64, 0],
                [0xB0, 123, 0],
            ]
        );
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
                    slot.note_on_member(64, 90, 3, NoteExpression::default());
                    slot.express(
                        3,
                        NoteExpression {
                            bend: 1.0,
                            pressure: 0.5,
                            timbre: -0.5,
                        },
                    );
                    slot.all_notes_off();
                }
                slot.render();
            }
        });
        let bus = std::sync::Arc::new(std::sync::atomic::AtomicU16::new(1));
        let mut slot = InstrumentSlot::new(Some(Box::new(Splitter(bus))));
        assert_no_alloc::assert_no_alloc(|| {
            for _ in 0..PLUGIN_BLOCK * 3 {
                slot.render();
                assert!(slot.extra_frames().count() <= 1);
            }
        });
    }
}
