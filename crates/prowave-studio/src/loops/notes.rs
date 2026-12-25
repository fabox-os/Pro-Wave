//! A software-instrument (green) loop as a MIDI region: its notes and controllers, editable,
//! on a software instrument or drummer track with one of Pro Wave's instruments chosen from
//! the loop's tags. Apple's own instrument settings inside a loop are not read.
use super::adapt::is_percussive;
use super::adapt::LoopKey;
use crate::apple_loops::LoopTags;
use crate::library::catalog::CATEGORIES;
use crate::model::Control;
use crate::model::Note;
pub use crate::model::Project;
use crate::model::Region;
use crate::model::RegionParams;
pub use crate::model::TrackKind;
use prowave_midi::MidiFile;

/// The most notes and the most controller events taken from a loop.
const MAX_NOTES: usize = 20_000;
const MAX_CONTROLS: usize = 40_000;
/// The longest loop placed, in quarter notes (and in bars of 4/4 at most 512).
const MAX_BEATS: f64 = 2_048.0;

/// The notes of a loop, in quarter notes from its start.
pub struct LoopNotes {
    pub notes: Vec<Note>,
    pub controls: Vec<Control>,
    /// The loop's length: its beat count, else up to the end of the last note's bar.
    pub beats: f64,
}

/// The notes of `file` as one loop; `None` when it has none. The loop is as long as `tags`
/// say (beat count and time signature), and notes past that are left out.
pub fn read(file: &MidiFile, tags: &LoopTags) -> Option<LoopNotes> {
    // SMPTE ticks are seconds, not beats; a loop's MIDI counts beats.
    if file.smpte_ticks_per_second > 0.0 || file.ppq == 0 {
        return None;
    }
    let ppq = f64::from(file.ppq);
    let beat_unit = tags
        .time_signature
        .split_once('/')
        .and_then(|(_, d)| d.trim().parse::<u32>().ok())
        .filter(|d| d.is_power_of_two() && *d <= 32)
        .unwrap_or(4);
    let tagged = tags
        .beats
        .map(|b| f64::from(b) * 4.0 / f64::from(beat_unit));
    let limit = tagged.unwrap_or(MAX_BEATS).min(MAX_BEATS);
    let mut notes: Vec<Note> = file
        .tracks
        .iter()
        .flat_map(|t| &t.notes)
        .filter_map(|n| {
            let start = n.start as f64 / ppq;
            let len = (n.len as f64 / ppq).min(limit - start);
            (start < limit - 1e-9).then_some(Note {
                start: start as f32,
                len: len.max(1.0 / 960.0) as f32,
                pitch: n.pitch.min(127),
                vel: n.vel.clamp(1, 127),
                ..Default::default()
            })
        })
        .take(MAX_NOTES)
        .collect();
    if notes.is_empty() {
        return None;
    }
    notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    let mut controls: Vec<Control> = file
        .tracks
        .iter()
        .flat_map(|t| &t.controls)
        .filter_map(|c| {
            let start = c.tick as f64 / ppq;
            (start < limit - 1e-9)
                .then_some(Control {
                    start: start as f32,
                    num: c.num,
                    val: c.val,
                    chan: 0,
                })
                .and_then(Control::repaired)
        })
        .take(MAX_CONTROLS)
        .collect();
    controls.sort_by(|a, b| a.start.total_cmp(&b.start));
    let beats = tagged.unwrap_or_else(|| {
        let end = notes.iter().fold(0.0f32, |end, n| end.max(n.start + n.len));
        (f64::from(end) / 4.0 - 1e-6).ceil().max(1.0) * 4.0
    });
    Some(LoopNotes {
        notes,
        controls,
        beats: beats.clamp(1.0 / 16.0, MAX_BEATS),
    })
}

/// The region of `loop_notes` named `name`, starting at `bar`, in the project key.
pub fn region(
    p: &Project,
    loop_notes: LoopNotes,
    tags: &LoopTags,
    name: String,
    bar: f32,
) -> Region {
    let from = f64::from(bar - 1.0);
    let end = p.bar_to_beats(from) + loop_notes.beats;
    let loop_key = LoopKey::from_tags(tags);
    Region {
        name,
        start_bar: bar,
        len_bars: (p.beats_to_bar(end) - from).max(1.0 / 64.0) as f32,
        notes: loop_notes.notes,
        controls: loop_notes.controls,
        folder: None,
        audio: None,
        params: RegionParams {
            loop_key,
            loop_shift: loop_key.map_or(0, |k| k.shift_to(p.key) as i8),
            ..RegionParams::default()
        },
        generated: None,
        aria: None,
        ..Default::default()
    }
}

/// The kind of track and the Library patch (category, patch) a new track for the loop gets.
pub fn instrument(tags: &LoopTags) -> (TrackKind, &'static str, &'static str) {
    let has = |text: &str, words: &[&str]| {
        let text = text.to_lowercase();
        words.iter().any(|w| text.contains(w))
    };
    let (category, sub) = (tags.category.as_str(), tags.subcategory.as_str());
    let electronic =
        has(sub, &["electronic", "beat"]) || has(&tags.genre, &["electronic", "urban"]);
    if is_percussive(tags) {
        return if electronic {
            (TrackKind::Drummer, "Electronic Drum Kit", "Classic 909 Kit")
        } else {
            (TrackKind::Drummer, "Drum Kit", "Dry Studio Kit")
        };
    }
    let (patch_category, patch) = if has(category, &["bass"]) {
        if has(sub, &["synth"]) {
            ("Bass", "Sub Synth Bass")
        } else if has(sub, &["upright", "acoustic"]) {
            ("Bass", "Round Upright")
        } else {
            ("Bass", "Deep Finger Bass")
        }
    } else if has(category, &["keyboard"]) {
        if has(sub, &["elec piano", "electric piano"]) {
            ("Vintage Electric Piano", "Classic Tine Piano")
        } else if has(sub, &["organ"]) {
            ("Vintage B3 Organ", "Jazz Combo Organ")
        } else if has(sub, &["clav"]) {
            ("Vintage Clav", "Funky Clav")
        } else if has(sub, &["synth"]) {
            ("Synthesizer", "Bright Saw Lead")
        } else {
            ("Piano", "Mellow Grand")
        }
    } else if has(category, &["guitar"]) {
        ("Guitar", "Clean Strat Chords")
    } else if has(category, &["string"]) {
        ("Studio Strings", "Full Strings Legato")
    } else if has(category, &["horn", "brass"]) {
        ("Studio Horns", "Brass Section")
    } else if has(category, &["woodwind"]) {
        ("Orchestral", "Soft Woodwinds")
    } else if has(category, &["mallet"]) {
        ("Mallet", "Soft Vibraphone")
    } else {
        ("Synthesizer", "Classic Analog Pad")
    };
    (TrackKind::Instrument, patch_category, patch)
}

/// The place of the patch in the Library's catalogue.
pub fn patch_index(category: &str, patch: &str) -> Option<(usize, usize)> {
    let c = CATEGORIES.iter().position(|c| c.name == category)?;
    let p = CATEGORIES[c].patches.iter().position(|&n| n == patch)?;
    Some((c, p))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use prowave_midi::{FileControl, FileNote, FileTrack};

    fn file(notes: &[(u64, u64, u8)]) -> MidiFile {
        MidiFile {
            ppq: 480,
            tracks: vec![FileTrack {
                notes: notes
                    .iter()
                    .map(|&(start, len, pitch)| FileNote {
                        start,
                        len,
                        pitch,
                        vel: 100,
                        ..FileNote::default()
                    })
                    .collect(),
                controls: vec![FileControl {
                    tick: 480,
                    num: 64,
                    val: 127,
                    ..FileControl::default()
                }],
                ..FileTrack::default()
            }],
            ..MidiFile::default()
        }
    }

    fn tags(category: &str, sub: &str) -> LoopTags {
        LoopTags {
            category: category.into(),
            subcategory: sub.into(),
            key: "C".into(),
            key_type: "major".into(),
            ..LoopTags::default()
        }
    }

    #[test]
    fn a_loop_is_as_long_as_its_beat_count_and_keeps_its_notes_and_pedal() {
        let mut t = tags("Bass", "");
        t.beats = Some(4);
        let loop_notes =
            read(&file(&[(1920, 480, 40), (0, 480, 36), (1680, 960, 38)]), &t).unwrap();
        assert_eq!(loop_notes.beats, 4.0);
        let starts: Vec<f32> = loop_notes.notes.iter().map(|n| n.start).collect();
        assert_eq!(starts, [0.0, 3.5], "the note after the loop is left out");
        assert_eq!(loop_notes.notes[1].len, 0.5, "cut at the end of the loop");
        assert_eq!(loop_notes.controls.len(), 1);
        // Without a beat count the loop runs to the end of the last note's bar.
        t.beats = None;
        assert_eq!(read(&file(&[(2400, 480, 40)]), &t).unwrap().beats, 8.0);
        // 6/8: six beats of an eighth are three quarter notes.
        t.beats = Some(6);
        t.time_signature = "6/8".into();
        assert_eq!(read(&file(&[(0, 480, 40)]), &t).unwrap().beats, 3.0);
    }

    #[test]
    fn a_file_without_notes_or_beats_is_refused() {
        assert!(read(&file(&[]), &LoopTags::default()).is_none());
        let mut smpte = file(&[(0, 1, 60)]);
        smpte.smpte_ticks_per_second = 1000.0;
        assert!(read(&smpte, &LoopTags::default()).is_none());
    }

    #[test]
    fn the_region_lands_on_the_bar_in_the_project_key() {
        let mut p = Project::demo();
        p.key = "Dmaj";
        let mut t = tags("Keyboards", "Elec Piano");
        t.beats = Some(8);
        let notes = read(&file(&[(0, 480, 60)]), &t).unwrap();
        let r = region(&p, notes, &t, "Keys".into(), 3.0);
        assert_eq!((r.start_bar, r.len_bars), (3.0, 2.0));
        assert_eq!(r.notes[0].pitch, 60, "the notes are kept as written");
        assert_eq!(r.params.loop_shift, 2, "and played up in D");
    }

    #[test]
    fn every_category_gets_an_instrument_that_is_in_the_library() {
        for (category, sub) in [
            ("Bass", "Synth Bass"),
            ("Bass", "Upright Bass"),
            ("Bass", "Electric Bass"),
            ("Drums", "Electronic Beats"),
            ("Drum Kit", ""),
            ("Percussion", "Conga"),
            ("Guitars", ""),
            ("Keyboards", "Elec Piano"),
            ("Keyboards", "Organ"),
            ("Keyboards", "Clavinet"),
            ("Keyboards", "Synths"),
            ("Keyboards", "Piano"),
            ("Strings", ""),
            ("Brass", ""),
            ("Woodwind", ""),
            ("Mallets", ""),
            ("Texture", ""),
            ("", ""),
        ] {
            let (kind, c, p) = instrument(&tags(category, sub));
            assert!(patch_index(c, p).is_some(), "{c} / {p}");
            assert_eq!(
                kind == TrackKind::Drummer,
                is_percussive(&tags(category, sub)),
                "{category}"
            );
        }
    }
}
