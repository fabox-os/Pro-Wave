//! The MIDI messages sent to a port.

/// The raw MIDI message for a note.
pub fn message(on: bool, channel: u8, pitch: u8, vel: u8) -> [u8; 3] {
    let status = if on { 0x90 } else { 0x80 };
    [
        status | (channel.clamp(1, 16) - 1),
        pitch.min(127),
        vel.min(127),
    ]
}

/// The raw MIDI message for a controller change (the sustain pedal is controller 64).
pub fn controller_message(channel: u8, number: u8, value: u8) -> [u8; 3] {
    [
        0xb0 | (channel.clamp(1, 16) - 1),
        number.min(127),
        value.min(127),
    ]
}

/// The pitch bend message of a channel: the value is 14 bits, the least significant 7 first.
pub fn pitch_bend_message(channel: u8, value: u16) -> [u8; 3] {
    let v = value.min(16383);
    [
        0xe0 | (channel.clamp(1, 16) - 1),
        (v & 0x7f) as u8,
        (v >> 7) as u8,
    ]
}

/// The channel pressure message of a channel.
pub fn channel_pressure_message(channel: u8, value: u16) -> [u8; 2] {
    [0xd0 | (channel.clamp(1, 16) - 1), value.min(127) as u8]
}

/// The polyphonic key pressure message of one key.
pub fn key_pressure_message(channel: u8, pitch: u8, value: u8) -> [u8; 3] {
    [
        0xa0 | (channel.clamp(1, 16) - 1),
        pitch.min(127),
        value.min(127),
    ]
}

/// The longest System Exclusive message the sender will hold back (a longer one is dropped).
pub(super) const MAX_SYSEX: usize = 4096;

/// The messages that select a sound on a channel: Bank Select (controllers 0 and 32, the most
/// and least significant 7 bits of the bank) when there is a bank, then Program Change.
pub fn program_messages(channel: u8, program: Option<u8>, bank: Option<u16>) -> Vec<Vec<u8>> {
    let ch = channel.clamp(1, 16) - 1;
    let mut out = Vec::new();
    if let Some(bank) = bank {
        let bank = bank.min(16383);
        out.push(vec![0xb0 | ch, 0, ((bank >> 7) & 0x7f) as u8]);
        out.push(vec![0xb0 | ch, 32, (bank & 0x7f) as u8]);
    }
    if let Some(program) = program {
        out.push(vec![0xc0 | ch, program.min(127)]);
    }
    out
}

/// The "all sound off" and "all notes off" messages of one channel: MIDI panic.
pub fn panic_messages(channel: u8) -> [[u8; 3]; 2] {
    [
        controller_message(channel, 120, 0),
        controller_message(channel, 123, 0),
    ]
}
