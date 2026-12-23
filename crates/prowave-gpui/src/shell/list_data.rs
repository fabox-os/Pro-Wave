//! The made-up events and markers the list editors show until the session is connected, and how
//! their cells read and are typed.

/// The tabs of the list editors, as their lit names.
pub(super) const TABS: [&str; 4] = [
    "list events",
    "list markers",
    "list tempo",
    "list signature",
];

/// Ticks in a beat, and beats in a bar.
const BEAT: u32 = 960;
const BAR: u32 = 4 * BEAT;
const DIVISION: u32 = BEAT / 4;

/// A note of the event list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    /// Ticks from the start of the song.
    pub at: u32,
    /// 1 to 16.
    pub channel: u8,
    pub pitch: u8,
    pub velocity: u8,
    pub length: u32,
}

/// A marker of the marker list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    pub at: u32,
    pub name: String,
    pub length: u32,
}

/// `count` notes of a made-up part, in order.
pub(super) fn events(count: usize) -> Vec<Event> {
    const PITCHES: [u8; 8] = [36, 43, 48, 52, 55, 60, 64, 67];
    (0..count as u32)
        .map(|i| Event {
            at: i * DIVISION,
            channel: 1,
            pitch: PITCHES[(i as usize * 3 + i as usize / 16) % PITCHES.len()],
            velocity: 64 + (i * 37 % 60) as u8,
            length: DIVISION - 40,
        })
        .collect()
}

pub(super) fn markers() -> Vec<Marker> {
    [
        "Intro", "Verse 1", "Chorus", "Verse 2", "Bridge", "Chorus", "Outro",
    ]
    .iter()
    .enumerate()
    .map(|(i, name)| Marker {
        at: i as u32 * 8 * BAR,
        name: (*name).to_string(),
        length: 8 * BAR,
    })
    .collect()
}

/// A position as Logic writes it: bar, beat, division and tick, counted from 1.
pub(super) fn position(ticks: u32) -> String {
    format!(
        "{} {} {} {}",
        ticks / BAR + 1,
        ticks % BAR / BEAT + 1,
        ticks % BEAT / DIVISION + 1,
        ticks % DIVISION + 1
    )
}

/// A length in the same parts, counted from zero.
pub(super) fn length(ticks: u32) -> String {
    format!(
        "{} {} {} {}",
        ticks / BAR,
        ticks % BAR / BEAT,
        ticks % BEAT / DIVISION,
        ticks % DIVISION
    )
}

/// The ticks of typed parts, `from` being what each is counted from. Parts left out are the
/// first. `None` if it is not up to four such numbers.
fn parts(text: &str, from: u32) -> Option<u32> {
    let mut ticks = 0_u32;
    let mut units = [BAR, BEAT, DIVISION, 1].into_iter();
    for part in text.split_whitespace() {
        let part = part.parse::<u32>().ok()?.checked_sub(from)?;
        ticks = ticks.checked_add(part.checked_mul(units.next()?)?)?;
    }
    (!text.trim().is_empty()).then_some(ticks)
}

pub(super) fn parse_position(text: &str) -> Option<u32> {
    parts(text, 1)
}

pub(super) fn parse_length(text: &str) -> Option<u32> {
    parts(text, 0).filter(|&ticks| ticks > 0)
}

/// A figure typed within `range`.
pub(super) fn parse_in(text: &str, range: std::ops::RangeInclusive<u8>) -> Option<u8> {
    text.trim().parse().ok().filter(|v| range.contains(v))
}

/// Logic names the octaves so that pitch 60 is C3.
pub(super) fn note_name(pitch: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(pitch % 12)],
        i32::from(pitch / 12) - 2
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_and_lengths_read_as_they_are_typed() {
        for ticks in [0, 1, DIVISION, BEAT + 5, 7 * BAR + 3 * BEAT + 241] {
            assert_eq!(parse_position(&position(ticks)), Some(ticks));
            if ticks > 0 {
                assert_eq!(parse_length(&length(ticks)), Some(ticks));
            }
        }
        assert_eq!(position(0), "1 1 1 1");
        assert_eq!(parse_position("3"), Some(2 * BAR));
        for wrong in ["", "0", "1 x", "1 1 1 1 1", "99999999"] {
            assert_eq!(parse_position(wrong), None, "{wrong:?}");
        }
        assert_eq!(parse_length("0 0 0 0"), None);
        assert_eq!(parse_in("17", 1..=16), None);
        assert_eq!(parse_in(" 16 ", 1..=16), Some(16));
        assert_eq!(note_name(60), "C3");
    }
}
