//! The update window; the check and the install are [`prowave_studio::updater`].
pub(crate) use prowave_studio::updater::*;

use crate::i18n::{tr, trf};
use prowave_studio::updater::Updater as Flow;
use std::time::Duration;

/// What the app does after the window ran.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    None,
    /// The helper was started: close this program so it can update.
    Quit,
}

pub struct Updater(Flow);

/// What a button of the window asked for.
enum Pick {
    Install(Release),
    Skip(String),
    Dismiss,
    Restart,
}

impl Updater {
    pub fn new() -> Self {
        Self(Flow::new(env!("CARGO_PKG_VERSION"), true))
    }

    /// At startup: say what went wrong if the last update could not be installed, otherwise
    /// do the automatic check.
    pub fn check_at_startup(&mut self) {
        self.0.check_at_startup();
    }

    /// Looks for a newer release on a background thread.
    pub fn start_check(&mut self, manual: bool) {
        self.0.start_check(manual);
    }

    /// Draws the update window when there is something to say. `unsaved` says whether the
    /// project has changes that were not saved (the program is not closed over them).
    pub fn show(&mut self, ctx: &egui::Context, unsaved: &dyn Fn() -> bool) -> Action {
        self.0.poll();
        if self.0.busy() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if !self.0.shown() {
            return Action::None;
        }
        let mut pick = None;
        egui::Window::new(tr("Update"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -40.0))
            .show(ctx, |ui| {
                ui.set_width(380.0);
                pick = contents(ui, ctx, self.0.stage(), self.0.version(), unsaved);
            });
        match pick {
            Some(Pick::Install(release)) => self.0.start_install(release),
            Some(Pick::Skip(version)) => self.0.skip(&version),
            Some(Pick::Dismiss) => self.0.dismiss(),
            Some(Pick::Restart) => {
                if self.0.launch() {
                    return Action::Quit;
                }
            }
            None => {}
        }
        Action::None
    }
}

fn contents(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    stage: &Stage,
    current: &str,
    unsaved: &dyn Fn() -> bool,
) -> Option<Pick> {
    let mut pick = None;
    match stage {
        Stage::Available(release) => {
            ui.heading(trf("Pro Wave {} is available", &[&release.version]));
            ui.label(trf("You have {}.", &[&current]));
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .show(ui, |ui| {
                    ui.label(clean_notes(&release.notes));
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if release.asset.is_some() {
                    if ui.button(tr("Install update")).clicked() {
                        pick = Some(Pick::Install(release.clone()));
                    }
                } else if ui.button(tr("Download page")).clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab(&release.page));
                }
                if release.asset.is_some() && ui.button(tr("Download page")).clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab(&release.page));
                }
                if ui.button(tr("Later")).clicked() {
                    pick = Some(Pick::Dismiss);
                }
                if ui.button(tr("Skip this version")).clicked() {
                    pick = Some(Pick::Skip(release.version.clone()));
                }
            });
        }
        Stage::Installing(_, progress, _) => {
            let (text, fraction) = progress_text(progress);
            ui.label(text);
            ui.add(egui::ProgressBar::new(fraction));
        }
        Stage::Ready(release, _) => {
            let unsaved = unsaved();
            ui.heading(trf("Pro Wave {} is ready to install", &[&release.version]));
            ui.label(tr("Pro Wave will close, update and open again."));
            if unsaved {
                ui.label(tr("Save your project before updating"));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!unsaved, egui::Button::new(tr("Close and update")))
                    .clicked()
                {
                    pick = Some(Pick::Restart);
                }
                if ui.button(tr("Later")).clicked() {
                    pick = Some(Pick::Dismiss);
                }
            });
        }
        Stage::Saved(release, path, command) => {
            ui.label(trf(
                "Pro Wave {} was downloaded and checked: {}",
                &[&release.version, &path.display()],
            ));
            ui.label(tr("To install it, run this in a terminal:"));
            ui.add(
                egui::Label::new(egui::RichText::new(command).monospace())
                    .wrap()
                    .selectable(true),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Copy command")).clicked() {
                    ctx.copy_text(command.clone());
                }
                if ui.button(tr("Close")).clicked() {
                    pick = Some(Pick::Dismiss);
                }
            });
        }
        Stage::UpToDate => {
            ui.label(trf("Pro Wave is up to date ({}).", &[&current]));
            if ui.button(tr("Close")).clicked() {
                pick = Some(Pick::Dismiss);
            }
        }
        Stage::Failed(e) => {
            ui.label(trf("The update did not work: {}", &[e]));
            if ui.button(tr("Close")).clicked() {
                pick = Some(Pick::Dismiss);
            }
        }
        Stage::Idle | Stage::Checking(_) => {}
    }
    pick
}
