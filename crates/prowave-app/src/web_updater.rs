//! The browser build's stand-in for the updater: a web page is updated by reloading it, and
//! Help > Check for Updates… says so.
use crate::i18n::tr;

#[derive(PartialEq, Eq)]
pub enum Action {
    None,
    /// Never happens in a browser.
    Quit,
}

pub struct Updater {
    asked: bool,
}

impl Updater {
    pub fn new() -> Self {
        Self { asked: false }
    }

    pub fn check_at_startup(&mut self) {}

    pub fn start_check(&mut self, manual: bool) {
        self.asked |= manual;
    }

    pub fn show(&mut self, ctx: &egui::Context, _unsaved: &dyn Fn() -> bool) -> Action {
        let mut open = self.asked;
        egui::Window::new(tr("Check for Updates…"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(tr(
                    "The browser version updates itself: reload the page to get the latest one.",
                ));
            });
        self.asked = open;
        Action::None
    }
}

pub fn clean_up_after_update() {}

pub fn run_helper_if_requested() -> bool {
    false
}

pub fn auto_enabled() -> bool {
    false
}

pub fn set_auto_enabled(_on: bool) {}
