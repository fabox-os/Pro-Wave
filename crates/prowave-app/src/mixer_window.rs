//! Window > Mixer (Logic: Open Mixer, ⌘2): the Mixer in a window of its own, which can go to
//! another screen while the main window shows the tracks and an editor. It is the same Mixer,
//! with its own horizontal scroll. Where the system has no separate windows it floats inside
//! the main one.
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::mixer::{self, Meters};
use crate::model::Project;
use crate::UiState;
use egui::{KeyboardShortcut, Modifiers};

const LABELS: &[&str] = &["Mixer"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.mixer_window.open,
    apply: |_, _, s| s.mixer_window.open = !s.mixer_window.open,
    shortcut: |_| Some(KeyboardShortcut::new(Modifiers::COMMAND, egui::Key::Num2)),
    ..Feature::NONE
};

#[derive(Default)]
pub struct State {
    pub open: bool,
    scroll_x: f32,
}

/// Draws the Mixer with the window's own scroll position.
fn contents(ui: &mut egui::Ui, p: &mut Project, s: &mut UiState, meters: &Meters) {
    std::mem::swap(&mut s.mixer.scroll_x, &mut s.mixer_window.scroll_x);
    mixer::show(ui, p, s, meters);
    std::mem::swap(&mut s.mixer.scroll_x, &mut s.mixer_window.scroll_x);
}

/// Whether the window floats inside the main one, where the docked Mixer would be a second
/// copy of the same controls.
pub fn floats_over_dock(ctx: &egui::Context, s: &UiState) -> bool {
    s.mixer_window.open && ctx.embed_viewports()
}

/// Draws the window while it is open. Call once per frame.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState, meters: &Meters) {
    if !s.mixer_window.open {
        return;
    }
    let title = trf("{} - Mixer", &[&p.name]);
    let height = mixer::min_panel_height(p, &s.mixer).max(560.0);
    if ctx.embed_viewports() {
        let mut open = true;
        egui::Window::new(title)
            .id(egui::Id::unique("mixer_window"))
            .open(&mut open)
            .default_size([760.0, height])
            .min_width(420.0)
            .show(ctx, |ui| contents(ui, p, s, meters));
        s.mixer_window.open = open;
        return;
    }
    let builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size([960.0, height + 40.0])
        .with_min_inner_size([420.0, mixer::min_panel_height(p, &s.mixer)]);
    let id = egui::ViewportId::from_hash_of("prowave_mixer");
    let closed = ctx.show_viewport_immediate(id, builder, |ui, _| {
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| contents(ui, p, s, meters));
        // Key commands work in this window too.
        let typing = ui.ctx().egui_wants_keyboard_input();
        crate::keys::dispatch(ui.ctx(), p, s, typing);
        ui.input(|i| i.viewport().close_requested())
    });
    if closed {
        s.mixer_window.open = false;
    }
}

/// The label of the dock while the window has the Mixer.
pub fn placeholder(ui: &mut egui::Ui) {
    ui.centered_and_justified(|ui| {
        ui.weak(tr("The Mixer is open in its own window."));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_entry_opens_and_closes_the_window() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        assert!(!crate::menus::checked("Mixer", &p, &s));
        crate::menus::apply("Mixer", &mut p, &mut s);
        assert!(s.mixer_window.open && crate::menus::checked("Mixer", &p, &s));
        let mut h = crate::ui_test::Harness::new(1200.0, 900.0);
        let meters = Meters::default();
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert!(s.mixer_window.open, "still open");
        assert!(floats_over_dock(&h.ctx, &s), "the test has one window only");
        crate::menus::apply("Mixer", &mut p, &mut s);
        assert!(!s.mixer_window.open);
    }
}
