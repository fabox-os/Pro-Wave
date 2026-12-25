//! File > Print: the arrangement and the selected track's score as a PDF, laid out on the paper
//! of File > Page Setup…, to keep or to hand to the system's printing (`lp` on macOS and Linux,
//! the "Print" verb on Windows).
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::model::Project;
use crate::waker::Waker;
use crate::{pdf, print_arrange, print_score, ViewState};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};

const LABELS: &[&str] = &["Print"];

#[derive(Default)]
pub struct State {
    pub dialog: Option<Parts>,
    /// The system's print command, running.
    pub sending: Option<Receiver<Result<(), String>>>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.dialog.is_some() || self.sending.is_some()
    }
}

/// What to print.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Parts {
    pub arrangement: bool,
    pub score: bool,
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| {
        s.file_menu.print.dialog = Some(Parts {
            arrangement: true,
            score: false,
        });
    },
    window: Some(WindowId::PrintProject),
    ..Feature::NONE
};

/// The PDF of `parts`, or `None` when they hold nothing.
pub fn document(p: &Project, parts: Parts) -> Option<Vec<u8>> {
    let paper = p.page.page();
    let mut pages = Vec::new();
    if parts.arrangement {
        pages.extend(print_arrange::pages(p, paper));
    }
    if parts.score {
        pages.extend(print_score::pages(p, p.selected_track, paper));
    }
    (!pages.is_empty()).then(|| pdf::write(&pages, &p.name))
}

/// The name the Save as PDF dialog starts with.
pub fn file_name(p: &Project) -> String {
    format!("{}.pdf", p.name)
}

/// The command that hands `file` to the default printer.
pub fn print_command(file: &Path) -> Command {
    if cfg!(windows) {
        let mut command = Command::new("powershell");
        // The path goes in a variable, so nothing in it is read as script.
        command
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg("Start-Process -FilePath $env:PROWAVE_PRINT_FILE -Verb Print")
            .env("PROWAVE_PRINT_FILE", file);
        command
    } else {
        let mut command = Command::new("lp");
        command.arg("--").arg(file);
        command
    }
}

/// Runs `command` on a thread; the result is what it said if it failed.
pub fn run(mut command: Command) -> Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-print".into())
        .spawn({
            let tx = tx.clone();
            move || {
                let done = match command.output() {
                    Ok(out) if out.status.success() => Ok(()),
                    Ok(out) => Err(String::from_utf8_lossy(&out.stderr).trim().to_string()),
                    Err(e) => Err(format!("{}: {e}", command.get_program().to_string_lossy())),
                };
                let _ = tx.send(done);
            }
        });
    if let Err(e) = spawned {
        let _ = tx.send(Err(e.to_string()));
    }
    rx
}

/// Writes the PDF to `path` and says whether it did.
pub fn save(s: &mut ViewState, pdf: &[u8], path: PathBuf) {
    s.status = Some(match std::fs::write(&path, pdf) {
        Ok(()) => trf("saved {}", &[&path.display()]),
        Err(e) => trf("cannot save {}: {}", &[&path.display(), &e]),
    });
}

/// Hands the PDF to the system's printing; [`poll`] reads how it went.
pub fn send(s: &mut ViewState, pdf: &[u8]) {
    let file = prowave_document::host::temp_dir().join(format!(
        "prowave-print-{}.pdf",
        prowave_document::host::process_id()
    ));
    match std::fs::write(&file, pdf) {
        Ok(()) => s.file_menu.print.sending = Some(run(print_command(&file))),
        Err(e) => s.status = Some(trf("cannot print: {}", &[&e])),
    }
}

/// Says in the status line how the print command ended, once it has.
pub fn poll(waker: &Waker, s: &mut ViewState) {
    let Some(sending) = &s.file_menu.print.sending else {
        return;
    };
    let done = match sending.try_recv() {
        Ok(done) => done,
        Err(TryRecvError::Empty) => {
            waker.wake_after(std::time::Duration::from_millis(100));
            return;
        }
        Err(TryRecvError::Disconnected) => Err(String::new()),
    };
    s.file_menu.print.sending = None;
    s.status = Some(match done {
        Ok(()) => tr("sent to the printer").to_string(),
        Err(e) => trf("cannot print: {}", &[&e]),
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_document_holds_what_is_asked_for() {
        let mut p = Project::demo();
        let both = Parts {
            arrangement: true,
            score: true,
        };
        let arrangement = Parts {
            arrangement: true,
            score: false,
        };
        p.selected_track = (0..p.tracks.len())
            .find(|&i| print_score::has_notes(&p, i))
            .unwrap();
        let alone = document(&p, arrangement).unwrap();
        assert!(document(&p, both).unwrap().len() > alone.len());
        let nothing = Parts {
            arrangement: false,
            score: false,
        };
        assert_eq!(document(&p, nothing), None);
    }

    #[test]
    fn the_system_print_command_gets_the_file_as_one_argument() {
        let file = Path::new("/tmp/a b; rm.pdf");
        let command = print_command(file);
        if cfg!(windows) {
            assert!(command.get_envs().any(|(k, _)| k == "PROWAVE_PRINT_FILE"));
        } else {
            let args: Vec<_> = command.get_args().collect();
            assert_eq!(args, ["--", "/tmp/a b; rm.pdf"]);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;
