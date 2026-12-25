//! Which icon a track shows.
use crate::model::{Track, TrackKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    Note,
    Waveform,
    DrumKit,
    DrummerTile,
    Piano,
    WoodKeys,
    Synth,
    Bass,
    Guitar,
    Mic,
    Strings,
    /// Auxiliary channel strip: lines running into a bus.
    Aux,
    /// Folder (track stack).
    Folder,
    /// VCA: three faders on a purple tile.
    Vca,
    /// External MIDI: a five-pin MIDI socket on an orange tile.
    ExternalMidi,
}

impl IconKind {
    /// Every icon, in the order the Assign Track Icon window shows them.
    pub const ALL: [IconKind; 15] = [
        IconKind::Note,
        IconKind::Waveform,
        IconKind::DrumKit,
        IconKind::DrummerTile,
        IconKind::Piano,
        IconKind::WoodKeys,
        IconKind::Synth,
        IconKind::Bass,
        IconKind::Guitar,
        IconKind::Mic,
        IconKind::Strings,
        IconKind::Aux,
        IconKind::Folder,
        IconKind::Vca,
        IconKind::ExternalMidi,
    ];

    /// The name the project file stores this icon under.
    pub fn name(self) -> &'static str {
        match self {
            IconKind::Note => "note",
            IconKind::Waveform => "waveform",
            IconKind::DrumKit => "drum_kit",
            IconKind::DrummerTile => "drummer",
            IconKind::Piano => "piano",
            IconKind::WoodKeys => "wood_keys",
            IconKind::Synth => "synth",
            IconKind::Bass => "bass",
            IconKind::Guitar => "guitar",
            IconKind::Mic => "mic",
            IconKind::Strings => "strings",
            IconKind::Aux => "aux",
            IconKind::Folder => "folder",
            IconKind::Vca => "vca",
            IconKind::ExternalMidi => "external_midi",
        }
    }

    /// The icon a project file's name stands for (`None` for an unknown name).
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// Icon drawn for a track (header, Library, inspector). As in Logic, a software instrument
/// track shows the generic green note tile until a Library patch is loaded; other tracks use
/// [`icon_kind`]. (The sound is still chosen from the name, see `patches::synth_patch`.)
pub fn track_icon(t: &Track) -> IconKind {
    // An icon the user picked (Track > Assign Track Icon) wins over the automatic one.
    if let Some(icon) = t.icon {
        icon
    } else if t.kind == TrackKind::Aux {
        IconKind::Aux
    } else if t.kind == TrackKind::Folder {
        IconKind::Folder
    } else if t.kind == TrackKind::Vca {
        IconKind::Vca
    } else if t.kind == TrackKind::ExternalMidi {
        IconKind::ExternalMidi
    } else if t.kind == TrackKind::Instrument && t.category.is_none() {
        IconKind::Note
    } else {
        icon_kind(t)
    }
}

/// Icon suggested by the track's patch category and name.
pub fn icon_kind(t: &Track) -> IconKind {
    let n = format!("{} {}", t.category.unwrap_or(""), t.name).to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| n.contains(x));
    if has(&["vocal", "vox", "voice", "mic", "choir"]) && !has(&["tape choir"]) {
        IconKind::Mic
    } else if t.kind == TrackKind::Drummer {
        IconKind::DrummerTile
    } else if has(&[
        "drum", "kick", "snare", "hat", "perc", " kit", "808", "909", "beat",
    ]) {
        IconKind::DrumKit
    } else if has(&["bass"]) {
        IconKind::Bass
    } else if has(&[
        "guitar",
        "acoustic",
        "strat",
        "nylon",
        "steel string",
        "twelve string",
    ]) {
        IconKind::Guitar
    } else if has(&["string", "violin", "cello", "orchestral", "pizzicato"]) {
        IconKind::Strings
    } else if has(&[
        "organ",
        "b3",
        "clav",
        "electric piano",
        "e-piano",
        "tine",
        "reed",
        "suitcase",
        "wurli",
        "mellotron",
        "tape ",
    ]) {
        IconKind::WoodKeys
    } else if has(&["piano", "grand", "steinway", "upright"]) {
        IconKind::Piano
    } else if has(&[
        "pad",
        "synth",
        "lead",
        "keys",
        "keyboard",
        "arpegg",
        "arp",
        "cinematic",
        "legacy",
        "saw",
        "pulse",
        "pluck",
    ]) {
        IconKind::Synth
    } else if t.kind == TrackKind::Audio {
        IconKind::Waveform
    } else {
        IconKind::Note
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
