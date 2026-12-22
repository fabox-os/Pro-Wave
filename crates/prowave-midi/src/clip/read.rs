//! Reading a MIDI 2.0 Clip File.

use super::*;
use crate::collect::{Collector, Totals};
use crate::file::{text_of, KeySig, MidiFile, MAX_META};
use crate::kind::{CHANNEL_PRESSURE, PITCH_BEND, POLY_PRESSURE};
use crate::message::{Message, MAX_SYSEX};
use crate::ump::{self, Packet, Voice};
use crate::MAX_ARTICULATION;

/// What is being gathered for one UMP group.
struct Group {
    events: Collector,
    sysex: Vec<u8>,
    name: Vec<u8>,
    lyric: Vec<u8>,
}

/// Reads a MIDI Clip File. The input is untrusted.
pub fn parse(data: &[u8]) -> Result<MidiFile, String> {
    let body = data
        .strip_prefix(HEADER.as_slice())
        .ok_or("not a MIDI clip file")?;
    let words: Vec<u32> = body
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| u32::from_be_bytes(*w))
        .collect();
    let mut file = MidiFile {
        ppq: 480,
        ..MidiFile::default()
    };
    let mut groups: Vec<Option<Group>> = (0..16).map(|_| None).collect();
    let mut totals = Totals::default();
    let (mut at, mut tick) = (0usize, 0u64);
    while let Some((packet, n)) = ump::decode(&words[at..]) {
        at += n;
        let group = match packet {
            Packet::Delta(d) => {
                tick = tick.saturating_add(u64::from(d));
                continue;
            }
            Packet::TicksPerQuarter(t) => {
                file.ppq = t.max(1);
                continue;
            }
            Packet::Stream {
                status: ump::STREAM_END_OF_CLIP,
            } => break,
            Packet::Midi1 { group, .. }
            | Packet::Midi2 { group, .. }
            | Packet::SysEx7 { group, .. }
            | Packet::Flex { group, .. } => group,
            _ => continue,
        };
        let g = groups[usize::from(group & 15)].get_or_insert_with(|| Group {
            events: Collector::new(),
            sysex: Vec::new(),
            name: Vec::new(),
            lyric: Vec::new(),
        });
        match packet {
            Packet::Midi2 { chan, voice, .. } => channel_voice(g, tick, chan, voice, &mut totals),
            Packet::Midi1 { status, data, .. } if status < 0xf0 => {
                let mut bytes = vec![status, data[0]];
                if !matches!(status & 0xf0, 0xc0 | 0xd0) {
                    bytes.push(data[1]);
                }
                let mut parser = crate::message::Parser::new();
                for message in parser.parse(&bytes) {
                    if let Some((chan, voice)) = ump::upgrade(&message) {
                        channel_voice(g, tick, chan, voice, &mut totals);
                    }
                }
            }
            Packet::SysEx7 {
                part, len, data, ..
            } => {
                if part <= 1 {
                    g.sysex = vec![0xf0];
                }
                if !g.sysex.is_empty() && g.sysex.len() < MAX_SYSEX {
                    g.sysex.extend_from_slice(&data[..usize::from(len.min(6))]);
                }
                if (part == 0 || part == 3) && !g.sysex.is_empty() {
                    g.sysex.push(0xf7);
                    g.events.sysex(tick, &g.sysex, &mut totals);
                    g.sysex.clear();
                }
            }
            Packet::Flex {
                part,
                bank,
                status,
                data,
                ..
            } => flex(g, &mut file, tick, part, (bank, status), data),
            _ => {}
        }
    }
    for g in groups.into_iter().flatten() {
        g.events.finish(tick, &mut file, &mut totals);
    }
    file.tempos.sort_by_key(|t| t.0);
    file.signatures.sort_by_key(|t| t.0);
    file.keys.sort_by_key(|k| k.tick);
    Ok(file)
}

fn channel_voice(g: &mut Group, tick: u64, chan: u8, voice: Voice, totals: &mut Totals) {
    if let Voice::NoteOn {
        pitch,
        attr_type: ARTICULATION_ATTRIBUTE,
        attr,
        ..
    } = voice
    {
        if (1..=u16::from(MAX_ARTICULATION)).contains(&attr) {
            g.events.articulation(tick, chan, pitch, attr as u8);
        }
    }
    // The MPE Configuration Message is the registered controller 0/6.
    if let Voice::Parameter {
        registered: true,
        relative: false,
        bank: 0,
        index: 6,
        value,
    } = voice
    {
        let members = (value >> 25) as u16;
        for (number, value) in [(101, 0), (100, 6), (6, members)] {
            g.events.control(tick, chan, number, value, totals);
        }
        return;
    }
    let Some(message) = ump::downgrade(chan, voice) else {
        return;
    };
    let e = &mut g.events;
    match message {
        Message::NoteOn { pitch, vel, .. } => e.note_on(tick, chan, pitch, vel),
        Message::NoteOff { pitch, .. } => e.note_off(tick, chan, pitch, totals),
        Message::PolyPressure { pitch, value, .. } => {
            let val = (u16::from(pitch) << 8) | u16::from(value);
            e.control(tick, chan, POLY_PRESSURE, val, totals);
        }
        Message::Control { number, value, .. } => {
            e.control(tick, chan, number, u16::from(value), totals);
        }
        Message::Program { program, .. } => e.program(tick, chan, program, totals),
        Message::ChannelPressure { value, .. } => {
            e.control(tick, chan, CHANNEL_PRESSURE, u16::from(value), totals);
        }
        Message::PitchBend { value, .. } => e.control(tick, chan, PITCH_BEND, value, totals),
        _ => {}
    }
}

fn flex(g: &mut Group, file: &mut MidiFile, tick: u64, part: u8, kind: (u8, u8), data: [u8; 12]) {
    match kind {
        (BANK_SETUP, SET_TEMPO) if file.tempos.len() < MAX_META => {
            let units = u32::from_be_bytes([data[0], data[1], data[2], data[3]]).max(1);
            file.tempos.push((tick, 6_000_000_000.0 / f64::from(units)));
        }
        (BANK_SETUP, SET_TIME_SIGNATURE)
            if data[0] > 0 && data[1] < 7 && file.signatures.len() < MAX_META =>
        {
            file.signatures.push((tick, data[0], 1 << data[1]));
        }
        (BANK_SETUP, SET_KEY_SIGNATURE) if file.keys.len() < MAX_META => {
            // The top four bits, sign-extended.
            let sharps = (data[0] as i8) >> 4;
            let letter = data[0] & 0x0f;
            if (-7..=7).contains(&sharps) {
                let major = MAJOR_TONICS[(sharps + 7) as usize];
                file.keys.push(KeySig {
                    tick,
                    sharps,
                    minor: letter != 0 && letter != major,
                });
            }
        }
        (BANK_METADATA, CLIP_NAME) => {
            if let Some(text) = gather(&mut g.name, part, data) {
                g.events.name = text;
            }
        }
        (BANK_PERFORMANCE, LYRICS) => {
            if let Some(text) = gather(&mut g.lyric, part, data) {
                g.events.lyric(tick, text);
            }
        }
        _ => {}
    }
}

/// Adds the bytes of one text packet; the text when the message is complete.
fn gather(buf: &mut Vec<u8>, part: u8, data: [u8; 12]) -> Option<String> {
    if part <= 1 {
        buf.clear();
    }
    if buf.len() < 256 {
        buf.extend(data.iter().copied().filter(|&b| b != 0));
    }
    (part == 0 || part == 3).then(|| text_of(buf))
}
