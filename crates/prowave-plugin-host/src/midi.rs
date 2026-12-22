//! The notes and controllers an instrument plays: MIDI messages placed inside a block.

/// The most messages handed to a plug-in in one block; later ones are dropped.
pub const MAX_EVENTS: usize = 256;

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
