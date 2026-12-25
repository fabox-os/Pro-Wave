//! Reading a Standard MIDI File.

use super::ARTICULATION_EVENT;
use crate::collect::{Collector, Totals};
use crate::file::{text_of, KeySig, MidiFile, MAX_META};
use crate::kind::{CHANNEL_PRESSURE, PITCH_BEND, POLY_PRESSURE};
use crate::MAX_ARTICULATION;

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Result<u8, String> {
        let b = *self
            .data
            .get(self.at)
            .ok_or("the file ends in the middle of an event")?;
        self.at += 1;
        Ok(b)
    }

    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).ok_or("a length is too big")?;
        let s = self
            .data
            .get(self.at..end)
            .ok_or("the file ends in the middle of an event")?;
        self.at = end;
        Ok(s)
    }

    fn vlq(&mut self) -> Result<u64, String> {
        let mut v = 0u64;
        for _ in 0..4 {
            let b = self.byte()?;
            v = (v << 7) | u64::from(b & 0x7f);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err("a number is too long".into())
    }

    fn done(&self) -> bool {
        self.at >= self.data.len()
    }
}

/// Reads a Standard MIDI File (format 0, 1 or 2). The input is untrusted: a damaged file is
/// an error, and what a file can cost is bounded.
pub fn parse(data: &[u8]) -> Result<MidiFile, String> {
    let mut r = Reader { data, at: 0 };
    if r.bytes(4).map_err(|_| "not a MIDI file")? != b"MThd" {
        return Err("not a MIDI file".into());
    }
    let len = u32::from_be_bytes(r.bytes(4)?.try_into().map_err(|_| "bad header")?) as usize;
    if len < 6 {
        return Err("the header is too short".into());
    }
    let head = r.bytes(len)?;
    let format = u16::from_be_bytes([head[0], head[1]]);
    let count = u16::from_be_bytes([head[2], head[3]]) as usize;
    let division = u16::from_be_bytes([head[4], head[5]]);
    if format > 2 {
        return Err(format!("MIDI file format {format} is not known"));
    }
    // A negative division is SMPTE time: the high byte is -frames a second (29 means the
    // 29.97 drop-frame rate) and the low byte the ticks in a frame.
    let (ppq, smpte_ticks_per_second) = if division & 0x8000 != 0 {
        let fps = 256 - u16::from((division >> 8) as u8);
        let ticks_per_frame = u16::from((division & 0xff) as u8);
        if !(24..=30).contains(&fps) || ticks_per_frame == 0 {
            return Err("a bad SMPTE time division".into());
        }
        let fps = if fps == 29 { 29.97 } else { f64::from(fps) };
        (0, f64::from(ticks_per_frame) * fps)
    } else if division == 0 {
        return Err("the time division is zero".into());
    } else {
        (division, 0.0)
    };
    let mut file = MidiFile {
        ppq,
        smpte_ticks_per_second,
        ..MidiFile::default()
    };
    let mut totals = Totals::default();
    for _ in 0..count {
        if r.done() {
            break;
        }
        let id = r.bytes(4)?;
        let size = u32::from_be_bytes(r.bytes(4)?.try_into().map_err(|_| "bad chunk")?) as usize;
        // A chunk that claims more than is left is read as far as it goes.
        let size = size.min(data.len() - r.at);
        let body = r.bytes(size)?;
        if id != b"MTrk" {
            continue;
        }
        read_track(body, &mut file, &mut totals)?;
    }
    file.tempos.sort_by_key(|t| t.0);
    file.signatures.sort_by_key(|t| t.0);
    file.markers.sort_by_key(|m| m.0);
    file.keys.sort_by_key(|k| k.tick);
    Ok(file)
}

/// Adds the notes and the tempo and signature changes of one track chunk to `file`.
fn read_track(body: &[u8], file: &mut MidiFile, totals: &mut Totals) -> Result<(), String> {
    let mut r = Reader { data: body, at: 0 };
    let (mut tick, mut status) = (0u64, 0u8);
    let mut c = Collector::new();
    while !r.done() {
        tick = tick.saturating_add(r.vlq()?);
        let first = r.byte()?;
        let event = if first & 0x80 != 0 {
            first
        } else {
            // Running status: the byte read is the first data byte.
            r.at -= 1;
            status
        };
        match event {
            0xff => {
                let kind = r.byte()?;
                let len = r.vlq()? as usize;
                let data = r.bytes(len)?;
                if kind == 0x2f {
                    break;
                }
                meta(kind, data, tick, file, &mut c);
            }
            0xf0 => {
                // A System Exclusive message: F0, its length, then the rest, usually ending with
                // F7. Kept whole (F0 first; F7 added when the file leaves it out).
                let len = r.vlq()? as usize;
                let rest = r.bytes(len)?;
                let mut message = vec![0xf0];
                message.extend_from_slice(rest);
                if message.last() != Some(&0xf7) {
                    message.push(0xf7);
                }
                c.sysex(tick, &message, totals);
                status = 0;
            }
            0xf7 => {
                // An escape (a continuation of a SysEx message, or a special byte): skipped.
                let len = r.vlq()? as usize;
                r.bytes(len)?;
                status = 0;
            }
            0x80..=0xef => {
                status = event;
                let ch = event & 0x0f;
                let one = matches!(event & 0xf0, 0xc0 | 0xd0);
                let a = r.byte()? & 0x7f;
                let b = if one { 0 } else { r.byte()? & 0x7f };
                match event & 0xf0 {
                    0x90 if b > 0 => c.note_on(tick, ch, a, b),
                    0x80 | 0x90 => c.note_off(tick, ch, a, totals),
                    0xa0 => {
                        let val = (u16::from(a) << 8) | u16::from(b);
                        c.control(tick, ch, POLY_PRESSURE, val, totals);
                    }
                    0xb0 => c.control(tick, ch, a, u16::from(b), totals),
                    0xe0 => {
                        // Pitch bend: the least significant 7 bits come first.
                        let val = u16::from(a) | (u16::from(b) << 7);
                        c.control(tick, ch, PITCH_BEND, val, totals);
                    }
                    0xd0 => c.control(tick, ch, CHANNEL_PRESSURE, u16::from(a), totals),
                    _ => c.program(tick, ch, a, totals),
                }
            }
            _ => return Err("an event that is not MIDI".into()),
        }
    }
    c.finish(tick, file, totals);
    Ok(())
}

/// A meta event of a track.
fn meta(kind: u8, data: &[u8], tick: u64, file: &mut MidiFile, c: &mut Collector) {
    match (kind, data) {
        (0x03, _) if c.name.is_empty() => c.name = text_of(data),
        (0x05, _) => c.lyric(tick, text_of(data)),
        (0x51, [a, b, d]) if file.tempos.len() < MAX_META => {
            let us = u32::from_be_bytes([0, *a, *b, *d]).max(1);
            file.tempos.push((tick, 60_000_000.0 / f64::from(us)));
        }
        (0x58, [num, den, ..]) if *num > 0 && *den < 7 && file.signatures.len() < MAX_META => {
            file.signatures.push((tick, *num, 1u8 << *den));
        }
        (0x59, [sharps, minor, ..]) if file.keys.len() < MAX_META => {
            let sharps = *sharps as i8;
            if (-7..=7).contains(&sharps) {
                file.keys.push(KeySig {
                    tick,
                    sharps,
                    minor: *minor == 1,
                });
            }
        }
        // A marker (in Logic it is a meta event too).
        (0x06, _) if file.markers.len() < MAX_META => file.markers.push((tick, text_of(data))),
        (0x7f, [a, b, d, e, chan, pitch, id])
            if [*a, *b, *d, *e] == ARTICULATION_EVENT && (1..=MAX_ARTICULATION).contains(id) =>
        {
            c.articulation(tick, *chan, *pitch, *id);
        }
        _ => {}
    }
}
