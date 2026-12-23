//! File > Print: the arrangement and the selected track's score as a PDF, laid out on the paper
//! of File > Page Setup…, to keep or to hand to the system's printing (`lp` on macOS and Linux,
//! the "Print" verb on Windows).
use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::waker::Waker;
use crate::{pdf, print_arrange, print_score, UiState};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};

const LABELS: &[&str] = &["Print"];

#[derive(Default)]
pub(crate) struct State {
    dialog: Option<Parts>,
    /// The system's print command, running.
    sending: Option<Receiver<Result<(), String>>>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.dialog.is_some() || self.sending.is_some()
    }
}

/// What to print.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Parts {
    arrangement: bool,
    score: bool,
}

/// The PDF of `parts`, or `None` when they hold nothing.
fn document(p: &Project, parts: Parts) -> Option<Vec<u8>> {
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

/// The command that hands `file` to the default printer.
fn print_command(file: &Path) -> Command {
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
fn run(mut command: Command) -> Receiver<Result<(), String>> {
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

fn save(s: &mut UiState, pdf: &[u8], path: PathBuf) {
    s.status = Some(match std::fs::write(&path, pdf) {
        Ok(()) => trf("saved {}", &[&path.display()]),
        Err(e) => trf("cannot save {}: {}", &[&path.display(), &e]),
    });
}

fn send(s: &mut UiState, pdf: &[u8]) {
    let file =
        crate::host::temp_dir().join(format!("prowave-print-{}.pdf", crate::host::process_id()));
    match std::fs::write(&file, pdf) {
        Ok(()) => s.file_menu.print.sending = Some(run(print_command(&file))),
        Err(e) => s.status = Some(trf("cannot print: {}", &[&e])),
    }
}

fn poll(waker: &Waker, s: &mut UiState) {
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

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    poll(&ctx.waker(), s);
    let Some(mut parts) = s.file_menu.print.dialog else {
        return;
    };
    let track = p.tracks.get(p.selected_track).map(|t| t.name.clone());
    let notes = print_score::has_notes(p, p.selected_track);
    parts.score &= notes;
    let (mut to_file, mut to_printer, mut cancel) = (false, false, false);
    let modal = egui::Modal::new(egui::Id::unique("print")).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.heading(tr("Print"));
        ui.add_space(6.0);
        ui.checkbox(&mut parts.arrangement, tr("Arrangement (all tracks)"));
        let label = trf("Score of \"{}\"", &[&track.as_deref().unwrap_or_default()]);
        ui.add_enabled(notes, egui::Checkbox::new(&mut parts.score, label));
        ui.weak(format!(
            "{} · {}",
            p.page.paper.name(),
            if p.page.landscape {
                tr("Landscape")
            } else {
                tr("Portrait")
            }
        ));
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let any = parts.arrangement || parts.score;
            to_printer = ui
                .add_enabled(any, egui::Button::new(tr("Print")))
                .clicked();
            to_file = ui
                .add_enabled(any, egui::Button::new(tr("Save as PDF…")))
                .clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.print.dialog = Some(parts);
    if cancel || modal.should_close() {
        s.file_menu.print.dialog = None;
        return;
    }
    if !to_file && !to_printer {
        return;
    }
    let Some(pdf) = document(p, parts) else {
        return;
    };
    if to_printer {
        s.file_menu.print.dialog = None;
        send(s, &pdf);
    } else if let Some(path) = rfd::FileDialog::new()
        .set_title(tr("Save as PDF"))
        .set_file_name(format!("{}.pdf", p.name))
        .add_filter("PDF", &["pdf"])
        .save_file()
    {
        s.file_menu.print.dialog = None;
        save(s, &pdf, path);
    }
}

pub(crate) const FEATURE: Feature = Feature {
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn print_offers_a_document_of_the_arrangement_and_the_score() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = (Project::demo(), UiState::new());
        crate::menus::apply("Print", &mut p, &mut s);
        assert!(s.file_menu.print.is_open());
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));

        let arrangement = document(
            &p,
            Parts {
                arrangement: true,
                score: false,
            },
        )
        .unwrap();
        let text = crate::pdf::tests::check(&arrangement);
        assert!(text.contains(&format!("({})", p.name)));
        let path = dir.path().join("song.pdf");
        save(&mut s, &arrangement, path.clone());
        assert_eq!(std::fs::read(&path).unwrap(), arrangement);

        // A track with notes adds score pages.
        p.selected_track = p
            .tracks
            .iter()
            .enumerate()
            .find(|(i, _)| print_score::has_notes(&p, *i))
            .map(|(i, _)| i)
            .unwrap();
        let both = document(
            &p,
            Parts {
                arrangement: true,
                score: true,
            },
        )
        .unwrap();
        assert!(both.len() > arrangement.len());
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

    #[test]
    fn a_print_command_that_fails_says_why() {
        let done = run(Command::new("/nonexistent/lp")).recv().unwrap();
        assert!(done.unwrap_err().contains("nonexistent"));
    }
}
