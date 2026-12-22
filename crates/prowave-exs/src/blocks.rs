//! The block chain of an `.exs` file: each block is an 84-byte header (byte order and type,
//! data size, object number, flags, a four-letter magic and a 64-byte name) and its data.

use crate::{ByteOrder, Error};

/// Every block starts with this header; the block's data follows it.
pub(crate) const BLOCK_HEADER: usize = 84;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Header,
    Zone,
    Group,
    Sample,
    Parameters,
    /// A block only Logic itself uses (layouts, property lists, output names).
    Other,
}

/// One block: its kind, its name and its data.
pub(crate) struct Block<'a> {
    pub(crate) kind: Kind,
    pub(crate) name: &'a [u8],
    pub(crate) data: &'a [u8],
}

/// The kind a header's first four bytes name: byte order flag, version (1.0 in either byte
/// order) and the type, whose upper half marks the newer (0x40) and big-endian (0x80) forms.
pub(crate) fn kind_of(head: [u8; 4]) -> Option<Kind> {
    let [order, major, minor, kind] = head;
    let versioned = matches!((major, minor), (1, 0) | (0, 1));
    if order > 1 || !versioned || !matches!(kind & 0xf0, 0 | 0x40 | 0x80) {
        return None;
    }
    Some(match kind & 0x0f {
        0 => Kind::Header,
        1 => Kind::Zone,
        2 => Kind::Group,
        3 => Kind::Sample,
        4 => Kind::Parameters,
        _ => Kind::Other,
    })
}

/// The data size of the block at `at`, which must have a whole header in `bytes`.
fn size_of(bytes: &[u8], at: usize, order: ByteOrder) -> usize {
    let size = read_u32(bytes, at + 4, order) as usize;
    // The big-endian form marks its type byte and sets the size's bit 15 too.
    if order == ByteOrder::Big && bytes[at + 3] & 0x80 != 0 {
        size & 0x7fff
    } else {
        size
    }
}

/// The byte order of the file. The first byte says big-endian when it is 0; otherwise the
/// numbers can still be in either order (the legacy layout), and what tells them apart is the
/// block chain: a size read in the wrong order is enormous and runs past the file.
/// Little-endian wins a tie.
pub(crate) fn detect(bytes: &[u8]) -> Result<ByteOrder, Error> {
    if bytes.len() < BLOCK_HEADER {
        return Err(Error::NotExs);
    }
    if bytes[0] == 0 {
        return if plausible(bytes, ByteOrder::Big) {
            Ok(ByteOrder::Big)
        } else {
            Err(Error::NotExs)
        };
    }
    if plausible(bytes, ByteOrder::Little) {
        Ok(ByteOrder::Little)
    } else if plausible(bytes, ByteOrder::Big) {
        Ok(ByteOrder::Big)
    } else {
        Err(Error::NotExs)
    }
}

fn head_at(bytes: &[u8], at: usize) -> [u8; 4] {
    [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
}

/// Whether the first (and, when present, second) block can be walked in `order`: the first
/// block is a header, and the next block's declared size stays inside the file. This is enough
/// to tell the orders apart without rejecting a truncated file early.
fn plausible(bytes: &[u8], order: ByteOrder) -> bool {
    if kind_of(head_at(bytes, 0)) != Some(Kind::Header) {
        return false;
    }
    let total = match BLOCK_HEADER.checked_add(size_of(bytes, 0, order)) {
        Some(total) if total <= bytes.len() => total,
        _ => return false,
    };
    if bytes.len() - total < BLOCK_HEADER {
        // Nothing, or a partial block: the header is still recognisable, so let the walk
        // report it.
        return true;
    }
    if kind_of(head_at(bytes, total)).is_none() {
        return false;
    }
    BLOCK_HEADER
        .checked_add(size_of(bytes, total, order))
        .is_some_and(|second| second <= bytes.len() - total)
}

/// The block at `offset`, and the offset of the next one. `first` must be the header block.
pub(crate) fn read(
    bytes: &[u8],
    offset: usize,
    order: ByteOrder,
    first: bool,
) -> Result<(Block<'_>, usize), Error> {
    if bytes.len() - offset < BLOCK_HEADER {
        return Err(Error::Truncated);
    }
    let kind = match kind_of(head_at(bytes, offset)) {
        Some(_) if first => Kind::Header,
        Some(kind) => kind,
        None => {
            return Err(Error::BadSignature {
                signature: read_u32(bytes, offset, order),
            })
        }
    };
    let total = BLOCK_HEADER
        .checked_add(size_of(bytes, offset, order))
        .ok_or(Error::Truncated)?;
    if total > bytes.len() - offset {
        return Err(Error::Truncated);
    }
    let block = Block {
        kind,
        name: &bytes[offset + 20..offset + BLOCK_HEADER],
        data: &bytes[offset + BLOCK_HEADER..offset + total],
    };
    Ok((block, offset + total))
}

/// A block string: NUL-terminated UTF-8, decoded lossily so a bad byte does not lose the name.
pub(crate) fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end])
        .trim_end()
        .to_string()
}

/// Reads a `u32`; the caller checks that the four bytes are in range.
pub(crate) fn read_u32(bytes: &[u8], at: usize, order: ByteOrder) -> u32 {
    let b = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
    match order {
        ByteOrder::Little => u32::from_le_bytes(b),
        ByteOrder::Big => u32::from_be_bytes(b),
    }
}

/// Reads a `u16`; the caller checks that the two bytes are in range.
pub(crate) fn read_u16(bytes: &[u8], at: usize, order: ByteOrder) -> u16 {
    let b = [bytes[at], bytes[at + 1]];
    match order {
        ByteOrder::Little => u16::from_le_bytes(b),
        ByteOrder::Big => u16::from_be_bytes(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_bytes_name_the_kind_in_every_form() {
        assert_eq!(kind_of([1, 1, 0, 0]), Some(Kind::Header));
        assert_eq!(kind_of([1, 1, 0, 0x40]), Some(Kind::Header));
        assert_eq!(kind_of([1, 1, 0, 0x41]), Some(Kind::Zone));
        assert_eq!(kind_of([0, 0, 1, 0x82]), Some(Kind::Group));
        assert_eq!(kind_of([1, 1, 0, 3]), Some(Kind::Sample));
        assert_eq!(kind_of([1, 1, 0, 4]), Some(Kind::Parameters));
        assert_eq!(kind_of([1, 1, 0, 8]), Some(Kind::Other));
        assert_eq!(kind_of([1, 1, 0, 0x0a]), Some(Kind::Other));
        assert_eq!(kind_of([2, 1, 0, 0]), None);
        assert_eq!(kind_of([1, 2, 0, 0]), None);
        assert_eq!(kind_of([1, 1, 0, 0x20]), None);
    }

    #[test]
    fn text_stops_at_a_nul_and_survives_bad_utf8() {
        assert_eq!(text(b"Kick\0rest"), "Kick");
        assert_eq!(text(b"A\xffB"), "A\u{fffd}B");
    }
}
