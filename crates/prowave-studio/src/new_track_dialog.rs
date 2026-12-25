//! Logic's "Create New Track" dialog: the + above the track headers opens it, rather than
//! adding a software instrument track straight away. It offers two of Logic's four families (MIDI
//! and Audio; Pattern and Session Player are left out; the Aria singing voice sits with MIDI), a
//! choice inside each, a Details panel with the options of the chosen family, and how many tracks
//! to create.
pub use crate::model::Project;
pub use crate::model::TrackKind;

use crate::i18n::tr;
use crate::rgb::Rgb;
use crate::ViewState;
/// The track a dialog choice creates.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Choice {
    #[default]
    SoftwareInstrument,
    ExternalMidi,
    Aria,
    AudioMic,
    AudioGuitar,
}

impl Choice {
    pub fn kind(self) -> TrackKind {
        match self {
            Self::SoftwareInstrument => TrackKind::Instrument,
            Self::ExternalMidi => TrackKind::ExternalMidi,
            Self::Aria => TrackKind::Aria,
            Self::AudioMic | Self::AudioGuitar => TrackKind::Audio,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::SoftwareInstrument => tr("Software Instrument"),
            Self::ExternalMidi => tr("External MIDI"),
            Self::Aria => tr("Aria"),
            Self::AudioMic => tr("Mic or Line"),
            Self::AudioGuitar => tr("Guitar or Bass"),
        }
    }
}

/// The dialog's state, kept in [`ViewState`] between frames.
#[derive(Default)]
pub struct NewTrackDialog {
    pub open: bool,
    pub choice: Choice,
    pub count: u32,
    /// Whether Create opens the Library, as Logic's "Open Library" box does.
    pub open_library: bool,
    /// Whether the audio tracks Create makes start armed for recording.
    pub record_enable: bool,
    /// The Details panel starts open, as in Logic; this is set when it is folded away.
    pub details_closed: bool,
}

impl NewTrackDialog {
    /// Opens the dialog at one track with the default (software instrument) choice.
    pub fn open(&mut self) {
        self.open = true;
        self.count = 1;
    }
}

/// One button in a card. `choice` is `None` for a choice Pro Wave does not offer yet; it is
/// drawn greyed out and cannot be clicked.
pub struct Entry {
    pub label: &'static str,
    pub choice: Option<Choice>,
}

impl Entry {
    pub fn offered(choice: Choice) -> Self {
        Self {
            label: choice.label(),
            choice: Some(choice),
        }
    }
}

/// The glyph drawn in a family's coloured circle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glyph {
    Note,
    Wave,
}

/// One of the dialog's cards: its name, colour, glyph and the choices in it.
pub struct Family {
    pub name: &'static str,
    pub color: Rgb,
    pub glyph: Glyph,
    pub entries: Vec<Entry>,
}

/// The cards, in order.
pub fn families() -> [Family; 2] {
    [
        Family {
            name: tr("MIDI"),
            color: Rgb(40, 160, 60),
            glyph: Glyph::Note,
            entries: vec![
                Entry::offered(Choice::SoftwareInstrument),
                Entry::offered(Choice::ExternalMidi),
                Entry::offered(Choice::Aria),
            ],
        },
        Family {
            name: tr("Audio"),
            color: Rgb(20, 100, 220),
            glyph: Glyph::Wave,
            entries: vec![
                Entry::offered(Choice::AudioMic),
                Entry::offered(Choice::AudioGuitar),
            ],
        },
    ]
}

/// What Create does: adds the tracks, opens the Library if asked and closes the dialog.
pub fn create(p: &mut Project, s: &mut ViewState) {
    if add_tracks(p, &s.new_track) {
        s.show_library = true;
    }
    s.new_track.open = false;
}

/// The most tracks one Create makes.
pub const MAX_COUNT: u32 = 64;

/// Adds the tracks the dialog describes and returns whether the Library should open.
pub fn add_tracks(p: &mut Project, dialog: &NewTrackDialog) -> bool {
    let kind = dialog.choice.kind();
    for _ in 0..dialog.count.clamp(1, MAX_COUNT) {
        let index = p.add_track(kind);
        // Record Enable only exists for audio choices, so it only applies to audio tracks.
        if kind == TrackKind::Audio && dialog.record_enable {
            p.tracks[index].rec = true;
        }
    }
    p.selected_track = p.tracks.len().saturating_sub(1);
    dialog.open_library
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_choice_creates_its_track_kind() {
        assert_eq!(Choice::SoftwareInstrument.kind(), TrackKind::Instrument);
        assert_eq!(Choice::ExternalMidi.kind(), TrackKind::ExternalMidi);
        assert_eq!(Choice::Aria.kind(), TrackKind::Aria);
        assert_eq!(Choice::AudioMic.kind(), TrackKind::Audio);
        assert_eq!(Choice::AudioGuitar.kind(), TrackKind::Audio);
    }

    #[test]
    fn open_library_and_record_enable_apply_when_creating() {
        let mut p = Project::demo();
        let before = p.tracks.len();
        let mut dialog = NewTrackDialog {
            open: true,
            choice: Choice::AudioMic,
            count: 2,
            ..Default::default()
        };

        // Both boxes off: the tracks are plain and the Library stays closed.
        assert!(!add_tracks(&mut p, &dialog));
        assert_eq!(p.tracks.len(), before + 2);
        assert!(p.tracks[before..].iter().all(|t| !t.rec));

        // Both boxes on: the Library opens and the new audio tracks start armed.
        dialog.open_library = true;
        dialog.record_enable = true;
        assert!(add_tracks(&mut p, &dialog));
        assert_eq!(p.tracks.len(), before + 4);
        assert!(p.tracks[before + 2..].iter().all(|t| t.rec));

        // Record Enable is only for audio, so a MIDI choice leaves the flag alone.
        dialog.choice = Choice::SoftwareInstrument;
        add_tracks(&mut p, &dialog);
        assert!(p.tracks[before + 4..].iter().all(|t| !t.rec));
    }
}
