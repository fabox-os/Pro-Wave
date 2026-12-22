//! The Plug-in Manager's section on the scan of the hosted plug-ins: how long one file may
//! take, the blocked list and the files that did not scan.
use crate::hosted_plugins::{self, Failure, Reason};
use crate::i18n::{tr, trf};

fn draft_id() -> egui::Id {
    egui::Id::unique("plugin_manager_block_draft")
}

/// The blocked list: a line for each, "Allow" to take it off, and a field to add one.
fn blocked(ui: &mut egui::Ui) {
    let (lines, file) = hosted_plugins::blocked_list();
    ui.strong(tr("Blocked plug-ins"));
    for line in &lines {
        ui.horizontal(|ui| {
            if ui.button(tr("Allow")).clicked() {
                hosted_plugins::unblock(line);
            }
            ui.add(egui::Label::new(line).truncate());
        });
    }
    let mut draft: String = ui.data(|d| d.get_temp(draft_id())).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut draft)
                .hint_text(tr("File, name or ID"))
                .desired_width(260.0),
        );
        if ui.button(tr("Block")).clicked() && !draft.trim().is_empty() {
            hosted_plugins::block(&draft);
            draft.clear();
        }
    });
    ui.data_mut(|d| d.insert_temp(draft_id(), draft));
    if let Some(file) = file {
        ui.weak(trf("The list is kept in {}", &[&file.display()]));
    }
}

fn why(failure: &Failure) -> String {
    let reason = match failure.reason {
        Reason::Failed => tr("Crashed or could not be read"),
        Reason::TimedOut => tr("Took too long"),
    };
    if failure.quarantined() {
        format!(
            "{reason}. {}",
            tr("Left alone after failing more than three times")
        )
    } else {
        reason.to_string()
    }
}

fn failed(ui: &mut egui::Ui) {
    let failures = hosted_plugins::failures();
    if failures.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.strong(tr("Did not scan"));
    for failure in &failures {
        ui.horizontal(|ui| {
            if ui.button(tr("Try Again")).clicked() {
                hosted_plugins::forgive(&failure.path);
            }
            if ui.button(tr("Block")).clicked() {
                hosted_plugins::block(&failure.path.to_string_lossy());
            }
            ui.weak(why(failure));
            ui.add(egui::Label::new(failure.path.display().to_string()).truncate());
        });
    }
}

pub(super) fn show(ui: &mut egui::Ui) {
    egui::CollapsingHeader::new(tr("Plug-in scan"))
        .id_salt("plugin_manager_scan")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Time limit for one file"));
                let mut seconds = hosted_plugins::scan_timeout_seconds();
                let range =
                    hosted_plugins::MIN_TIMEOUT_SECONDS..=hosted_plugins::MAX_TIMEOUT_SECONDS;
                let field = egui::DragValue::new(&mut seconds).range(range).suffix(" s");
                if ui.add(field).changed() {
                    hosted_plugins::set_scan_timeout_seconds(seconds);
                }
            });
            blocked(ui);
            failed(ui);
        });
}
