//! Closing the window with unsaved changes, and the question about a recovery copy found at
//! start; see [`prowave_studio::tidemark`].
pub(crate) use prowave_studio::tidemark::*;

use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::App;

impl App {
    /// The window was asked to close (its close button, Quit): the close is held back while
    /// the "save changes?" question is asked.
    pub fn handle_close_request(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.session.close_requested() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.request_repaint();
        }
    }

    /// The question about a recovery copy found at start. It has no Cancel: Escape or a click
    /// beside it leaves it open.
    pub fn show_recover_prompt(&mut self, ctx: &egui::Context) {
        let Some(c) = self.session.tidemark.offers.first().cloned() else {
            return;
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique(("tidemark", "recover_prompt"))).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("Pro Wave");
            ui.add_space(6.0);
            ui.label(trf(
                "Recover the project \"{}\" as it was on {}?",
                &[&c.name, &time_text(c.written)],
            ));
            ui.label(tr(
                "If you discard it, the recovery copy and its recordings are deleted.",
            ));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Discard")).clicked() {
                    answer = Some(false);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Recover")).clicked() {
                        answer = Some(true);
                    }
                });
            });
        });
        match answer {
            Some(true) => self.session.recover_offer(&ctx.waker()),
            Some(false) => self.session.discard_offer(),
            None => return,
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::file_commands::tests::app;

    #[test]
    fn the_recover_question_stays_open_until_it_is_answered() {
        // A copy left behind by a run that did not end cleanly.
        let root = tempfile::tempdir().unwrap();
        let left = root.path().join("left");
        std::fs::create_dir_all(&left).unwrap();
        let now = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let about = format!(r#"{{"name":"Song","written":{now}}}"#);
        std::fs::write(left.join("about.json"), about).unwrap();
        std::fs::write(left.join("copy.json"), "{}").unwrap();
        let mut a = app();
        a.session.tidemark = Tidemark::start_in(root.path());
        assert_eq!(a.session.tidemark.offers.len(), 1);

        // Drawing the question (nobody clicks) keeps it open.
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            a.show_recover_prompt(ui.ctx())
        });
        out.textures_delta.clear();
        assert_eq!(a.session.tidemark.offers.len(), 1);
        assert!(left.join("copy.json").is_file());
    }
}
