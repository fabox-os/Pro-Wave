//! The notes and controllers an instrument plays: MIDI messages placed inside a block.
//!
//! Channel 1 is the track's own. A note on channel 2 to 16 is a note with expression of its
//! own, as MPE has it: the channel's pitch bend (±48 semitones), pressure and controller 74
//! belong to that note. A format that can tell its plug-in so does; for the others
//! [`MidiEvent::flattened`] plays the note on channel 1 without them.

/// The most messages handed to a plug-in in one block; later ones are dropped.
pub const MAX_EVENTS: usize = 256;

/// The bend range of a member channel in semitones: the MPE default.
pub(crate) const MEMBER_BEND_RANGE: f64 = 48.0;
/// The controller that carries a note's timbre (brightness) in MPE.
pub(crate) const TIMBRE: u8 = 74;

/// A MIDI channel message at a sample offset inside the next block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MidiEvent {
    /// The frame of the block at which it happens.
    pub offset: u32,
    /// Status byte and two data bytes (the second is 0 when the message has one).
    pub data: [u8; 3],
}

impl MidiEvent {
    pub fn note_on(offset: u32, channel: u8, key: u8, velocity: u8) -> Self {
        Self::new(offset, [0x90 | (channel & 15), key & 127, velocity & 127])
    }

    pub fn note_off(offset: u32, channel: u8, key: u8) -> Self {
        Self::new(offset, [0x80 | (channel & 15), key & 127, 0])
    }

    pub fn control(offset: u32, channel: u8, number: u8, value: u8) -> Self {
        Self::new(offset, [0xB0 | (channel & 15), number & 127, value & 127])
    }

    pub fn new(offset: u32, data: [u8; 3]) -> Self {
        Self { offset, data }
    }

    /// The message's kind (the high half of the status byte: 0x90 note on, 0xB0 control...).
    pub fn kind(&self) -> u8 {
        self.data[0] & 0xF0
    }

    pub fn channel(&self) -> u8 {
        self.data[0] & 0x0F
    }

    /// A note on (a note on with velocity 0 is a note off, so it is not one).
    pub fn is_note_on(&self) -> bool {
        self.kind() == 0x90 && self.data[2] > 0
    }

    pub fn is_note_off(&self) -> bool {
        self.kind() == 0x80 || (self.kind() == 0x90 && self.data[2] == 0)
    }

    /// Pitch bend, channel pressure or controller 74: on a member channel, a note's expression.
    pub(crate) fn is_expression(&self) -> bool {
        matches!(self.kind(), 0xD0 | 0xE0) || (self.kind() == 0xB0 && self.data[1] == TIMBRE)
    }

    /// For a plug-in that takes no per-note expression: a member channel's message goes to
    /// channel 1, and its expression (which would move every note there) goes nowhere.
    pub(crate) fn flattened(mut self) -> Option<Self> {
        if self.channel() == 0 {
            return Some(self);
        }
        if self.is_expression() {
            return None;
        }
        self.data[0] &= 0xF0;
        Some(self)
    }

    /// The message as one word (offset in the high half), to cross a process boundary.
    pub(crate) fn to_word(self) -> u64 {
        let [s, a, b] = self.data;
        (u64::from(self.offset) << 32) | u64::from(u32::from_le_bytes([s, a, b, 0]))
    }

    pub(crate) fn from_word(word: u64) -> Self {
        let [s, a, b, _] = (word as u32).to_le_bytes();
        Self::new((word >> 32) as u32, [s, a, b])
    }
}

/// The messages waiting for the next block: a fixed list, so that queuing one never allocates.
pub(crate) struct Events {
    list: [MidiEvent; MAX_EVENTS],
    len: usize,
}

impl Default for Events {
    fn default() -> Self {
        Self {
            list: [MidiEvent::default(); MAX_EVENTS],
            len: 0,
        }
    }
}

impl Events {
    /// Adds a message. Offsets never go back: one earlier than the last takes the last's, so
    /// that the list stays in time order, as every format wants.
    pub(crate) fn push(&mut self, mut event: MidiEvent) {
        if self.len == MAX_EVENTS {
            return;
        }
        if let Some(last) = self.list[..self.len].last() {
            event.offset = event.offset.max(last.offset);
        }
        self.list[self.len] = event;
        self.len += 1;
    }

    /// The messages of a block of `frames` frames: one past its end happens at its last frame.
    pub(crate) fn block(&mut self, frames: usize) -> &[MidiEvent] {
        let last = frames.saturating_sub(1) as u32;
        for event in &mut self.list[..self.len] {
            event.offset = event.offset.min(last);
        }
        &self.list[..self.len]
    }

    pub(crate) fn clear(&mut self) {
        self.len = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_crosses_as_one_word() {
        let event = MidiEvent::new(1023, [0xB3, 64, 127]);
        assert_eq!(MidiEvent::from_word(event.to_word()), event);
    }

    #[test]
    fn a_note_on_with_no_velocity_is_a_note_off() {
        assert!(MidiEvent::note_on(0, 0, 60, 0).is_note_off());
        assert!(MidiEvent::note_on(0, 0, 60, 1).is_note_on());
    }

    #[test]
    fn without_per_note_expression_a_member_note_plays_on_channel_one() {
        let note = MidiEvent::note_on(3, 4, 60, 100);
        assert_eq!(note.flattened(), Some(MidiEvent::note_on(3, 0, 60, 100)));
        for data in [[0xE4, 0, 96], [0xD4, 100, 0], [0xB4, TIMBRE, 3]] {
            assert_eq!(MidiEvent::new(0, data).flattened(), None);
        }
        // The track's own wheel and controllers stay.
        let bend = MidiEvent::new(0, [0xE0, 0, 96]);
        assert_eq!(bend.flattened(), Some(bend));
    }

    #[test]
    fn the_list_stays_in_time_order_inside_the_block() {
        let mut events = Events::default();
        events.push(MidiEvent::note_on(100, 0, 60, 90));
        events.push(MidiEvent::note_off(3, 0, 60));
        events.push(MidiEvent::note_on(5000, 0, 62, 90));
        let offsets: Vec<u32> = events.block(128).iter().map(|e| e.offset).collect();
        assert_eq!(offsets, [100, 100, 127]);
        events.clear();
        assert!(events.block(128).is_empty());
    }

    #[test]
    fn a_full_list_drops_what_comes_after() {
        let mut events = Events::default();
        for i in 0..MAX_EVENTS + 9 {
            events.push(MidiEvent::note_on(0, 0, (i % 128) as u8, 1));
        }
        assert_eq!(events.block(64).len(), MAX_EVENTS);
    }
}
