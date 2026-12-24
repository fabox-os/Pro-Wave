//! The interface of [`prowave_studio::print_project`].
pub(crate) use prowave_studio::print_project::*;

use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::{print_score, UiState};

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
        .set_file_name(file_name(p))
        .add_filter("PDF", &["pdf"])
        .save_file()
    {
        s.file_menu.print.dialog = None;
        save(s, &pdf, path);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::process::Command;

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
        let text = prowave_studio::pdf::test_support::check(&arrangement);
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
