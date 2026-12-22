//! MIDI 1.0 messages, and a parser for the byte stream a port delivers.

/// The most bytes of one System Exclusive message the parser keeps.
pub const MAX_SYSEX: usize = 65536;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    NoteOff {
        chan: u8,
        pitch: u8,
        vel: u8,
    },
    /// Velocity 1-127 (a Note On with velocity 0 is parsed as a [`Message::NoteOff`]).
    NoteOn {
        chan: u8,
        pitch: u8,
        vel: u8,
    },
    PolyPressure {
        chan: u8,
        pitch: u8,
        value: u8,
    },
    Control {
        chan: u8,
        number: u8,
        value: u8,
    },
    Program {
        chan: u8,
        program: u8,
    },
    ChannelPressure {
        chan: u8,
        value: u8,
    },
    /// 0-16383, centre 8192.
    PitchBend {
        chan: u8,
        value: u16,
    },
    /// The whole message, F0 first and F7 last.
    SysEx(Vec<u8>),
    /// MIDI Time Code quarter frame.
    TimeCode(u8),
    SongPosition(u16),
    SongSelect(u8),
    TuneRequest,
    Clock,
    Start,
    Continue,
    Stop,
    ActiveSensing,
    Reset,
}

impl Message {
    /// Appends the bytes of the message (with a status byte).
    pub fn encode(&self, out: &mut Vec<u8>) {
        let seven = |v: u8| v.min(127);
        let ch = |status: u8, chan: u8| status | (chan & 0x0f);
        match *self {
            Self::NoteOff { chan, pitch, vel } => {
                out.extend([ch(0x80, chan), seven(pitch), seven(vel)]);
            }
            Self::NoteOn { chan, pitch, vel } => {
                out.extend([ch(0x90, chan), seven(pitch), seven(vel)]);
            }
            Self::PolyPressure { chan, pitch, value } => {
                out.extend([ch(0xa0, chan), seven(pitch), seven(value)]);
            }
            Self::Control {
                chan,
                number,
                value,
            } => out.extend([ch(0xb0, chan), seven(number), seven(value)]),
            Self::Program { chan, program } => out.extend([ch(0xc0, chan), seven(program)]),
            Self::ChannelPressure { chan, value } => out.extend([ch(0xd0, chan), seven(value)]),
            Self::PitchBend { chan, value } => {
                let v = value.min(16383);
                out.extend([ch(0xe0, chan), (v & 0x7f) as u8, (v >> 7) as u8]);
            }
            Self::SysEx(ref bytes) => out.extend_from_slice(bytes),
            Self::TimeCode(v) => out.extend([0xf1, seven(v)]),
            Self::SongPosition(v) => {
                let v = v.min(16383);
                out.extend([0xf2, (v & 0x7f) as u8, (v >> 7) as u8]);
            }
            Self::SongSelect(v) => out.extend([0xf3, seven(v)]),
            Self::TuneRequest => out.push(0xf6),
            Self::Clock => out.push(0xf8),
            Self::Start => out.push(0xfa),
            Self::Continue => out.push(0xfb),
            Self::Stop => out.push(0xfc),
            Self::ActiveSensing => out.push(0xfe),
            Self::Reset => out.push(0xff),
        }
    }
}

/// Turns a stream of bytes into messages, one byte at a time.
#[derive(Default)]
pub struct Parser {
    /// The status the data bytes belong to: a channel status (running status) or a system
    /// common one waiting for its data.
    status: u8,
    data: [u8; 2],
    have: usize,
    /// The System Exclusive message being read (starting with F0), if any.
    sysex: Option<Vec<u8>>,
}

/// Data bytes that follow `status`.
fn data_len(status: u8) -> usize {
    match status {
        0x80..=0xbf | 0xe0..=0xef | 0xf2 => 2,
        0xc0..=0xdf | 0xf1 | 0xf3 => 1,
        _ => 0,
    }
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every message in `bytes`.
    pub fn parse(&mut self, bytes: &[u8]) -> Vec<Message> {
        bytes.iter().filter_map(|&b| self.push(b)).collect()
    }

    /// Takes one byte; returns the message it completes.
    pub fn push(&mut self, byte: u8) -> Option<Message> {
        match byte {
            // Real-time bytes may appear anywhere, even inside another message.
            0xf8 => Some(Message::Clock),
            0xfa => Some(Message::Start),
            0xfb => Some(Message::Continue),
            0xfc => Some(Message::Stop),
            0xfe => Some(Message::ActiveSensing),
            0xff => Some(Message::Reset),
            0xf9 | 0xfd => None,
            0xf0 => {
                self.sysex = Some(vec![0xf0]);
                self.status = 0;
                None
            }
            0xf7 => {
                self.status = 0;
                self.sysex.take().map(|mut m| {
                    m.push(0xf7);
                    Message::SysEx(m)
                })
            }
            0x80..=0xff => {
                // Any other status byte ends an unfinished SysEx, which is dropped.
                self.sysex = None;
                self.status = if matches!(byte, 0xf4 | 0xf5) {
                    0
                } else {
                    byte
                };
                self.have = 0;
                if byte == 0xf6 {
                    self.status = 0;
                    return Some(Message::TuneRequest);
                }
                None
            }
            _ => {
                if let Some(m) = self.sysex.as_mut() {
                    if m.len() < MAX_SYSEX {
                        m.push(byte);
                    } else {
                        self.sysex = None;
                    }
                    return None;
                }
                let need = data_len(self.status);
                if need == 0 {
                    return None;
                }
                self.data[self.have.min(1)] = byte;
                self.have += 1;
                if self.have < need {
                    return None;
                }
                self.have = 0;
                let status = self.status;
                // System common messages have no running status.
                if status >= 0xf0 {
                    self.status = 0;
                }
                Some(assemble(status, self.data))
            }
        }
    }
}

fn assemble(status: u8, [a, b]: [u8; 2]) -> Message {
    let chan = status & 0x0f;
    let joined = u16::from(a) | (u16::from(b) << 7);
    match status & 0xf0 {
        0x80 => Message::NoteOff {
            chan,
            pitch: a,
            vel: b,
        },
        0x90 if b == 0 => Message::NoteOff {
            chan,
            pitch: a,
            vel: 64,
        },
        0x90 => Message::NoteOn {
            chan,
            pitch: a,
            vel: b,
        },
        0xa0 => Message::PolyPressure {
            chan,
            pitch: a,
            value: b,
        },
        0xb0 => Message::Control {
            chan,
            number: a,
            value: b,
        },
        0xc0 => Message::Program { chan, program: a },
        0xd0 => Message::ChannelPressure { chan, value: a },
        0xe0 => Message::PitchBend {
            chan,
            value: joined,
        },
        _ => match status {
            0xf1 => Message::TimeCode(a),
            0xf2 => Message::SongPosition(joined),
            _ => Message::SongSelect(a),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(bytes: &[u8]) -> Vec<Message> {
        Parser::new().parse(bytes)
    }

    #[test]
    fn channel_messages_with_running_status_and_realtime_inside() {
        let got = parse(&[0x93, 60, 100, 62, 0xf8, 90, 60, 0, 0xe1, 0x00, 0x40]);
        assert_eq!(
            got,
            [
                Message::NoteOn {
                    chan: 3,
                    pitch: 60,
                    vel: 100
                },
                Message::Clock,
                Message::NoteOn {
                    chan: 3,
                    pitch: 62,
                    vel: 90
                },
                Message::NoteOff {
                    chan: 3,
                    pitch: 60,
                    vel: 64
                },
                Message::PitchBend {
                    chan: 1,
                    value: 8192
                },
            ]
        );
    }

    #[test]
    fn sysex_is_kept_whole_and_a_new_status_drops_an_open_one() {
        assert_eq!(
            parse(&[0xf0, 0x7e, 0x7f, 0xfe, 0x09, 0x01, 0xf7]),
            [
                Message::ActiveSensing,
                Message::SysEx(vec![0xf0, 0x7e, 0x7f, 0x09, 0x01, 0xf7])
            ]
        );
        assert_eq!(
            parse(&[0xf0, 1, 2, 0x90, 60, 1]),
            [Message::NoteOn {
                chan: 0,
                pitch: 60,
                vel: 1
            }]
        );
        // A message that never ends costs no more than the cap.
        let mut p = Parser::new();
        assert_eq!(p.push(0xf0), None);
        for _ in 0..MAX_SYSEX * 2 {
            assert_eq!(p.push(1), None);
        }
        assert_eq!(p.push(0xf7), None, "too long: dropped");
    }

    #[test]
    fn system_common_has_no_running_status_and_stray_data_is_ignored() {
        assert_eq!(parse(&[5, 6, 0xf2, 1, 1, 7, 7]), [Message::SongPosition(129)]);
        assert_eq!(parse(&[0xf6, 0xf1, 0x25]), [Message::TuneRequest, Message::TimeCode(0x25)]);
    }

    #[test]
    fn every_message_is_read_back_from_its_bytes() {
        let all = [
            Message::NoteOff {
                chan: 1,
                pitch: 2,
                vel: 3,
            },
            Message::NoteOn {
                chan: 15,
                pitch: 127,
                vel: 127,
            },
            Message::PolyPressure {
                chan: 4,
                pitch: 5,
                value: 6,
            },
            Message::Control {
                chan: 0,
                number: 74,
                value: 9,
            },
            Message::Program {
                chan: 2,
                program: 33,
            },
            Message::ChannelPressure { chan: 3, value: 44 },
            Message::PitchBend {
                chan: 5,
                value: 16383,
            },
            Message::SysEx(vec![0xf0, 1, 0xf7]),
            Message::TimeCode(3),
            Message::SongPosition(1000),
            Message::SongSelect(2),
            Message::TuneRequest,
            Message::Clock,
            Message::Start,
            Message::Continue,
            Message::Stop,
            Message::ActiveSensing,
            Message::Reset,
        ];
        let mut bytes = Vec::new();
        for m in &all {
            m.encode(&mut bytes);
        }
        assert_eq!(parse(&bytes), all);
    }
}
