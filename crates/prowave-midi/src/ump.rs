//! MIDI 2.0 Universal MIDI Packets (UMP): 32 to 128 bit messages. This reads and writes the
//! ones a sequencer needs: utility timing, MIDI 1.0 and MIDI 2.0 channel voice messages,
//! 7-bit System Exclusive, Flex Data (tempo, signatures, text) and the clip markers.

use crate::message::Message;

/// Words of the packet whose first word is `word0` (by its message type).
pub fn words_of(word0: u32) -> usize {
    match word0 >> 28 {
        0x0..=0x2 | 0x6 | 0x7 => 1,
        0x3 | 0x4 | 0x8..=0xa => 2,
        0xb | 0xc => 3,
        _ => 4,
    }
}

/// Upscales a `src_bits` value to `dst_bits` by the MIDI 2.0 "min-center-max" rule, so that
/// the minimum, centre and maximum stay the minimum, centre and maximum.
pub fn scale_up(value: u32, src_bits: u32, dst_bits: u32) -> u32 {
    if src_bits == 0 || src_bits >= dst_bits || dst_bits > 32 {
        return value;
    }
    let value = value.min((1u64 << src_bits) as u32 - 1);
    let scale = dst_bits - src_bits;
    let mut out = (u64::from(value) << scale) as u32;
    let center = 1u32 << (src_bits - 1);
    if value <= center {
        return out;
    }
    let repeat_bits = src_bits - 1;
    let mut repeat = value & ((1u32 << repeat_bits) - 1);
    repeat = if scale > repeat_bits {
        repeat << (scale - repeat_bits)
    } else {
        repeat >> (repeat_bits - scale)
    };
    while repeat != 0 && repeat_bits > 0 {
        out |= repeat;
        repeat >>= repeat_bits;
    }
    out
}

/// A MIDI 2.0 channel voice message (message type 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    NoteOff {
        pitch: u8,
        velocity: u16,
        attr_type: u8,
        attr: u16,
    },
    NoteOn {
        pitch: u8,
        velocity: u16,
        attr_type: u8,
        attr: u16,
    },
    PolyPressure {
        pitch: u8,
        value: u32,
    },
    Control {
        number: u8,
        value: u32,
    },
    /// A registered (RPN) or assignable (NRPN) controller, absolute or relative.
    Parameter {
        registered: bool,
        relative: bool,
        bank: u8,
        index: u8,
        value: u32,
    },
    PerNoteController {
        pitch: u8,
        registered: bool,
        index: u8,
        value: u32,
    },
    PerNoteBend {
        pitch: u8,
        value: u32,
    },
    PerNoteManagement {
        pitch: u8,
        detach: bool,
        reset: bool,
    },
    Program {
        program: u8,
        bank: Option<(u8, u8)>,
    },
    ChannelPressure {
        value: u32,
    },
    PitchBend {
        value: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packet {
    Noop,
    /// Delta Clockstamp Ticks Per Quarter Note.
    TicksPerQuarter(u16),
    /// Delta Clockstamp: ticks since the event before.
    Delta(u32),
    /// A MIDI 1.0 channel voice or system message in a packet (never System Exclusive).
    Midi1 {
        group: u8,
        status: u8,
        data: [u8; 2],
    },
    /// Up to 6 bytes of a System Exclusive message (without F0 and F7). `part`: 0 a whole
    /// message, 1 the start, 2 the middle, 3 the end.
    SysEx7 {
        group: u8,
        part: u8,
        len: u8,
        data: [u8; 6],
    },
    Midi2 {
        group: u8,
        chan: u8,
        voice: Voice,
    },
    /// Flex Data: `part` as for SysEx, `address` 0 a channel, 1 the whole group.
    Flex {
        group: u8,
        part: u8,
        address: u8,
        chan: u8,
        bank: u8,
        status: u8,
        data: [u8; 12],
    },
    /// UMP Stream message (status 0x20 starts a clip, 0x21 ends it).
    Stream {
        status: u16,
    },
    /// A packet of a type this does not read.
    Other,
}

pub const STREAM_START_OF_CLIP: u16 = 0x20;
pub const STREAM_END_OF_CLIP: u16 = 0x21;

/// Reads the packet at the start of `words`: the packet and how many words it took, or `None`
/// when the words end in the middle of it.
pub fn decode(words: &[u32]) -> Option<(Packet, usize)> {
    let w0 = *words.first()?;
    let n = words_of(w0);
    let w = words.get(..n)?;
    let group = ((w0 >> 24) & 0x0f) as u8;
    let b = |i: usize| {
        let word = w.get(i / 4).copied().unwrap_or(0);
        (word >> (24 - 8 * (i % 4) as u32)) as u8
    };
    let packet = match w0 >> 28 {
        0x0 => match (w0 >> 20) & 0x0f {
            0 => Packet::Noop,
            3 => Packet::TicksPerQuarter(w0 as u16),
            4 => Packet::Delta(w0 & 0x000f_ffff),
            _ => Packet::Other,
        },
        0x1 | 0x2 => Packet::Midi1 {
            group,
            status: b(1),
            data: [b(2) & 0x7f, b(3) & 0x7f],
        },
        0x3 => {
            let mut data = [0u8; 6];
            for (i, d) in data.iter_mut().enumerate() {
                *d = b(2 + i) & 0x7f;
            }
            Packet::SysEx7 {
                group,
                part: b(1) >> 4,
                len: (b(1) & 0x0f).min(6),
                data,
            }
        }
        0x4 => match voice_of(w0, w.get(1).copied().unwrap_or(0)) {
            Some(voice) => Packet::Midi2 {
                group,
                chan: b(1) & 0x0f,
                voice,
            },
            None => Packet::Other,
        },
        0xd => {
            let mut data = [0u8; 12];
            for (i, d) in data.iter_mut().enumerate() {
                *d = b(4 + i);
            }
            Packet::Flex {
                group,
                part: b(1) >> 6,
                address: (b(1) >> 4) & 3,
                chan: b(1) & 0x0f,
                bank: b(2),
                status: b(3),
                data,
            }
        }
        0xf => Packet::Stream {
            status: ((w0 >> 16) & 0x3ff) as u16,
        },
        _ => Packet::Other,
    };
    Some((packet, n))
}

fn voice_of(w0: u32, data: u32) -> Option<Voice> {
    let opcode = ((w0 >> 20) & 0x0f) as u8;
    let a = ((w0 >> 8) & 0xff) as u8;
    let b = (w0 & 0xff) as u8;
    let pitch = a & 0x7f;
    Some(match opcode {
        0x0 | 0x1 => Voice::PerNoteController {
            pitch,
            registered: opcode == 0,
            index: b,
            value: data,
        },
        0x2..=0x5 => Voice::Parameter {
            registered: opcode == 2 || opcode == 4,
            relative: opcode >= 4,
            bank: a & 0x7f,
            index: b & 0x7f,
            value: data,
        },
        0x6 => Voice::PerNoteBend { pitch, value: data },
        0x8 => Voice::NoteOff {
            pitch,
            velocity: (data >> 16) as u16,
            attr_type: b,
            attr: data as u16,
        },
        0x9 => Voice::NoteOn {
            pitch,
            velocity: (data >> 16) as u16,
            attr_type: b,
            attr: data as u16,
        },
        0xa => Voice::PolyPressure { pitch, value: data },
        0xb => Voice::Control {
            number: a & 0x7f,
            value: data,
        },
        0xc => Voice::Program {
            program: (data >> 24) as u8 & 0x7f,
            bank: (b & 1 == 1).then_some(((data >> 8) as u8 & 0x7f, data as u8 & 0x7f)),
        },
        0xd => Voice::ChannelPressure { value: data },
        0xe => Voice::PitchBend { value: data },
        0xf => Voice::PerNoteManagement {
            pitch,
            detach: b & 2 != 0,
            reset: b & 1 != 0,
        },
        _ => return None,
    })
}

/// Appends the words of `packet` (nothing for [`Packet::Other`]).
pub fn encode(packet: &Packet, out: &mut Vec<u32>) {
    let head = |mt: u32, group: u8| (mt << 28) | (u32::from(group & 0x0f) << 24);
    let pack = |bytes: &[u8]| {
        let mut w = [0u8; 4];
        w[..bytes.len().min(4)].copy_from_slice(&bytes[..bytes.len().min(4)]);
        u32::from_be_bytes(w)
    };
    match *packet {
        Packet::Noop => out.push(0),
        Packet::TicksPerQuarter(t) => out.push((3 << 20) | u32::from(t)),
        Packet::Delta(t) => out.push((4 << 20) | t.min(0x000f_ffff)),
        Packet::Midi1 {
            group,
            status,
            data,
        } => {
            let mt = if status >= 0xf0 { 1 } else { 2 };
            out.push(
                head(mt, group)
                    | (u32::from(status) << 16)
                    | (u32::from(data[0] & 0x7f) << 8)
                    | u32::from(data[1] & 0x7f),
            );
        }
        Packet::SysEx7 {
            group,
            part,
            len,
            data,
        } => {
            let status = u32::from((part << 4) | len.min(6));
            out.push(
                head(3, group)
                    | (status << 16)
                    | (u32::from(data[0]) << 8)
                    | u32::from(data[1]),
            );
            out.push(pack(&data[2..]));
        }
        Packet::Midi2 { group, chan, voice } => {
            let (opcode, a, b, data) = voice_words(voice);
            out.push(
                head(4, group)
                    | (u32::from(opcode) << 20)
                    | (u32::from(chan & 0x0f) << 16)
                    | (u32::from(a) << 8)
                    | u32::from(b),
            );
            out.push(data);
        }
        Packet::Flex {
            group,
            part,
            address,
            chan,
            bank,
            status,
            data,
        } => {
            let form = u32::from(((part & 3) << 6) | ((address & 3) << 4) | (chan & 0x0f));
            out.push(head(0xd, group) | (form << 16) | (u32::from(bank) << 8) | u32::from(status));
            for chunk in data.chunks(4) {
                out.push(pack(chunk));
            }
        }
        Packet::Stream { status } => {
            out.extend([(0xf << 28) | (u32::from(status & 0x3ff) << 16), 0, 0, 0]);
        }
        Packet::Other => {}
    }
}

/// The opcode, the two bytes of the first word and the data word of a voice message.
fn voice_words(voice: Voice) -> (u8, u8, u8, u32) {
    match voice {
        Voice::PerNoteController {
            pitch,
            registered,
            index,
            value,
        } => (u8::from(!registered), pitch & 0x7f, index, value),
        Voice::Parameter {
            registered,
            relative,
            bank,
            index,
            value,
        } => (
            2 + u8::from(!registered) + 2 * u8::from(relative),
            bank & 0x7f,
            index & 0x7f,
            value,
        ),
        Voice::PerNoteBend { pitch, value } => (6, pitch & 0x7f, 0, value),
        Voice::NoteOff {
            pitch,
            velocity,
            attr_type,
            attr,
        } => (
            8,
            pitch & 0x7f,
            attr_type,
            (u32::from(velocity) << 16) | u32::from(attr),
        ),
        Voice::NoteOn {
            pitch,
            velocity,
            attr_type,
            attr,
        } => (
            9,
            pitch & 0x7f,
            attr_type,
            (u32::from(velocity) << 16) | u32::from(attr),
        ),
        Voice::PolyPressure { pitch, value } => (0xa, pitch & 0x7f, 0, value),
        Voice::Control { number, value } => (0xb, number & 0x7f, 0, value),
        Voice::Program { program, bank } => {
            let (msb, lsb) = bank.unwrap_or_default();
            (
                0xc,
                0,
                u8::from(bank.is_some()),
                (u32::from(program & 0x7f) << 24)
                    | (u32::from(msb & 0x7f) << 8)
                    | u32::from(lsb & 0x7f),
            )
        }
        Voice::ChannelPressure { value } => (0xd, 0, 0, value),
        Voice::PitchBend { value } => (0xe, 0, 0, value),
        Voice::PerNoteManagement {
            pitch,
            detach,
            reset,
        } => (
            0xf,
            pitch & 0x7f,
            (u8::from(detach) << 1) | u8::from(reset),
            0,
        ),
    }
}

/// The MIDI 2.0 form of a MIDI 1.0 channel voice message.
pub fn upgrade(message: &Message) -> Option<(u8, Voice)> {
    let v7 = |v: u8| scale_up(u32::from(v), 7, 32);
    Some(match *message {
        Message::NoteOn { chan, pitch, vel } => (
            chan,
            Voice::NoteOn {
                pitch,
                velocity: scale_up(u32::from(vel), 7, 16) as u16,
                attr_type: 0,
                attr: 0,
            },
        ),
        Message::NoteOff { chan, pitch, vel } => (
            chan,
            Voice::NoteOff {
                pitch,
                velocity: scale_up(u32::from(vel), 7, 16) as u16,
                attr_type: 0,
                attr: 0,
            },
        ),
        Message::PolyPressure { chan, pitch, value } => (
            chan,
            Voice::PolyPressure {
                pitch,
                value: v7(value),
            },
        ),
        Message::Control {
            chan,
            number,
            value,
        } => (
            chan,
            Voice::Control {
                number,
                value: v7(value),
            },
        ),
        Message::Program { chan, program } => (
            chan,
            Voice::Program {
                program,
                bank: None,
            },
        ),
        Message::ChannelPressure { chan, value } => {
            (chan, Voice::ChannelPressure { value: v7(value) })
        }
        Message::PitchBend { chan, value } => (
            chan,
            Voice::PitchBend {
                value: scale_up(u32::from(value), 14, 32),
            },
        ),
        _ => return None,
    })
}

/// The MIDI 1.0 message closest to a MIDI 2.0 one on `chan`; per-note and registered
/// controllers have none.
pub fn downgrade(chan: u8, voice: Voice) -> Option<Message> {
    let v7 = |v: u32| (v >> 25) as u8;
    Some(match voice {
        Voice::NoteOn {
            pitch, velocity, ..
        } => Message::NoteOn {
            chan,
            pitch,
            // MIDI 2.0 velocity 0 is still a Note On.
            vel: ((velocity >> 9) as u8).max(1),
        },
        Voice::NoteOff {
            pitch, velocity, ..
        } => Message::NoteOff {
            chan,
            pitch,
            vel: (velocity >> 9) as u8,
        },
        Voice::PolyPressure { pitch, value } => Message::PolyPressure {
            chan,
            pitch,
            value: v7(value),
        },
        Voice::Control { number, value } => Message::Control {
            chan,
            number,
            value: v7(value),
        },
        Voice::Program { program, .. } => Message::Program { chan, program },
        Voice::ChannelPressure { value } => Message::ChannelPressure {
            chan,
            value: v7(value),
        },
        Voice::PitchBend { value } => Message::PitchBend {
            chan,
            value: (value >> 18) as u16,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_keeps_the_minimum_centre_and_maximum() {
        for bits in [(7, 16), (7, 32), (14, 32)] {
            let (s, d) = bits;
            let max_d = if d == 32 { u32::MAX } else { (1 << d) - 1 };
            assert_eq!(scale_up(0, s, d), 0);
            assert_eq!(scale_up(1 << (s - 1), s, d), 1 << (d - 1));
            assert_eq!(scale_up((1 << s) - 1, s, d), max_d);
            // Scaling down again gives the value back, and it never goes down going up.
            let mut last = 0;
            for v in 0..(1u32 << s).min(1 << 14) {
                let up = scale_up(v, s, d);
                assert_eq!(up >> (d - s), v);
                assert!(up >= last);
                last = up;
            }
        }
    }

    #[test]
    fn every_packet_is_read_back_from_its_words() {
        let voices = [
            Voice::NoteOn {
                pitch: 60,
                velocity: 0xabcd,
                attr_type: 3,
                attr: 0x1234,
            },
            Voice::NoteOff {
                pitch: 61,
                velocity: 1,
                attr_type: 0,
                attr: 0,
            },
            Voice::PolyPressure {
                pitch: 1,
                value: 0xffff_ffff,
            },
            Voice::Control {
                number: 74,
                value: 0x8000_0000,
            },
            Voice::Parameter {
                registered: true,
                relative: false,
                bank: 0,
                index: 6,
                value: 5,
            },
            Voice::Parameter {
                registered: false,
                relative: true,
                bank: 1,
                index: 2,
                value: 3,
            },
            Voice::PerNoteController {
                pitch: 3,
                registered: false,
                index: 74,
                value: 9,
            },
            Voice::PerNoteBend {
                pitch: 4,
                value: 0x8000_0000,
            },
            Voice::PerNoteManagement {
                pitch: 5,
                detach: true,
                reset: false,
            },
            Voice::Program {
                program: 12,
                bank: Some((1, 2)),
            },
            Voice::Program {
                program: 13,
                bank: None,
            },
            Voice::ChannelPressure { value: 7 },
            Voice::PitchBend { value: 8 },
        ];
        let mut packets: Vec<Packet> = voices
            .iter()
            .map(|&voice| Packet::Midi2 {
                group: 2,
                chan: 9,
                voice,
            })
            .collect();
        packets.extend([
            Packet::Noop,
            Packet::TicksPerQuarter(960),
            Packet::Delta(0xfffff),
            Packet::Midi1 {
                group: 1,
                status: 0x91,
                data: [60, 5],
            },
            Packet::Midi1 {
                group: 0,
                status: 0xf8,
                data: [0, 0],
            },
            Packet::SysEx7 {
                group: 0,
                part: 1,
                len: 6,
                data: [1, 2, 3, 4, 5, 6],
            },
            Packet::Flex {
                group: 0,
                part: 0,
                address: 1,
                chan: 0,
                bank: 2,
                status: 1,
                data: *b"hello\0\0\0\0\0\0\0",
            },
            Packet::Stream {
                status: STREAM_START_OF_CLIP,
            },
        ]);
        let mut words = Vec::new();
        for p in &packets {
            encode(p, &mut words);
        }
        let mut at = 0;
        for p in &packets {
            let (got, n) = decode(&words[at..]).expect("a whole packet");
            assert_eq!(got, *p);
            assert_eq!(n, words_of(words[at]));
            at += n;
        }
        assert_eq!(at, words.len());
        assert_eq!(decode(&words[words.len() - 4..words.len() - 1]), None, "cut");
        assert_eq!(decode(&[]), None);
    }

    /// The words of the specification's layout, byte for byte.
    #[test]
    fn a_midi_2_note_on_has_the_specified_layout() {
        let mut words = Vec::new();
        encode(
            &Packet::Midi2 {
                group: 1,
                chan: 2,
                voice: Voice::NoteOn {
                    pitch: 0x3c,
                    velocity: 0xc000,
                    attr_type: 0,
                    attr: 0,
                },
            },
            &mut words,
        );
        assert_eq!(words, [0x4192_3c00, 0xc000_0000]);
    }

    #[test]
    fn midi_1_messages_go_to_midi_2_and_back() {
        let all = [
            Message::NoteOn {
                chan: 1,
                pitch: 2,
                vel: 100,
            },
            Message::NoteOff {
                chan: 1,
                pitch: 2,
                vel: 64,
            },
            Message::PolyPressure {
                chan: 1,
                pitch: 2,
                value: 127,
            },
            Message::Control {
                chan: 1,
                number: 7,
                value: 100,
            },
            Message::Program {
                chan: 1,
                program: 9,
            },
            Message::ChannelPressure { chan: 1, value: 64 },
            Message::PitchBend {
                chan: 1,
                value: 12345,
            },
        ];
        for m in all {
            let (chan, voice) = upgrade(&m).expect("a channel message");
            assert_eq!(downgrade(chan, voice), Some(m));
        }
        assert_eq!(upgrade(&Message::Clock), None);
        // Velocity 0 in MIDI 2.0 does not become a MIDI 1.0 release.
        let quiet = Voice::NoteOn {
            pitch: 1,
            velocity: 0,
            attr_type: 0,
            attr: 0,
        };
        assert!(matches!(
            downgrade(0, quiet),
            Some(Message::NoteOn { vel: 1, .. })
        ));
    }
}
