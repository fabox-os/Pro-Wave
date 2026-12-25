//! The names the Step Sequencer and the Drummer Editor show: notes, drums, rows, styles.
use crate::i18n::{tr, trf};
use crate::pattern::{drums, parts, Direction, DrumStyle};

pub const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Logic's name for a pitch: 60 is C3.
pub fn note_name(pitch: u8) -> String {
    format!(
        "{}{}",
        NOTE_NAMES[pitch as usize % 12],
        pitch as i32 / 12 - 2
    )
}

/// The name of a General MIDI drum pitch the kit plays.
pub fn drum_name(pitch: u8) -> Option<String> {
    use drums::*;
    let tom = |n: u32| trf("Tom {}", &[&n]);
    Some(match pitch {
        KICK => tr("Kick").into(),
        SNARE => tr("Snare").into(),
        ELECTRIC_SNARE => tr("Electric Snare").into(),
        CLAP => tr("Clap").into(),
        CLOSED_HAT => tr("Closed Hi-Hat").into(),
        PEDAL_HAT => tr("Pedal Hi-Hat").into(),
        OPEN_HAT => tr("Open Hi-Hat").into(),
        CRASH => tr("Crash").into(),
        RIDE => tr("Ride").into(),
        TAMBOURINE => tr("Tambourine").into(),
        COWBELL => tr("Cowbell").into(),
        TOM_HIGH => tom(1),
        TOM_MID_HIGH => tom(2),
        TOM_MID => tom(3),
        TOM_LOW => tom(4),
        TOM_FLOOR => tom(5),
        TOM_FLOOR_LOW => tom(6),
        _ => return None,
    })
}

pub fn row_name(pitch: u8, drums: bool) -> String {
    drums
        .then(|| drum_name(pitch))
        .flatten()
        .unwrap_or_else(|| note_name(pitch))
}

/// The name of a pattern row: a Drum Machine's own pad (a sample pad shows its file), else a
/// General MIDI drum on a drum track, else the note.
pub fn row_label(pitch: u8, drums: bool, kit: Option<&crate::drum_kit::DrumsUse>) -> String {
    if let Some(pad) = kit.and_then(|_| prowave_engine::drum_machine::pad_of(pitch)) {
        if let Some(kit) = kit {
            return kit.pad_label(pad);
        }
    }
    row_name(pitch, drums)
}

pub fn direction_name(d: Direction) -> &'static str {
    match d {
        Direction::Forward => tr("Forward"),
        Direction::Backward => tr("Backward"),
        Direction::PingPong => tr("Ping-Pong"),
        Direction::Random => tr("Random"),
        Direction::Shuffle => tr("Shuffle"),
        Direction::Pendulum => tr("Pendulum"),
        Direction::Wander => tr("Wander"),
    }
}

pub fn part_name(part: u8) -> &'static str {
    match part {
        parts::KICK => tr("Kick"),
        parts::SNARE => tr("Snare"),
        parts::HIHAT => tr("Hi-Hat"),
        parts::TOMS => tr("Toms"),
        parts::CYMBALS => tr("Cymbals"),
        _ => tr("Percussion"),
    }
}

pub fn style_name(style: DrumStyle) -> &'static str {
    match style {
        DrumStyle::Rock => tr("Rock"),
        DrumStyle::Pop => tr("Pop"),
        DrumStyle::Funk => tr("Funk"),
        DrumStyle::Jazz => tr("Jazz"),
        DrumStyle::HipHop => tr("Hip Hop"),
        DrumStyle::Electronic => tr("Electronic"),
    }
}
