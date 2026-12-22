//! Apple Loops tags: the category, genre, key, beat count and so on that Logic Pro and
//! GarageBand show in their Loop Browsers, read from a loop's `.caf` or `.aif` file.
mod aiff;
mod caf;
mod midi;

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

pub(crate) use caf::LOOP_UUID;

/// Tempos outside this range are not shown (a wrong beat count would give one).
const TEMPO_RANGE: std::ops::RangeInclusive<f32> = 20.0..=400.0;

/// What the metadata of an Apple Loop says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoopTags {
    /// Instrument category, such as "Bass", and its subcategory, such as "Electric Bass".
    pub category: String,
    pub subcategory: String,
    pub genre: String,
    pub descriptors: Vec<String>,
    /// The number of beats; a one-shot has none.
    pub beats: Option<u32>,
    pub time_signature: String,
    /// The root note, such as "A" or "F#", and the scale ("major", "minor", "both", ...).
    pub key: String,
    pub key_type: String,
    /// Beats per minute (quarter notes), from the beat count and the duration, when both are
    /// known.
    pub tempo: Option<f32>,
    /// A software-instrument loop (green): the file holds the notes as MIDI too.
    pub midi: bool,
}

impl LoopTags {
    /// The key as the browser shows it: "Am" for A minor, "A" for A major or either scale.
    pub fn key_text(&self) -> String {
        if self.key.is_empty() {
            return String::new();
        }
        if self.key_type == "minor" {
            format!("{}m", self.key)
        } else {
            self.key.clone()
        }
    }

    /// One line for the browser: tempo, key and category, for example "128 BPM · Am · Bass".
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(tempo) = self.tempo {
            parts.push(format!("{tempo:.0} BPM"));
        }
        let key = self.key_text();
        if !key.is_empty() {
            parts.push(key);
        }
        if !self.category.is_empty() {
            parts.push(self.category.clone());
        }
        parts.join(" · ")
    }

    /// Whether `needle` (lower case) appears in the tags: category, subcategory, genre,
    /// descriptors, key, time signature or tempo.
    pub fn matches(&self, needle: &str) -> bool {
        let text = |s: &str| s.to_lowercase().contains(needle);
        text(&self.category)
            || text(&self.subcategory)
            || text(&self.genre)
            || self.descriptors.iter().any(|d| text(d))
            || text(&self.key_text())
            || text(&self.time_signature)
            || self
                .tempo
                .is_some_and(|t| format!("{t:.0} bpm").contains(needle))
    }
}

/// Whether the file name can be that of an Apple Loop.
pub fn may_be_loop(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        ["caf", "aif", "aiff", "aifc"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    })
}

/// The tags of the Apple Loop at `path`, if it has Apple Loop metadata.
pub fn read_file(path: &Path) -> Option<LoopTags> {
    if !may_be_loop(path) {
        return None;
    }
    let caf = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("caf"));
    let mut r = BufReader::new(File::open(path).ok()?);
    let mut tags = if caf {
        caf::read_tags(&mut r)
    } else {
        aiff::read_tags(&mut r)
    }?;
    tags.midi = midi::locate(&mut r).is_some();
    Some(tags)
}

/// The MIDI file inside the software-instrument loop at `path`, if it has one.
pub fn read_midi(path: &Path) -> Option<Vec<u8>> {
    if !may_be_loop(path) {
        return None;
    }
    midi::read(&mut BufReader::new(File::open(path).ok()?))
}
