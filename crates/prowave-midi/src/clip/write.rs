//! Writing a MIDI 2.0 Clip File.

use super::*;
use crate::file::{FileTrack, MidiFile};
use crate::kind::{CHANNEL_PRESSURE, PITCH_BEND, POLY_PRESSURE, PROGRAM_CHANGE, SYSEX_BYTE};
use crate::message::Message;
use crate::mpe::Zone;
use crate::ump::{self, scale_up, Packet, Voice};

/// Where a Flex Data text goes and what it is.
struct TextKind {
    group: u8,
    chan: u8,
    address: u8,
    bank: u8,
    status: u8,
}

/// The packets waiting to be written, as (tick, order, packet).
#[derive(Default)]
struct Events(Vec<(u64, u8, Packet)>);

impl Events {
    fn push(&mut self, tick: u64, order: u8, packet: Packet) {
        self.0.push((tick, order, packet));
    }

    /// Flex Data text, in packets of 12 bytes.
    fn text(&mut self, tick: u64, kind: TextKind, text: &str) {
        let text: String = text.chars().take(64).collect();
        let chunks: Vec<&[u8]> = text.as_bytes().chunks(12).collect();
        for (i, chunk) in chunks.iter().enumerate() {
            let mut data = [0u8; 12];
            data[..chunk.len()].copy_from_slice(chunk);
            let part = match (i == 0, i + 1 == chunks.len()) {
                (true, true) => 0,
                (true, false) => 1,
                (false, false) => 2,
                (false, true) => 3,
            };
            let packet = Packet::Flex {
                group: kind.group,
                part,
                address: kind.address,
                chan: kind.chan,
                bank: kind.bank,
                status: kind.status,
                data,
            };
            self.push(tick, 0, packet);
        }
    }

    fn sysex(&mut self, tick: u64, group: u8, body: &[u8]) {
        let chunks: Vec<&[u8]> = body.chunks(6).collect();
        for (i, chunk) in chunks.iter().enumerate() {
            let mut data = [0u8; 6];
            data[..chunk.len()].copy_from_slice(chunk);
            let part = match (i == 0, i + 1 == chunks.len()) {
                (true, true) => 0,
                (true, false) => 1,
                (false, false) => 2,
                (false, true) => 3,
            };
            let len = chunk.len() as u8;
            self.push(
                tick,
                0,
                Packet::SysEx7 {
                    group,
                    part,
                    len,
                    data,
                },
            );
        }
    }
}

/// The global settings: tempo, time and key signatures.
fn settings(file: &MidiFile, ev: &mut Events) {
    let flex = |status, data| Packet::Flex {
        group: 0,
        part: 0,
        address: 1,
        chan: 0,
        bank: BANK_SETUP,
        status,
        data,
    };
    for &(tick, bpm) in &file.tempos {
        // Tempo is the length of a quarter note in units of 10 ns.
        let units = (6_000_000_000.0 / bpm.clamp(1.0, 1000.0)).round() as u32;
        let mut data = [0u8; 12];
        data[..4].copy_from_slice(&units.to_be_bytes());
        ev.push(tick, 0, flex(SET_TEMPO, data));
    }
    for &(tick, num, den) in &file.signatures {
        let mut data = [0u8; 12];
        data[..3].copy_from_slice(&[num, den.max(1).trailing_zeros() as u8, 8]);
        ev.push(tick, 0, flex(SET_TIME_SIGNATURE, data));
    }
    for k in &file.keys {
        let sharps = k.sharps.clamp(-7, 7);
        let mut letter = MAJOR_TONICS[(sharps + 7) as usize];
        if k.minor {
            // The relative minor is two letters below the major tonic.
            letter = (letter + 4) % 7 + 1;
        }
        let mut data = [0u8; 12];
        data[0] = ((sharps as u8) << 4) | letter;
        ev.push(k.tick, 0, flex(SET_KEY_SIGNATURE, data));
    }
}

/// The events of one track, on UMP group `group`.
fn track(t: &FileTrack, group: u8, extra_chan: u8, ev: &mut Events) {
    let channel = |own: u8| {
        if t.own_channels {
            own & 15
        } else {
            (t.channel + extra_chan) & 15
        }
    };
    let midi2 = |chan, voice| Packet::Midi2 { group, chan, voice };
    let name = TextKind {
        group,
        chan: 0,
        address: 1,
        bank: BANK_METADATA,
        status: CLIP_NAME,
    };
    ev.text(0, name, &t.name);
    if t.mpe {
        let zone = Zone {
            upper: t.channel == 15,
            members: 15,
        };
        ev.push(
            0,
            0,
            midi2(
                zone.manager(),
                Voice::Parameter {
                    registered: true,
                    relative: false,
                    bank: 0,
                    index: 6,
                    value: u32::from(zone.members) << 25,
                },
            ),
        );
    }
    if let Some(program) = t.program {
        let voice = Voice::Program {
            program,
            bank: None,
        };
        ev.push(0, 0, midi2(channel(t.channel), voice));
    }
    for (tick, text) in &t.lyrics {
        let words = TextKind {
            group,
            chan: channel(t.channel),
            address: 0,
            bank: BANK_PERFORMANCE,
            status: LYRICS,
        };
        ev.text(*tick, words, text);
    }
    for n in &t.notes {
        let chan = channel(n.chan);
        let (attr_type, attr) = if n.art == 0 {
            (0, 0)
        } else {
            (ARTICULATION_ATTRIBUTE, u16::from(n.art))
        };
        ev.push(
            n.start,
            2,
            midi2(
                chan,
                Voice::NoteOn {
                    pitch: n.pitch,
                    velocity: scale_up(u32::from(n.vel.clamp(1, 127)), 7, 16) as u16,
                    attr_type,
                    attr,
                },
            ),
        );
        ev.push(
            n.start + n.len.max(1),
            1,
            midi2(
                chan,
                Voice::NoteOff {
                    pitch: n.pitch,
                    velocity: 0,
                    attr_type: 0,
                    attr: 0,
                },
            ),
        );
    }
    let mut sysex: Vec<u8> = Vec::new();
    for c in &t.controls {
        let chan = channel(c.chan);
        let seven = c.val.min(127) as u8;
        let message = match c.num {
            SYSEX_BYTE => {
                match c.val.min(255) as u8 {
                    0xf0 => sysex = vec![0xf0],
                    0xf7 if !sysex.is_empty() => {
                        ev.sysex(c.tick, group, &sysex[1..]);
                        sysex.clear();
                    }
                    b if !sysex.is_empty() => sysex.push(b),
                    _ => {}
                }
                continue;
            }
            PITCH_BEND => Message::PitchBend { chan, value: c.val },
            CHANNEL_PRESSURE => Message::ChannelPressure { chan, value: seven },
            POLY_PRESSURE => Message::PolyPressure {
                chan,
                pitch: (c.val >> 8) as u8 & 127,
                value: c.val as u8 & 127,
            },
            PROGRAM_CHANGE => Message::Program {
                chan,
                program: seven,
            },
            number if number < 128 => Message::Control {
                chan,
                number,
                value: seven,
            },
            _ => continue,
        };
        if let Some((chan, voice)) = ump::upgrade(&message) {
            ev.push(c.tick, 0, midi2(chan, voice));
        }
    }
}

/// Writes `file` as a MIDI Clip File.
pub fn write(file: &MidiFile) -> Vec<u8> {
    let mut ev = Events::default();
    settings(file, &mut ev);
    for (i, t) in file.tracks.iter().take(256).enumerate() {
        track(t, (i % 16) as u8, (i / 16) as u8, &mut ev);
    }
    ev.0.sort_by_key(|e| (e.0, e.1));

    let mut words = Vec::new();
    let push = |words: &mut Vec<u32>, delta: u32, packet: Packet| {
        ump::encode(&Packet::Delta(delta), words);
        ump::encode(&packet, words);
    };
    push(&mut words, 0, Packet::TicksPerQuarter(file.ppq.max(1)));
    push(
        &mut words,
        0,
        Packet::Stream {
            status: ump::STREAM_START_OF_CLIP,
        },
    );
    let mut last = 0u64;
    for (tick, _, packet) in ev.0 {
        let mut delta = tick - last;
        last = tick;
        // A clockstamp holds 20 bits: a longer wait is several of them.
        while delta > 0x000f_ffff {
            push(&mut words, 0x000f_ffff, Packet::Noop);
            delta -= 0x000f_ffff;
        }
        push(&mut words, delta as u32, packet);
    }
    push(
        &mut words,
        0,
        Packet::Stream {
            status: ump::STREAM_END_OF_CLIP,
        },
    );
    let mut out = HEADER.to_vec();
    out.extend(words.iter().flat_map(|w| w.to_be_bytes()));
    out
}
