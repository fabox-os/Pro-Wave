//! What the program's command line asks for, once the flags that run without a window are
//! taken care of: `prowave song.prowave` opens a project, `prowave song.wav drums.aiff` imports
//! each file as an audio track (into the opened project, if any), `--play` starts the transport
//! and `--piano` opens the Piano Roll.
use crate::session::Session;
use crate::waker::Waker;
use crate::Bottom;
use std::ffi::OsString;
use std::path::PathBuf;

/// One thing to do at start, in the order of the command line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    Play,
    PianoRoll,
    Import(PathBuf),
}

#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Launch {
    /// The first `.prowave` file named; it is opened before anything else.
    pub project: Option<PathBuf>,
    pub steps: Vec<Step>,
}

impl Launch {
    /// `args` are the program's arguments without its name.
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Self {
        let mut launch = Self::default();
        for arg in args {
            let path = PathBuf::from(&arg);
            let project = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(prowave_project::EXTENSION));
            if project {
                launch.project.get_or_insert(path);
            } else {
                launch.steps.push(if arg == "--play" {
                    Step::Play
                } else if arg == "--piano" {
                    Step::PianoRoll
                } else {
                    Step::Import(path)
                });
            }
        }
        launch
    }
}

impl Session {
    /// Carries out what the command line asked for.
    pub fn launch(&mut self, launch: &Launch, waker: &Waker) {
        if let Some(path) = &launch.project {
            self.open(path, waker);
        }
        for step in &launch.steps {
            match step {
                Step::Play => self.project.playing = true,
                Step::PianoRoll => self.ui.bottom = Bottom::PianoRoll,
                Step::Import(path) => self.import(path, waker),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Project;

    fn parse(args: &[&str]) -> Launch {
        Launch::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn the_first_project_opens_and_the_rest_follows_in_order() {
        let launch = parse(&[
            "--play",
            "a.WAV",
            "Song.PROWAVE",
            "other.prowave",
            "--piano",
        ]);
        assert_eq!(launch.project, Some("Song.PROWAVE".into()));
        assert_eq!(
            launch.steps,
            [Step::Play, Step::Import("a.WAV".into()), Step::PianoRoll]
        );
        assert_eq!(parse(&[]), Launch::default());
    }

    #[test]
    fn a_project_that_cannot_be_opened_is_said_and_the_flags_still_count() {
        let mut session = Session::new(Project::empty(), "0");
        session.launch(
            &parse(&["/nonexistent/x.prowave", "--play", "--piano"]),
            &Waker::default(),
        );
        assert!(session.project.playing);
        assert_eq!(session.ui.bottom, Bottom::PianoRoll);
        assert!(session.ui.status.is_some());
    }
}
