//! What the List Editors' cells read: the Event list's and the Marker list's.
use crate::event_edit::{self, Column};
use crate::event_list::Event;
use crate::i18n::tr;
use crate::model::{
    Project, CHANNEL_PRESSURE, NOTE_CHANNEL, PITCH_BEND, POLY_PRESSURE, PROGRAM_CHANGE, SYSEX_BYTE,
};

/// Logic counts 960 ticks to the quarter note and four divisions to the beat.
const TICKS_PER_BEAT: i64 = 960;
const TICKS_PER_DIVISION: i64 = 240;

/// A position as minutes, seconds and thousandths.
pub fn time_text(p: &Project, beats: f64) -> String {
    let ms = (p.tempo_map().seconds_at(beats) * 1000.0).round().max(0.0) as u64;
    format!("{}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// Logic's position "bar beat division" and the ticks, from a position in beats.
pub fn position_parts(beats: f64, bpb: f64) -> ([i64; 3], i64) {
    let total = (beats * TICKS_PER_BEAT as f64).round().max(0.0) as i64;
    let per_bar = ((bpb * TICKS_PER_BEAT as f64).round() as i64).max(1);
    let rem = total % per_bar;
    let in_beat = rem % TICKS_PER_BEAT;
    (
        [
            total / per_bar + 1,
            rem / TICKS_PER_BEAT + 1,
            in_beat / TICKS_PER_DIVISION + 1,
        ],
        in_beat % TICKS_PER_DIVISION + 1,
    )
}

/// [`position_parts`] for a position in the song: bars have the length of their signature.
pub fn position_in(p: &Project, beats: f64) -> ([i64; 3], i64) {
    let bar0 = p.beats_to_bar(beats).floor();
    let (mut parts, tick) = position_parts(beats - p.bar_to_beats(bar0), p.bar_len(bar0 as u32));
    parts[0] += bar0 as i64;
    (parts, tick)
}

/// A length as Logic shows it: bars, beats, divisions and ticks, all counted from zero.
pub fn length_parts(len: f64, bpb: f64) -> [i64; 4] {
    let total = (len * TICKS_PER_BEAT as f64).round().max(0.0) as i64;
    let per_bar = ((bpb * TICKS_PER_BEAT as f64).round() as i64).max(1);
    let rem = total % per_bar;
    let in_beat = rem % TICKS_PER_BEAT;
    [
        total / per_bar,
        rem / TICKS_PER_BEAT,
        in_beat / TICKS_PER_DIVISION,
        in_beat % TICKS_PER_DIVISION,
    ]
}

/// "bar beat division tick" of a position.
pub fn position_text(p: &Project, beats: f64) -> String {
    let ([bar, beat, div], tick) = position_in(p, beats);
    format!("{bar} {beat} {div} {tick}")
}

/// "bars beats divisions ticks" of a length that starts at `at`, counted from zero.
pub fn length_text(p: &Project, beats: f64, at: f64) -> String {
    let l = length_parts(beats, p.bar_len_at(at));
    format!("{} {} {} {}", l[0], l[1], l[2], l[3])
}

/// Logic names the octaves so that pitch 60 is C3.
pub fn note_name(pitch: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[(pitch % 12) as usize],
        (pitch / 12) as i32 - 2
    )
}

/// What the Length/Info column says for a controller.
pub fn controller_name(num: u8) -> String {
    match num {
        crate::recorder::SUSTAIN => tr("Sustain").to_string(),
        n => format!("{} {n}", tr("Controller")),
    }
}

/// The type of a controller-kind event: a controller, pitch bend, channel pressure or SysEx.
pub fn control_type(num: u8) -> String {
    match num {
        PITCH_BEND => tr("Pitch Bend").to_string(),
        CHANNEL_PRESSURE => tr("Aftertouch").to_string(),
        NOTE_CHANNEL => tr("MIDI Channel").to_string(),
        POLY_PRESSURE => tr("Poly Aftertouch").to_string(),
        PROGRAM_CHANGE => tr("Progr. Change").to_string(),
        SYSEX_BYTE => tr("Syst. Exclusive").to_string(),
        _ => tr("Control").to_string(),
    }
}

/// The columns of an event's row, Position first: Position, Status, Ch, Num, Val and
/// Length/Info. `time` shows positions as time, `ends` shows where notes end instead of how
/// long they are.
pub fn event_cells(p: &Project, e: &Event, time: bool, ends: bool) -> [String; 6] {
    let position = if time {
        time_text(p, e.beats)
    } else {
        position_text(p, e.beats)
    };
    let channel = format!("{}", e.chan + 1);
    let value = match e.pitch {
        // Channels are counted from 1 on screen.
        NOTE_CHANNEL | PROGRAM_CHANGE if e.control => e.value + 1,
        POLY_PRESSURE if e.control => e.value & 0xff,
        _ if e.control => e.value,
        _ => u16::from(e.vel),
    }
    .to_string();
    let (status, num, info) = if e.control {
        let (num, info) = match e.pitch {
            // The message's bytes, cut to what the Info column can show.
            SYSEX_BYTE => (String::new(), e.text.chars().take(40).collect()),
            PITCH_BEND | CHANNEL_PRESSURE | NOTE_CHANNEL | PROGRAM_CHANGE => Default::default(),
            POLY_PRESSURE => (note_name((e.value >> 8).min(127) as u8), String::new()),
            num => (num.to_string(), controller_name(num)),
        };
        (control_type(e.pitch), num, info)
    } else {
        let info = if ends {
            position_text(p, e.beats + e.len)
        } else {
            length_text(p, e.len, e.beats)
        };
        (tr("Note").to_string(), note_name(e.pitch), info)
    };
    [position, status, channel, num, value, info]
}

/// The text of a value of an event, as typing into its cell starts.
pub fn typed_text(p: &Project, e: &Event, column: Column, ends: bool) -> Option<String> {
    let ((t, r), source) = e.at;
    let region = p.tracks.get(t)?.regions.get(r)?;
    let value = event_edit::value(region, source, column);
    let number = || value.map(|v| format!("{v}"));
    match column {
        Column::Position => Some(position_text(p, e.beats)),
        Column::Channel => Some(format!("{}", e.chan + 1)),
        Column::Length if e.control => None,
        Column::Length if ends => Some(position_text(p, e.beats + e.len)),
        Column::Length => Some(length_text(p, e.len, e.beats)),
        Column::Num if !e.control || e.pitch == POLY_PRESSURE => value.map(|v| note_name(v as u8)),
        Column::Num => number(),
        Column::Val if matches!(e.pitch, NOTE_CHANNEL | PROGRAM_CHANGE) && e.control => {
            value.map(|v| format!("{}", v as i64 + 1))
        }
        Column::Val => number(),
    }
}

/// The song's end, in quarter notes: where the last region ends.
fn song_end(p: &Project) -> f64 {
    p.tracks
        .iter()
        .flat_map(|t| t.regions.iter())
        .map(|r| p.region_end_beats(r))
        .fold(0.0, f64::max)
}

/// The length of marker `i`: to the next marker, the last one to the end of the song.
pub fn marker_length(p: &Project, i: usize) -> f64 {
    let Some(marker) = p.markers.get(i) else {
        return 0.0;
    };
    let end = p.markers.get(i + 1).map_or_else(|| song_end(p), |m| m.beat);
    (end - marker.beat).max(0.0)
}

/// The columns of marker `i`'s row: Position, Name and Length.
pub fn marker_cells(p: &Project, i: usize) -> [String; 3] {
    let Some(marker) = p.markers.get(i) else {
        return Default::default();
    };
    [
        position_text(p, marker.beat),
        marker.name.clone(),
        length_text(p, marker_length(p, i), marker.beat),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event_type::{parse_length, parse_position};

    #[test]
    fn positions_and_lengths_read_as_they_are_typed() {
        let p = Project::empty();
        let bar = p.bar_len(0);
        for beats in [
            0.0,
            0.25,
            1.0 + 5.0 / 960.0,
            7.0 * 4.0 + 3.0 + 241.0 / 960.0,
        ] {
            let typed = parse_position(&p, &position_text(&p, beats));
            assert_eq!(typed, Some(beats));
            if beats > 0.0 {
                let typed = parse_length(&length_text(&p, beats, 0.0), bar);
                assert_eq!(typed, Some(beats));
            }
        }
        assert_eq!(position_text(&p, 0.0), "1 1 1 1");
        assert_eq!(parse_position(&p, "3"), Some(8.0));
        assert_eq!(parse_length("0 0 0 0", bar), None);
        assert_eq!(note_name(60), "C3");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod marker_tests;
