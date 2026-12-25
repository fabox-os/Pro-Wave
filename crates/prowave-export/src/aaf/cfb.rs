//! Writing a Compound File (Microsoft's [MS-CFB]), the container of an AAF file, with 4096-byte
//! sectors. Write only: every stream is laid down as one run of sectors, so the allocation
//! tables are worked out at the end.
//!
//! [MS-CFB]: https://learn.microsoft.com/openspecs/windows_protocols/ms-cfb
use std::io::{self, Seek, SeekFrom, Write};

const SECTOR: usize = 4096;
/// Streams shorter than this live in the mini stream (the format requires it).
const MINI_CUTOFF: usize = 4096;
const MINI_SECTOR: usize = 64;
const PER_FAT: u64 = (SECTOR / 4) as u64;
/// FAT sector numbers the header holds itself.
const HEADER_DIFAT: u64 = 109;

const DIFAT_SECTOR: u32 = 0xFFFF_FFFC;
const FAT_SECTOR: u32 = 0xFFFF_FFFD;
const END: u32 = 0xFFFF_FFFE;
const FREE: u32 = 0xFFFF_FFFF;
const NO_ENTRY: u32 = 0xFFFF_FFFF;
/// The most sectors: the numbers above are not sector numbers.
const MAX_SECTORS: u64 = 0xFFFF_FFF0;

pub(super) type ClassId = [u8; 16];

/// The root directory entry, the parent of everything.
pub(super) const ROOT: usize = 0;

/// Where a stream's bytes are.
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed {
    start: u32,
    size: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Storage = 1,
    Stream = 2,
    Root = 5,
}

struct Entry {
    name: Vec<u16>,
    kind: Kind,
    class: ClassId,
    children: Vec<usize>,
    at: Placed,
}

pub(super) struct Compound<W: Write + Seek> {
    out: W,
    /// The next free sector. Sector `n` starts at byte `(n + 1) * SECTOR`.
    next: u64,
    /// Runs of sectors (first, count), each a chain.
    chains: Vec<(u32, u32)>,
    entries: Vec<Entry>,
    mini: Vec<u8>,
    mini_fat: Vec<u32>,
}

fn too_big() -> io::Error {
    io::Error::other("the file would be too big for a compound file")
}

impl<W: Write + Seek> Compound<W> {
    /// A compound file whose root storage has class `root`.
    pub(super) fn new(mut out: W, root: ClassId) -> io::Result<Self> {
        out.write_all(&[0; SECTOR])?;
        let entry = Entry {
            name: "Root Entry".encode_utf16().collect(),
            kind: Kind::Root,
            class: root,
            children: Vec::new(),
            at: Placed {
                start: END,
                size: 0,
            },
        };
        Ok(Self {
            out,
            next: 0,
            chains: Vec::new(),
            entries: vec![entry],
            mini: Vec::new(),
            mini_fat: Vec::new(),
        })
    }

    /// Writes `bytes` as sectors of their own, padded to a whole sector.
    fn sectors(&mut self, bytes: &[u8]) -> io::Result<u32> {
        if bytes.is_empty() {
            return Ok(END);
        }
        let count = bytes.len().div_ceil(SECTOR) as u64;
        if self.next + count >= MAX_SECTORS {
            return Err(too_big());
        }
        let start = self.next as u32;
        self.out.write_all(bytes)?;
        let pad = (count as usize) * SECTOR - bytes.len();
        self.out.write_all(&[0; SECTOR][..pad])?;
        self.next += count;
        self.chains.push((start, count as u32));
        Ok(start)
    }

    /// Stores the bytes of a stream; [`Self::stream`] names them.
    pub(super) fn place(&mut self, bytes: &[u8]) -> io::Result<Placed> {
        let size = bytes.len() as u64;
        if bytes.is_empty() {
            return Ok(Placed { start: END, size });
        }
        if bytes.len() >= MINI_CUTOFF {
            let start = self.sectors(bytes)?;
            return Ok(Placed { start, size });
        }
        let start = self.mini_fat.len() as u32;
        let count = bytes.len().div_ceil(MINI_SECTOR) as u32;
        self.mini_fat
            .extend((start + 1..start + count).chain([END]));
        self.mini.extend_from_slice(bytes);
        self.mini.resize(self.mini_fat.len() * MINI_SECTOR, 0);
        Ok(Placed { start, size })
    }

    fn entry(
        &mut self,
        parent: usize,
        name: &str,
        kind: Kind,
        class: ClassId,
        at: Placed,
    ) -> io::Result<usize> {
        let name: Vec<u16> = name.encode_utf16().collect();
        if name.is_empty() || name.len() > 31 {
            return Err(io::Error::other("a compound file name has 1 to 31 letters"));
        }
        let id = self.entries.len();
        self.entries.push(Entry {
            name,
            kind,
            class,
            children: Vec::new(),
            at,
        });
        self.entries[parent].children.push(id);
        Ok(id)
    }

    /// A storage (a folder) in `parent`.
    pub(super) fn storage(
        &mut self,
        parent: usize,
        name: &str,
        class: ClassId,
    ) -> io::Result<usize> {
        let at = Placed { start: 0, size: 0 };
        self.entry(parent, name, Kind::Storage, class, at)
    }

    /// Names placed bytes as a stream of `parent`.
    pub(super) fn stream(&mut self, parent: usize, name: &str, at: Placed) -> io::Result<()> {
        self.entry(parent, name, Kind::Stream, [0; 16], at)?;
        Ok(())
    }

    /// Writes the directory, the allocation tables and the header.
    pub(super) fn finish(mut self, header_class: ClassId) -> io::Result<W> {
        let mini = std::mem::take(&mut self.mini);
        let mini_start = self.sectors(&mini)?;
        self.entries[ROOT].at = Placed {
            start: mini_start,
            size: mini.len() as u64,
        };
        let mini_fat = std::mem::take(&mut self.mini_fat);
        let mut table: Vec<u8> = mini_fat.iter().flat_map(|n| n.to_le_bytes()).collect();
        table.resize(table.len().div_ceil(SECTOR) * SECTOR, 0xFF);
        let mini_fat_sectors = (table.len() / SECTOR) as u32;
        let mini_fat_start = self.sectors(&table)?;

        let directory = self.directory();
        let directory_sectors = (directory.len() / SECTOR) as u32;
        let directory_start = self.sectors(&directory)?;

        // The FAT also covers itself and the DIFAT sectors.
        let used = self.next;
        let (mut fats, mut difats) = (0u64, 0u64);
        loop {
            let need = (used + fats + difats).div_ceil(PER_FAT);
            let extra = need.saturating_sub(HEADER_DIFAT).div_ceil(PER_FAT - 1);
            if need == fats && extra == difats {
                break;
            }
            (fats, difats) = (need, extra);
        }
        if used + fats + difats >= MAX_SECTORS {
            return Err(too_big());
        }
        let mut fat = vec![FREE; (fats * PER_FAT) as usize];
        for &(start, count) in &self.chains {
            for n in start..start + count {
                fat[n as usize] = if n + 1 == start + count { END } else { n + 1 };
            }
        }
        let fat_start = used;
        let difat_start = used + fats;
        for n in 0..fats {
            fat[(fat_start + n) as usize] = FAT_SECTOR;
        }
        for n in 0..difats {
            fat[(difat_start + n) as usize] = DIFAT_SECTOR;
        }
        let bytes: Vec<u8> = fat.iter().flat_map(|n| n.to_le_bytes()).collect();
        self.out.write_all(&bytes)?;
        let fat_sector = |n: u64| (fat_start + n) as u32;
        for d in 0..difats {
            let first = HEADER_DIFAT + d * (PER_FAT - 1);
            let mut sector: Vec<u32> = (first..first + PER_FAT - 1)
                .map(|n| if n < fats { fat_sector(n) } else { FREE })
                .collect();
            sector.push(if d + 1 < difats {
                (difat_start + d + 1) as u32
            } else {
                END
            });
            let bytes: Vec<u8> = sector.iter().flat_map(|n| n.to_le_bytes()).collect();
            self.out.write_all(&bytes)?;
        }

        let mut header = Vec::with_capacity(512);
        header.extend_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
        header.extend_from_slice(&header_class);
        for n in [0x3Eu16, 4, 0xFFFE, 12, 6] {
            header.extend_from_slice(&n.to_le_bytes());
        }
        header.extend_from_slice(&[0; 6]);
        let first_difat = if difats > 0 { difat_start as u32 } else { END };
        for n in [
            directory_sectors,
            fats as u32,
            directory_start,
            0,
            MINI_CUTOFF as u32,
            mini_fat_start,
            mini_fat_sectors,
            first_difat,
            difats as u32,
        ] {
            header.extend_from_slice(&n.to_le_bytes());
        }
        for n in 0..HEADER_DIFAT {
            let sector = if n < fats { fat_sector(n) } else { FREE };
            header.extend_from_slice(&sector.to_le_bytes());
        }
        self.out.seek(SeekFrom::Start(0))?;
        self.out.write_all(&header)?;
        self.out.seek(SeekFrom::End(0))?;
        Ok(self.out)
    }

    /// The directory sectors: each storage's children form a balanced red-black tree, ordered
    /// by length of name and then by the upper-case letters.
    fn directory(&mut self) -> Vec<u8> {
        let count = self.entries.len();
        // (left, right, child, black)
        let mut links = vec![(NO_ENTRY, NO_ENTRY, NO_ENTRY, true); count];
        for id in 0..count {
            let mut children = std::mem::take(&mut self.entries[id].children);
            children.sort_by_cached_key(|&c| {
                let name = &self.entries[c].name;
                let upper: Vec<u16> = name
                    .iter()
                    .map(|&u| match u8::try_from(u) {
                        Ok(b) => u16::from(b.to_ascii_uppercase()),
                        Err(_) => u,
                    })
                    .collect();
                (name.len(), upper)
            });
            // Only the deepest level of a balanced tree is incomplete: colouring it red gives
            // every path the same number of black nodes.
            let height = usize::BITS - children.len().leading_zeros();
            let full = (children.len() + 1).is_power_of_two();
            links[id].2 = tree(&children, 1, if full { 0 } else { height }, &mut links);
        }
        let mut out = Vec::with_capacity(count.div_ceil(SECTOR / 128) * SECTOR);
        for (entry, link) in self.entries.iter().zip(&links) {
            let mut name = [0u8; 64];
            for (to, unit) in name.chunks_mut(2).zip(&entry.name) {
                to.copy_from_slice(&unit.to_le_bytes());
            }
            out.extend_from_slice(&name);
            out.extend_from_slice(&((entry.name.len() as u16 + 1) * 2).to_le_bytes());
            out.push(entry.kind as u8);
            out.push(u8::from(link.3));
            for n in [link.0, link.1, link.2] {
                out.extend_from_slice(&n.to_le_bytes());
            }
            out.extend_from_slice(&entry.class);
            out.extend_from_slice(&[0; 20]);
            out.extend_from_slice(&entry.at.start.to_le_bytes());
            out.extend_from_slice(&entry.at.size.to_le_bytes());
        }
        while out.len() % SECTOR != 0 {
            let mut unused = [0u8; 128];
            unused[68..80].fill(0xFF);
            out.extend_from_slice(&unused);
        }
        out
    }
}

/// Links `ids` (in order) as a balanced tree and returns its top; nodes at depth `red` are red.
fn tree(ids: &[usize], depth: u32, red: u32, links: &mut [(u32, u32, u32, bool)]) -> u32 {
    if ids.is_empty() {
        return NO_ENTRY;
    }
    let middle = ids.len() / 2;
    let id = ids[middle];
    links[id].0 = tree(&ids[..middle], depth + 1, red, links);
    links[id].1 = tree(&ids[middle + 1..], depth + 1, red, links);
    links[id].3 = depth != red;
    id as u32
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Read;

    /// Skips over zeros instead of writing them, so that a big test file takes no room.
    struct Sparse(File);

    impl Write for Sparse {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.len() >= SECTOR && bytes.iter().all(|&b| b == 0) {
                self.0.seek(SeekFrom::Current(bytes.len() as i64))?;
                return Ok(bytes.len());
            }
            self.0.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }

    impl Seek for Sparse {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.0.seek(to)
        }
    }

    #[test]
    fn a_file_past_the_header_s_fat_list_chains_difat_sectors() {
        let file = tempfile::tempfile().unwrap();
        let mut compound = Compound::new(Sparse(file), [1; 16]).unwrap();
        // 109 FAT sectors cover 436 MiB.
        let bytes = vec![0u8; 440 << 20];
        let big = compound.place(&bytes).unwrap();
        compound.stream(ROOT, "big", big).unwrap();
        let mut file = compound.finish([2; 16]).unwrap().0;
        let mut at = |offset: u64| {
            let mut four = [0; 4];
            file.seek(SeekFrom::Start(offset)).unwrap();
            file.read_exact(&mut four).unwrap();
            u32::from_le_bytes(four)
        };
        let (fats, first_difat, difats) = (at(0x2C), at(0x44), at(0x48));
        assert!(fats > 109);
        assert_eq!(difats, 1);
        // The 110th FAT sector is listed by the DIFAT sector, which the FAT marks as one.
        let listed = at(u64::from(first_difat + 1) * 4096);
        assert_eq!(listed, at(0x4C) + 109);
        let entry = |sector: u32, at: &mut dyn FnMut(u64) -> u32| {
            let n = sector / 1024;
            let fat = if n < 109 {
                at(0x4C + 4 * u64::from(n))
            } else {
                at(u64::from(first_difat + 1) * 4096 + 4 * u64::from(n - 109))
            };
            at(u64::from(fat + 1) * 4096 + 4 * u64::from(sector % 1024))
        };
        assert_eq!(entry(first_difat, &mut at), DIFAT_SECTOR);
        assert_eq!(entry(listed, &mut at), FAT_SECTOR);
        // The stream is one chain to its end.
        let sectors = (440 << 20) / SECTOR as u32;
        assert_eq!(entry(sectors - 2, &mut at), sectors - 1);
        assert_eq!(entry(sectors - 1, &mut at), END);
    }
}
