//! Writing a Standard MIDI File (format 1).

use super::ARTICULATION_EVENT;
use crate::file::{FileTrack, MidiFile};
use crate::kind::{CHANNEL_PRESSURE, PITCH_BEND, POLY_PRESSURE, PROGRAM_CHANGE, SYSEX_BYTE};
use crate::mpe::Zone;

/// Appends the variable-length quantity of `v`.
fn vlq(out: &mut Vec<u8>, mut v: u64) {
    let mut bytes = vec![(v & 0x7f) as u8];
    v >>= 7;
    while v > 0 {
        bytes.push((v & 0x7f) as u8 | 0x80);
        v >>= 7;
    }
    out.extend(bytes.iter().rev());
}

fn chunk(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(body);
}

/// Events of one track chunk, collected as (tick, order, bytes) and then written with deltas.
struct Events(Vec<(u64, u8, Vec<u8>)>);

impl Events {
    fn push(&mut self, tick: u64, order: u8, bytes: Vec<u8>) {
        self.0.push((tick, order, bytes));
    }

    fn finish(mut self) -> Vec<u8> {
        // By tick, then order: a stable sort, so events of one order keep theirs.
        self.0.sort_by_key(|e| (e.0, e.1));
        let mut out = Vec::new();
        let mut last = 0u64;
        for (tick, _, bytes) in self.0 {
            vlq(&mut out, tick - last);
            out.extend(bytes);
            last = tick;
        }
        vlq(&mut out, 0);
        out.extend_from_slice(&[0xff, 0x2f, 0x00]);
        out
    }
}

fn meta(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut v = vec![0xff, kind];
    vlq(&mut v, data.len() as u64);
    v.extend_from_slice(data);
    v
}

fn short(text: &str) -> String {
    text.trim().chars().take(64).collect()
}

/// Writes a format 1 file: a tempo track, then one track for each of `file.tracks` (whose
/// times are in ticks of `file.ppq`).
pub fn write(file: &MidiFile) -> Vec<u8> {
    let mut out = Vec::new();
    let mut head = Vec::new();
    head.extend_from_slice(&1u16.to_be_bytes());
    head.extend_from_slice(&((file.tracks.len() + 1) as u16).to_be_bytes());
    head.extend_from_slice(&file.ppq.to_be_bytes());
    chunk(&mut out, b"MThd", &head);

    let mut tempo = Events(Vec::new());
    for &(tick, num, den) in &file.signatures {
        let power = den.max(1).trailing_zeros() as u8;
        tempo.push(tick, 0, meta(0x58, &[num, power, 24, 8]));
    }
    for k in &file.keys {
        let sharps = k.sharps.clamp(-7, 7) as u8;
        tempo.push(k.tick, 0, meta(0x59, &[sharps, u8::from(k.minor)]));
    }
    for &(tick, bpm) in &file.tempos {
        let us = (60_000_000.0 / bpm.clamp(1.0, 1000.0)).round() as u32;
        tempo.push(tick, 0, meta(0x51, &us.to_be_bytes()[1..]));
    }
    for marker in &file.markers {
        let name = short(&marker.1);
        if !name.is_empty() {
            tempo.push(marker.0, 0, meta(0x06, name.as_bytes()));
        }
    }
    chunk(&mut out, b"MTrk", &tempo.finish());

    for t in &file.tracks {
        chunk(&mut out, b"MTrk", &track(t));
    }
    out
}

/// The body of one track chunk. At one tick the order is: controllers and other events,
/// then Note Offs, then articulations and Note Ons (so a repeated note is not cut short).
fn track(t: &FileTrack) -> Vec<u8> {
    let mut ev = Events(Vec::new());
    ev.push(0, 0, meta(0x03, t.name.as_bytes()));
    let channel = |own: u8| if t.own_channels { own } else { t.channel } & 0x0f;
    if t.mpe {
        let zone = Zone {
            upper: t.channel == 15,
            members: 15,
        };
        for m in zone.configuration() {
            let mut bytes = Vec::new();
            m.encode(&mut bytes);
            ev.push(0, 0, bytes);
        }
    }
    if let Some(program) = t.program {
        ev.push(0, 0, vec![0xc0 | (t.channel & 0x0f), program.min(127)]);
    }
    for (tick, text) in &t.lyrics {
        ev.push(*tick, 0, meta(0x05, short(text).as_bytes()));
    }
    for n in &t.notes {
        let ch = channel(n.chan);
        if n.art != 0 {
            let [a, b, c, d] = ARTICULATION_EVENT;
            ev.push(
                n.start,
                2,
                meta(0x7f, &[a, b, c, d, ch, n.pitch.min(127), n.art]),
            );
        }
        ev.push(
            n.start,
            2,
            vec![0x90 | ch, n.pitch.min(127), n.vel.clamp(1, 127)],
        );
        ev.push(
            n.start + n.len.max(1),
            1,
            vec![0x80 | ch, n.pitch.min(127), 0],
        );
    }
    let mut sysex: Vec<u8> = Vec::new();
    let mut sysex_tick = 0u64;
    for c in &t.controls {
        let ch = channel(c.chan);
        let seven = c.val.min(127) as u8;
        match c.num {
            PITCH_BEND => {
                let v = c.val.min(16383);
                ev.push(c.tick, 0, vec![0xe0 | ch, (v & 0x7f) as u8, (v >> 7) as u8]);
            }
            CHANNEL_PRESSURE => ev.push(c.tick, 0, vec![0xd0 | ch, seven]),
            POLY_PRESSURE => {
                let (pitch, value) = ((c.val >> 8) as u8 & 0x7f, c.val as u8 & 0x7f);
                ev.push(c.tick, 0, vec![0xa0 | ch, pitch, value]);
            }
            PROGRAM_CHANGE => ev.push(c.tick, 0, vec![0xc0 | ch, seven]),
            SYSEX_BYTE => {
                // The bytes of a message are gathered until F7 and written as one message.
                let b = c.val.min(255) as u8;
                if b == 0xf0 {
                    sysex.clear();
                    sysex_tick = c.tick;
                    sysex.push(b);
                } else if !sysex.is_empty() {
                    sysex.push(b);
                }
                if b == 0xf7 && sysex.len() > 1 {
                    // F0, the length of the rest, then the rest (which ends with F7).
                    let mut msg = vec![0xf0];
                    vlq(&mut msg, sysex.len() as u64 - 1);
                    msg.extend_from_slice(&sysex[1..]);
                    ev.push(sysex_tick, 0, msg);
                    sysex.clear();
                }
            }
            num if num < 128 => ev.push(c.tick, 0, vec![0xb0 | ch, num, seven]),
            _ => {}
        }
    }
    ev.finish()
}
