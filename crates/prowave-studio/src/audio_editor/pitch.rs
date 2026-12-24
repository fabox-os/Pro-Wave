//! The Audio Track Editor's Flex Pitch: the settings of a note, Scale Quantize and Reset.
use crate::crest;
use crate::flex_edit::{self, Command, FlexEdit};
use crate::i18n::tr;
pub use crate::model::Project;
use crate::ViewState;
use prowave_engine::{DetectedNote, FlexMode, NoteShape};

/// The settings of `note`.
pub fn shape_of(edit: Option<&FlexEdit>, note: &DetectedNote) -> NoteShape {
    edit.and_then(|f| f.shapes.iter().find(|n| n.is_of(note.start, note.end)))
        .copied()
        .unwrap_or_else(|| NoteShape::new(note.start, note.end))
}

/// Gives `note` of region `(t, r)` the settings `shape`. Returns whether anything changed.
pub fn set_shape(
    p: &mut Project,
    (t, r): (usize, usize),
    note: &DetectedNote,
    shape: NoteShape,
) -> bool {
    let shape = shape.clamped();
    let edit = flex_edit::audio_of(p, t, r).and_then(|a| a.flex.as_ref());
    if shape_of(edit, note) == shape {
        return false;
    }
    let mode = edit.map_or(FlexMode::Monophonic, |f| f.mode);
    flex_edit::set_mode(p, t, r, mode);
    let Some(f) = p.tracks[t].regions[r]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    else {
        return false;
    };
    f.shapes.retain(|n| !n.is_of(note.start, note.end));
    if !shape.is_plain() {
        f.shapes.push(shape);
        f.shapes.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
    true
}

/// One figure of the selected note.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Figure {
    Pitch,
    Fine,
    Drift,
    DriftIn,
    DriftOut,
    Vibrato,
    Formant,
    Gain,
}

impl Figure {
    pub const ALL: [Figure; 8] = [
        Figure::Pitch,
        Figure::Fine,
        Figure::Drift,
        Figure::DriftIn,
        Figure::DriftOut,
        Figure::Vibrato,
        Figure::Formant,
        Figure::Gain,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pitch => tr("Pitch"),
            Self::Fine => tr("Fine Pitch"),
            Self::Drift => tr("Pitch Drift"),
            Self::DriftIn => tr("Drift In"),
            Self::DriftOut => tr("Drift Out"),
            Self::Vibrato => tr("Vibrato"),
            Self::Formant => tr("Formant Shift"),
            Self::Gain => tr("Note Gain"),
        }
    }

    pub fn range(self) -> (f32, f32) {
        match self {
            Self::Pitch => (-24.0, 24.0),
            Self::Fine => (-50.0, 50.0),
            Self::Drift | Self::Vibrato => (0.0, 400.0),
            Self::DriftIn | Self::DriftOut | Self::Formant => (-12.0, 12.0),
            Self::Gain => (-24.0, 12.0),
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Pitch | Self::DriftIn | Self::DriftOut | Self::Formant => " st",
            Self::Fine => " ct",
            Self::Drift | Self::Vibrato => " %",
            Self::Gain => " dB",
        }
    }
}

/// The figures of a note as shown: the semitones of its move and the cents on top of them, and
/// its settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Figures {
    pub semitones: f32,
    pub cents: f32,
    pub drift: f32,
    pub drift_in: f32,
    pub drift_out: f32,
    pub vibrato: f32,
    pub formant: f32,
    pub gain_db: f32,
}

impl Figures {
    pub fn get(&self, f: Figure) -> f32 {
        match f {
            Figure::Pitch => self.semitones,
            Figure::Fine => self.cents,
            Figure::Drift => self.drift,
            Figure::DriftIn => self.drift_in,
            Figure::DriftOut => self.drift_out,
            Figure::Vibrato => self.vibrato,
            Figure::Formant => self.formant,
            Figure::Gain => self.gain_db,
        }
    }

    pub fn put(&mut self, f: Figure, v: f32) {
        let slot = match f {
            Figure::Pitch => &mut self.semitones,
            Figure::Fine => &mut self.cents,
            Figure::Drift => &mut self.drift,
            Figure::DriftIn => &mut self.drift_in,
            Figure::DriftOut => &mut self.drift_out,
            Figure::Vibrato => &mut self.vibrato,
            Figure::Formant => &mut self.formant,
            Figure::Gain => &mut self.gain_db,
        };
        *slot = v;
    }
}

fn edit_of(p: &Project, (t, r): (usize, usize)) -> Option<&FlexEdit> {
    flex_edit::audio_of(p, t, r).and_then(|a| a.flex.as_ref())
}

/// The pitch `note` of region `at` has now.
pub fn pitch_of(p: &Project, at: (usize, usize), note: &DetectedNote) -> f32 {
    note.pitch + edit_of(p, at).map_or(0.0, |f| crest::shift_of(&f.pitch, note))
}

/// The figures of `note` of region `at`.
pub fn figures(p: &Project, at: (usize, usize), note: &DetectedNote) -> Figures {
    let edit = edit_of(p, at);
    let shift = edit.map_or(0.0, |f| crest::shift_of(&f.pitch, note));
    let shape = shape_of(edit, note);
    let semitones = shift.round();
    Figures {
        semitones,
        cents: ((shift - semitones) * 100.0).round(),
        drift: shape.drift * 100.0,
        drift_in: shape.drift_in,
        drift_out: shape.drift_out,
        vibrato: shape.vibrato * 100.0,
        formant: shape.formant,
        gain_db: shape.gain_db,
    }
}

/// Gives `note` of region `at` the figures `now`, which were `was`.
pub fn set_figures(
    p: &mut Project,
    at: (usize, usize),
    note: &DetectedNote,
    was: Figures,
    now: Figures,
) {
    let mut changed = false;
    if (now.semitones, now.cents) != (was.semitones, was.cents) {
        let by = now.semitones.round() + now.cents / 100.0;
        changed |= crest::apply(p, at, note, by);
    }
    let before = shape_of(edit_of(p, at), note);
    let mut shape = before;
    if now.drift != was.drift {
        shape.drift = now.drift / 100.0;
    }
    shape.drift_in = now.drift_in;
    shape.drift_out = now.drift_out;
    if now.vibrato != was.vibrato {
        shape.vibrato = now.vibrato / 100.0;
    }
    shape.formant = now.formant;
    shape.gain_db = now.gain_db;
    if shape != before {
        changed |= set_shape(p, at, note, shape);
    }
    if changed {
        p.song_rev += 1;
    }
}

/// Reset Note: its own pitch and no settings.
pub fn reset_note(p: &mut Project, at: (usize, usize), note: &DetectedNote) {
    let moved = crest::apply(p, at, note, 0.0);
    if set_shape(p, at, note, NoteShape::new(note.start, note.end)) | moved {
        p.song_rev += 1;
    }
}

/// Reset All Notes.
pub fn reset_all(p: &mut Project, (t, r): (usize, usize)) {
    let region = &mut p.tracks[t].regions[r];
    if let Some(f) = region.audio.as_mut().and_then(|a| a.flex.as_mut()) {
        f.pitch.clear();
        f.shapes.clear();
        p.song_rev += 1;
    }
}

/// Correct Pitch to Scale, with the scale and strength of the editor.
pub fn correct(p: &Project, s: &mut ViewState, (t, r): (usize, usize)) {
    let command = Command::ScalePitch {
        root: s.audio_editor.root,
        scale: s.audio_editor.scale,
        amount: s.audio_editor.amount,
    };
    flex_edit::start(p, s, t, r, command);
}

/// Keep Formants, for a region with a Flex edit.
pub fn set_keep_formants(p: &mut Project, (t, r): (usize, usize), keep: bool) {
    if edit_of(p, (t, r)).is_some_and(|f| f.keep_formants != keep) {
        flex_edit::toggle_keep_formants(p, t, r);
        p.song_rev += 1;
    }
}
