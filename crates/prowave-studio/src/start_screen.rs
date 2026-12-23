//! Project Chooser, shown by File > New from Template…: start an empty project, reopen a
//! recent one or start from a template, as in Logic. Choosing queues a File command
//! (`ViewState::file_cmd`), so unsaved changes are asked about like everywhere else.
use crate::i18n::tr;
pub use crate::model::Project;
use crate::model::Track;
pub use crate::model::TrackKind;
use crate::track_icons::IconKind;
use std::path::PathBuf;

/// A project to start from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Template {
    /// One software instrument track (File > New).
    Empty,
    Songwriter,
    Electronic,
    Podcast,
}

impl Template {
    pub const ALL: [Template; 4] = [
        Template::Empty,
        Template::Songwriter,
        Template::Electronic,
        Template::Podcast,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Template::Empty => "Empty Project",
            Template::Songwriter => "Songwriter",
            Template::Electronic => "Electronic",
            Template::Podcast => "Podcast",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Template::Empty => "One software instrument track.",
            Template::Songwriter => "Piano, drummer, bass and vocal tracks.",
            Template::Electronic => "Synths, drum machine and a reverb aux.",
            Template::Podcast => "Two voice tracks and a music bed.",
        }
    }

    pub fn icon(self) -> IconKind {
        match self {
            Template::Empty => IconKind::Note,
            Template::Songwriter => IconKind::Piano,
            Template::Electronic => IconKind::Synth,
            Template::Podcast => IconKind::Mic,
        }
    }

    /// The new, untitled project this template starts.
    pub fn project(self) -> Project {
        let track = |name: &str, kind, instrument: Option<&'static str>| {
            let mut t = Track::new(name, kind);
            if instrument.is_some() {
                t.instrument = instrument;
            }
            t
        };
        let mut p = Project::empty();
        match self {
            Template::Empty => return p,
            Template::Songwriter => {
                p.tracks = vec![
                    track("Steinway Grand Piano", TrackKind::Instrument, None),
                    track("Drummer", TrackKind::Drummer, Some("Drum Kit")),
                    track("Bass", TrackKind::Audio, None),
                    track("Lead Vocal", TrackKind::Audio, None),
                ];
            }
            Template::Electronic => {
                p.tempo = 124.0;
                p.tracks = vec![
                    track("Drum Machine", TrackKind::Drummer, Some("Drum Machine")),
                    track("Synth Bass", TrackKind::Instrument, Some("Alchemy")),
                    track("Analog Pad", TrackKind::Instrument, Some("Alchemy")),
                    track("Reverb", TrackKind::Aux, None),
                ];
            }
            Template::Podcast => {
                p.tracks = vec![
                    track("Host", TrackKind::Audio, None),
                    track("Guest", TrackKind::Audio, None),
                    track("Music Bed", TrackKind::Audio, None),
                ];
            }
        }
        p.name = "Untitled".into();
        p.selected_track = 0;
        p
    }
}

/// Sidebar sections of the chooser.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    NewProject,
    Recent,
    Templates,
}

impl Section {
    pub const ALL: [Section; 3] = [Section::NewProject, Section::Recent, Section::Templates];

    pub fn label(self) -> &'static str {
        match self {
            Section::NewProject => tr("New Project"),
            Section::Recent => tr("Recent"),
            Section::Templates => tr("Project Templates"),
        }
    }
}

/// State of the open chooser.
#[derive(Clone, Debug, PartialEq)]
pub struct Chooser {
    pub section: Section,
    /// Highlighted tile or row in the section.
    pub selected: usize,
    /// The templates saved with File > Save as Template…, listed after the built-in ones.
    pub user: Vec<PathBuf>,
}

impl Chooser {
    /// File > New from Template…: over the open project, which Cancel goes back to.
    pub fn templates() -> Self {
        Self {
            section: Section::Templates,
            selected: 0,
            user: crate::templates::list(),
        }
    }
}
