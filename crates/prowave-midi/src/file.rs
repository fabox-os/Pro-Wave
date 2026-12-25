//! The contents of a MIDI file, as both readers ([`crate::smf`] and [`crate::clip`]) give
//! them: tracks of notes and events, times in ticks.

/// A note: ticks from the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct FileNote {
    pub start: u64,
    pub len: u64,
    pub pitch: u8,
    pub vel: u8,
    /// MIDI channel, 0-15.
    pub chan: u8,
    /// Articulation ID, 0 for none.
    pub art: u8,
}

/// A controller, pitch bend, pressure, program change or SysEx byte, at a tick. `num` is a
/// controller number 0-127 or one of [`crate::kind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct FileControl {
    pub tick: u64,
    pub num: u8,
    pub val: u16,
    pub chan: u8,
}

/// The notes of one channel of one track (or of a whole MPE track), and what else it plays.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct FileTrack {
    pub name: String,
    /// 0-based. For an MPE track, its manager channel.
    pub channel: u8,
    pub notes: Vec<FileNote>,
    /// In tick order.
    pub controls: Vec<FileControl>,
    /// The program change the track starts with.
    pub program: Option<u8>,
    /// Lyric syllables, as (tick, text).
    pub lyrics: Vec<(u64, String)>,
    /// MIDI Polyphonic Expression: each note has a channel of its own, and the pitch bend,
    /// pressure and controller 74 on it belong to that note.
    pub mpe: bool,
    /// Every event is written on its own channel rather than on [`FileTrack::channel`].
    pub own_channels: bool,
}

/// A key signature: sharps (positive) or flats (negative), and whether it is minor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct KeySig {
    pub tick: u64,
    pub sharps: i8,
    pub minor: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct MidiFile {
    /// Ticks to a quarter note (0 for an SMPTE-timed file).
    pub ppq: u16,
    /// Ticks a second for an SMPTE-timed file (0 for a metrical one). Its ticks are absolute
    /// time.
    pub smpte_ticks_per_second: f64,
    /// (tick, beats per minute), sorted.
    pub tempos: Vec<(u64, f64)>,
    /// (tick, numerator, denominator), sorted.
    pub signatures: Vec<(u64, u8, u8)>,
    /// (tick, name), sorted: the file's markers.
    pub markers: Vec<(u64, String)>,
    /// Sorted by tick.
    pub keys: Vec<KeySig>,
    pub tracks: Vec<FileTrack>,
}

/// Most notes read from one file, and most tracks made from it.
pub const MAX_NOTES: usize = 2_000_000;
pub const MAX_TRACKS: usize = 512;
/// Most controller and other events read from one file.
pub const MAX_EVENTS: usize = 4_000_000;
/// Most tempo, signature and key changes, markers and lyric syllables taken from a file.
pub const MAX_META: usize = 4096;
/// The most bytes of SysEx a file may carry in all (a huge message is dropped).
pub const MAX_SYSEX_BYTES: usize = 65536;

/// A text from a file: trimmed, at most 64 characters, without control characters.
pub(crate) fn text_of(data: &[u8]) -> String {
    String::from_utf8_lossy(data)
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(64)
        .collect()
}
