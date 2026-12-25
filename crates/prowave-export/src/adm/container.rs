//! The chunks of the file: `fmt `, `chna`, `axml`, `data` and `dbmd`, in a RIFF file or,
//! past 4 GB, in an RF64 file (EBU Tech 3306) with its `ds64` chunk, as the profile asks.

use std::io::{self, Write};

/// Bits of a sample.
const BITS: u16 = 24;
/// Past this many bytes after the first eight, the sizes no longer fit 32 bits.
const RIFF_LIMIT: u64 = u32::MAX as u64 - 1;

pub(super) struct Layout {
    pub channels: u16,
    pub sample_rate: u32,
    pub frames: u64,
}

fn chunk(out: &mut dyn Write, id: &[u8; 4], body: &[u8]) -> io::Result<()> {
    let len = u32::try_from(body.len()).map_err(io::Error::other)?;
    out.write_all(id)?;
    out.write_all(&len.to_le_bytes())?;
    out.write_all(body)?;
    if body.len() % 2 == 1 {
        out.write_all(&[0])?;
    }
    Ok(())
}

/// The bytes a chunk of `len` takes in the file.
fn spaced(len: u64) -> u64 {
    8 + len + len % 2
}

impl Layout {
    pub(super) fn data_len(&self) -> u64 {
        self.frames * u64::from(self.channels) * u64::from(BITS / 8)
    }

    /// Everything before the first sample. `dbmd_len` is the size of the chunk that follows
    /// the samples.
    pub(super) fn header(
        &self,
        out: &mut dyn Write,
        chna: &[u8],
        axml: &[u8],
        dbmd_len: u64,
    ) -> io::Result<()> {
        let block = self.channels * (BITS / 8);
        let mut fmt = Vec::with_capacity(16);
        fmt.extend(1u16.to_le_bytes());
        fmt.extend(self.channels.to_le_bytes());
        fmt.extend(self.sample_rate.to_le_bytes());
        fmt.extend((self.sample_rate * u32::from(block)).to_le_bytes());
        fmt.extend(block.to_le_bytes());
        fmt.extend(BITS.to_le_bytes());
        let data = self.data_len();
        // "WAVE" and the chunks.
        let size = 4
            + spaced(fmt.len() as u64)
            + spaced(chna.len() as u64)
            + spaced(axml.len() as u64)
            + spaced(data)
            + spaced(dbmd_len);
        let large = size > RIFF_LIMIT;
        if large {
            out.write_all(b"RF64")?;
            out.write_all(&u32::MAX.to_le_bytes())?;
            out.write_all(b"WAVE")?;
            let mut ds64 = Vec::with_capacity(28);
            ds64.extend((size + spaced(28)).to_le_bytes());
            ds64.extend(data.to_le_bytes());
            ds64.extend(self.frames.to_le_bytes());
            ds64.extend(0u32.to_le_bytes());
            chunk(out, b"ds64", &ds64)?;
        } else {
            out.write_all(b"RIFF")?;
            out.write_all(&(size as u32).to_le_bytes())?;
            out.write_all(b"WAVE")?;
        }
        chunk(out, b"fmt ", &fmt)?;
        chunk(out, b"chna", chna)?;
        chunk(out, b"axml", axml)?;
        out.write_all(b"data")?;
        let len = if large { u32::MAX } else { data as u32 };
        out.write_all(&len.to_le_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_past_four_gigabytes_is_rf64_with_its_sizes() {
        // Two hours of 128 channels.
        let layout = Layout {
            channels: 128,
            sample_rate: 48_000,
            frames: 48_000 * 7_200,
        };
        let mut head = Vec::new();
        layout
            .header(&mut head, &[0; 4], b"<x/>", 78)
            .unwrap_or_default();
        assert_eq!(&head[..4], b"RF64");
        assert_eq!(&head[12..16], b"ds64");
        let number =
            |at: usize| u64::from_le_bytes(head[at..at + 8].try_into().unwrap_or_default());
        assert_eq!(number(28), layout.data_len());
        assert_eq!(number(36), layout.frames);
        // Everything after the first eight bytes: the header, the samples and the last chunk.
        let total = head.len() as u64 + layout.data_len() + spaced(78);
        assert_eq!(number(20), total - 8);
        assert_eq!(&head[head.len() - 4..], &u32::MAX.to_le_bytes());
    }
}
