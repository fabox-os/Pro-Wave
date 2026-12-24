//! What the Piano Roll shows and offers besides editing notes by hand: the Note Color, the
//! notes its track's MIDI FX change, Note Repeat, Q-Flam and Articulation IDs.
use crate::i18n::tr;
use crate::model::Note;
pub use crate::model::Project;
use crate::model::Track;
use crate::piano_color::NoteColor;
use crate::piano_roll::Audition;
use prowave_instruments::{orchestra, Kind, ARTICULATION_CONTROL};

/// The rates Note Repeat offers: label and length in beats.
pub const REPEAT_RATES: [(&str, f32); 6] = [
    ("1/4 Note", 1.0),
    ("1/8 Note", 0.5),
    ("1/8 Triplet", 1.0 / 3.0),
    ("1/16 Note", 0.25),
    ("1/16 Triplet", 1.0 / 6.0),
    ("1/32 Note", 0.125),
];

/// The most Q-Flam either way.
pub const MOST_FLAM: f32 = 120.0;

/// Regions with more notes than this do not preview their MIDI FX.
const MOST_PREVIEWED: usize = 5000;

/// A note the MIDI FX play: beat from the region's start, length and pitch.
pub type FxNote = (f32, f32, u8);

pub struct PianoExtras {
    pub color: NoteColor,
    pub show_fx: bool,
    pub show_handles: bool,
    /// Q-Flam in ticks (960 to the quarter note), applied with Time Quantize.
    pub flam_ticks: f32,
    /// The preview for (song revision, track, region).
    fx: Option<((u64, usize, usize), Vec<FxNote>)>,
}

impl Default for PianoExtras {
    fn default() -> Self {
        Self {
            color: NoteColor::default(),
            show_fx: true,
            show_handles: true,
            flam_ticks: 0.0,
            fx: None,
        }
    }
}

impl PianoExtras {
    /// The same choices, with nothing previewed yet.
    pub fn choices(&self) -> Self {
        Self {
            color: self.color,
            show_fx: self.show_fx,
            show_handles: self.show_handles,
            flam_ticks: self.flam_ticks,
            fx: None,
        }
    }

    pub fn flam_beats(&self) -> f32 {
        self.flam_ticks / 960.0
    }

    /// The notes the track's MIDI FX play for region `ri` where they differ from the region's.
    pub fn fx_notes(&mut self, p: &Project, ti: usize, ri: usize) -> &[FxNote] {
        let key = (p.song_rev, ti, ri);
        if self.fx.as_ref().is_none_or(|(k, _)| *k != key) {
            self.fx = Some((key, fx_notes(p, ti, ri)));
        }
        self.fx.as_ref().map_or(&[], |(_, notes)| notes)
    }
}

/// The notes the MIDI FX of track `ti` make of region `ri` that are not in the region.
pub fn fx_notes(p: &Project, ti: usize, ri: usize) -> Vec<FxNote> {
    let Some(t) = p.tracks.get(ti) else {
        return Vec::new();
    };
    let Some(r) = t.regions.get(ri) else {
        return Vec::new();
    };
    if !t.midi_fx.iter().any(|s| s.on) || r.notes.len() > MOST_PREVIEWED {
        return Vec::new();
    }
    let origin = p.region_start_beats(r);
    let plain = crate::engine_sync::region_notes(t, r, origin, 0, &p.groove_templates);
    crate::midi_fx::apply(&t.midi_fx, plain)
        .into_iter()
        .take(MOST_PREVIEWED * 4)
        .map(|e| {
            (
                (e.start_beat - origin) as f32,
                (e.end_beat - e.start_beat) as f32,
                e.pitch,
            )
        })
        .filter(|&(start, len, pitch)| {
            !r.notes.iter().any(|n| {
                n.pitch == pitch && (n.start - start).abs() < 1e-3 && (n.len - len).abs() < 1e-3
            })
        })
        .collect()
}

/// The articulation names of the track's instrument, when it has an articulation set.
pub fn articulation_names(t: &Track) -> Option<&'static [&'static str]> {
    let family = match t.synth.as_ref()?.kind {
        Kind::Strings => orchestra::Family::Strings,
        Kind::Horns => orchestra::Family::Horns,
        _ => return None,
    };
    Some(orchestra::articulations(family))
}

/// The label of Articulation ID `id` on the track.
pub fn articulation_label(t: &Track, id: u8) -> String {
    if id == 0 {
        return tr("None").to_string();
    }
    let name = articulation_names(t).and_then(|n| n.get(usize::from(id) - 1));
    match name {
        Some(name) => format!("{id} {}", tr(name)),
        None => id.to_string(),
    }
}

/// The highest Articulation ID the track's popup offers.
pub fn most_articulation(t: &Track) -> u8 {
    articulation_names(t).map_or(16, <[_]>::len) as u8
}

/// The one Articulation ID of the selected notes, if they share it.
pub fn common_articulation(notes: &[Note], sel: &[usize]) -> Option<u8> {
    let mut ids = sel.iter().filter_map(|&i| notes.get(i)).map(|n| n.art);
    let first = ids.next()?;
    ids.all(|id| id == first).then_some(first)
}

/// Gives the notes auditioned since `from` their articulation, ahead of each note.
pub fn audition_articulations(out: &mut Vec<Audition>, from: usize, notes: &[Note], sel: &[usize]) {
    let mut i = from.min(out.len());
    while i < out.len() {
        if let Audition::On { pitch, track, .. } = out[i] {
            let art = sel
                .iter()
                .filter_map(|&k| notes.get(k))
                .find(|n| n.pitch == pitch && n.art != 0)
                .map(|n| n.art);
            if let Some(art) = art {
                out.insert(
                    i,
                    Audition::Control {
                        track,
                        number: ARTICULATION_CONTROL,
                        value: u16::from(pitch) << 8 | u16::from(art),
                    },
                );
                i += 1;
            }
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi_fx::{FxSlot, MidiFx};

    #[test]
    fn the_preview_holds_only_what_the_midi_fx_change() {
        let mut p = Project::demo();
        let (ti, ri) = p
            .tracks
            .iter()
            .enumerate()
            .find_map(|(t, tr)| {
                tr.regions
                    .iter()
                    .position(|r| !r.notes.is_empty())
                    .map(|r| (t, r))
            })
            .expect("the demo has notes");
        assert!(
            fx_notes(&p, ti, ri).is_empty(),
            "no MIDI FX, nothing to show"
        );
        p.tracks[ti].midi_fx = vec![FxSlot {
            on: true,
            fx: MidiFx::Transposer { semitones: 12 },
        }];
        let shown = fx_notes(&p, ti, ri);
        assert!(!shown.is_empty() && shown.len() <= p.tracks[ti].regions[ri].notes.len());
        p.tracks[ti].midi_fx[0].on = false;
        assert!(fx_notes(&p, ti, ri).is_empty());
    }

    #[test]
    fn auditions_carry_the_notes_articulation() {
        let note = Note {
            pitch: 60,
            art: 3,
            ..Note::default()
        };
        let on = Audition::On {
            pitch: 60,
            vel: 90,
            track: 2,
        };
        let mut out = vec![Audition::Off { pitch: 1 }, on];
        audition_articulations(&mut out, 0, &[note], &[0]);
        assert_eq!(
            out[1],
            Audition::Control {
                track: 2,
                number: ARTICULATION_CONTROL,
                value: 60 << 8 | 3
            }
        );
        assert_eq!(out.len(), 3);
        assert_eq!(common_articulation(&[note, Note::default()], &[0]), Some(3));
        assert_eq!(common_articulation(&[note, Note::default()], &[0, 1]), None);
    }
}
