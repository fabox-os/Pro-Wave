//! Project Chooser, shown by File > New from Template…: start an empty project, reopen a
//! recent one or start from a template, as in Logic. Choosing queues a File command
//! (`ViewState::file_cmd`), so unsaved changes are asked about like everywhere else.
use crate::file_commands::FileCmd;
use crate::i18n::tr;
pub use crate::model::Project;
use crate::model::Track;
pub use crate::model::TrackKind;
use crate::track_icons::IconKind;
use crate::ViewState;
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

/// What the highlighted item does when chosen.
pub fn choice(c: &Chooser, recent: &[PathBuf]) -> Option<Choice> {
    match c.section {
        Section::NewProject => Some(Choice::Template(Template::Empty)),
        Section::Templates => match Template::ALL.get(c.selected) {
            Some(&t) => Some(Choice::Template(t)),
            None => c
                .user
                .get(c.selected - Template::ALL.len())
                .cloned()
                .map(Choice::UserTemplate),
        },
        Section::Recent => recent.get(c.selected).cloned().map(Choice::Recent),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Template(Template),
    Recent(PathBuf),
    UserTemplate(PathBuf),
}

/// Queues the File command for `choice`.
pub fn choose(choice: Choice, s: &mut ViewState) {
    match choice {
        Choice::Template(t) => s.file_cmd = Some(FileCmd::NewFrom(t)),
        Choice::Recent(path) => {
            s.recent_pick = Some(path);
            s.file_cmd = Some(FileCmd::OpenRecent);
        }
        Choice::UserTemplate(path) => {
            s.recent_pick = Some(path);
            s.file_cmd = Some(FileCmd::NewFromSaved);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackKind;
    use crate::ViewState;

    #[test]
    fn templates_start_untitled_projects_with_their_tracks() {
        for t in Template::ALL {
            let p = t.project();
            assert_eq!(p.name, "Untitled", "{t:?}");
            assert!(!p.tracks.is_empty(), "{t:?}");
            assert_eq!(p.selected_track, 0);
        }
        assert_eq!(Template::Empty.project().tracks.len(), 1);
        let kinds: Vec<_> = Template::Electronic
            .project()
            .tracks
            .iter()
            .map(|t| t.kind)
            .collect();
        assert!(kinds.contains(&TrackKind::Aux) && kinds.contains(&TrackKind::Drummer));
    }

    #[test]
    fn saved_templates_follow_the_built_in_ones() {
        let mut c = Chooser::templates();
        c.user = vec![PathBuf::from("/settings/templates/Band.prowave")];
        c.selected = Template::ALL.len();
        let mut s = ViewState::new();
        choose(choice(&c, &[]).unwrap(), &mut s);
        assert_eq!(s.file_cmd, Some(FileCmd::NewFromSaved));
        assert_eq!(s.recent_pick, Some(c.user[0].clone()));
        c.selected += 1;
        assert_eq!(choice(&c, &[]), None);
    }

    #[test]
    fn choosing_queues_the_matching_file_command() {
        let recent = vec![PathBuf::from("/music/Night Drive.prowave")];
        let mut c = Chooser::templates();
        c.selected = 1;
        assert_eq!(
            choice(&c, &recent),
            Some(Choice::Template(Template::Songwriter))
        );
        c.section = Section::Recent;
        c.selected = 0;
        let mut s = ViewState::new();
        choose(choice(&c, &recent).unwrap(), &mut s);
        assert_eq!(s.file_cmd, Some(FileCmd::OpenRecent));
        assert_eq!(s.recent_pick, Some(recent[0].clone()));

        c.selected = 3;
        assert_eq!(choice(&c, &recent), None, "nothing to choose past the list");
        c.section = Section::NewProject;
        choose(choice(&c, &[]).unwrap(), &mut s);
        assert_eq!(s.file_cmd, Some(FileCmd::NewFrom(Template::Empty)));
    }
}
