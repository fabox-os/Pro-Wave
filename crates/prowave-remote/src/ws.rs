//! WebSocket (RFC 6455), the small part a remote control needs: the handshake and short,
//! unfragmented text messages. Anything else a client sends ends its connection.
use crate::sha1::{base64, sha1};
use std::io::{self, Read, Write};

/// The longest message a client may send, in bytes.
pub(crate) const MAX_MESSAGE: usize = 4 * 1024;

/// `Sec-WebSocket-Accept` for a client's `Sec-WebSocket-Key`.
pub(crate) fn accept_key(key: &str) -> String {
    let mut data = key.trim().as_bytes().to_vec();
    data.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64(&sha1(&data))
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Frame {
    Text(String),
    Ping(Vec<u8>),
    Pong,
    Close,
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

/// Reads one client frame. The stream is untrusted: the frame must be final, masked (as every
/// client frame must be) and at most [`MAX_MESSAGE`] long, and text must be UTF-8.
pub(crate) fn read_frame(r: &mut impl Read) -> io::Result<Frame> {
    let mut head = [0u8; 2];
    r.read_exact(&mut head)?;
    let (fin, reserved, opcode) = (head[0] & 0x80 != 0, head[0] & 0x70, head[0] & 0x0F);
    let (masked, short) = (head[1] & 0x80 != 0, head[1] & 0x7F);
    if !fin || reserved != 0 || !masked {
        return Err(invalid("fragmented, extended or unmasked frame"));
    }
    let len = match short {
        126 => {
            let mut b = [0u8; 2];
            r.read_exact(&mut b)?;
            usize::from(u16::from_be_bytes(b))
        }
        127 => return Err(invalid("frame too long")),
        n => usize::from(n),
    };
    // Control frames carry at most 125 bytes.
    if len > MAX_MESSAGE || (opcode >= 8 && len > 125) {
        return Err(invalid("frame too long"));
    }
    let mut mask = [0u8; 4];
    r.read_exact(&mut mask)?;
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    for (i, b) in payload.iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
    match opcode {
        0x1 => String::from_utf8(payload)
            .map(Frame::Text)
            .map_err(|_| invalid("text is not UTF-8")),
        0x8 => Ok(Frame::Close),
        0x9 => Ok(Frame::Ping(payload)),
        0xA => Ok(Frame::Pong),
        _ => Err(invalid("unsupported frame")),
    }
}

/// Writes one server frame (final, unmasked).
pub(crate) fn write_frame(w: &mut impl Write, opcode: u8, payload: &[u8]) -> io::Result<()> {
    let mut frame = Vec::with_capacity(payload.len() + 10);
    frame.push(0x80 | opcode);
    match payload.len() {
        n if n < 126 => frame.push(n as u8),
        n if n <= usize::from(u16::MAX) => {
            frame.push(126);
            frame.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            frame.push(127);
            frame.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    frame.extend_from_slice(payload);
    w.write_all(&frame)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn masked(opcode: u8, payload: &[u8]) -> Vec<u8> {
        let mask = [7u8, 1, 200, 33];
        let mut f = vec![0x80 | opcode];
        if payload.len() < 126 {
            f.push(0x80 | payload.len() as u8);
        } else {
            f.push(0x80 | 126);
            f.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        f.extend_from_slice(&mask);
        f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        f
    }

    #[test]
    fn the_accept_key_of_the_rfc_example() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn a_masked_text_frame_is_read_back() {
        let long = "x".repeat(300);
        for text in ["hello", long.as_str()] {
            let frame = masked(1, text.as_bytes());
            assert_eq!(
                read_frame(&mut frame.as_slice()).unwrap(),
                Frame::Text(text.to_string())
            );
        }
        let ping = masked(9, b"hi");
        assert_eq!(
            read_frame(&mut ping.as_slice()).unwrap(),
            Frame::Ping(b"hi".to_vec())
        );
    }

    #[test]
    fn unmasked_fragmented_long_and_bad_frames_are_refused() {
        let unmasked = [0x81, 0x02, b'h', b'i'];
        assert!(read_frame(&mut unmasked.as_slice()).is_err());
        let mut fragment = masked(1, b"a");
        fragment[0] = 0x01;
        assert!(read_frame(&mut fragment.as_slice()).is_err());
        assert!(read_frame(&mut masked(1, &[0xFF, 0xFE]).as_slice()).is_err());
        assert!(read_frame(&mut masked(2, b"binary").as_slice()).is_err());
        assert!(read_frame(&mut masked(1, &vec![b'a'; MAX_MESSAGE + 1]).as_slice()).is_err());
        let huge = [
            0x81u8,
            0x80 | 127,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
        ];
        assert!(read_frame(&mut huge.as_slice()).is_err());
        assert!(read_frame(&mut [0x81u8].as_slice()).is_err());
    }

    #[test]
    fn server_frames_carry_their_length() {
        let mut out = Vec::new();
        write_frame(&mut out, 1, &[b'a'; 200]).unwrap();
        assert_eq!(out[..4], [0x81, 126, 0, 200]);
    }
}
