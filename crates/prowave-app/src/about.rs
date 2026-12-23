//! Help > About Pro Wave: the version, the licence and the credits.
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::UiState;

const HOME: &str = "https://github.com/fabox-os/Pro-Wave";

/// The projects Pro Wave stands on, and what each is for.
const CREDITS: &[(&str, &str)] = &[
    ("egui, eframe, wgpu, rtrb, muda, Rhai", "MIT / Apache-2.0"),
    ("winit, cpal", "Apache-2.0"),
    ("midir, rfd", "MIT"),
    ("Symphonia", "MPL-2.0"),
];

/// The entries run here.
const LABELS: &[&str] = &["About Pro Wave"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| s.show_about = true,
    window: Some(WindowId::About),
    ..Feature::NONE
};

pub(crate) fn window(ctx: &egui::Context, s: &mut UiState) {
    if !s.show_about {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("About Pro Wave"))
        .id(egui::Id::unique("about"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(380.0);
            ui.vertical_centered(|ui| {
                ui.heading("Pro Wave");
                ui.label(trf("Version {}", &[&env!("CARGO_PKG_VERSION")]));
            });
            ui.add_space(8.0);
            ui.label(tr(
                "Free and open-source music production, written in Rust.",
            ));
            ui.label(trf("Licence: {}", &[&env!("CARGO_PKG_LICENSE")]));
            ui.hyperlink(HOME);
            ui.separator();
            ui.label(tr("Made with these open-source projects:"));
            egui::Grid::new("about-credits")
                .num_columns(2)
                .spacing([16.0, 2.0])
                .show(ui, |ui| {
                    for (name, licence) in CREDITS {
                        ui.label(*name);
                        ui.weak(*licence);
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
            ui.weak(tr(
                "Pro Wave is not affiliated with Apple. Logic Pro is a trademark of Apple Inc.",
            ));
        });
    if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        s.show_about = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Project;
    use crate::ui_test::Harness;
    use egui::{Event, Key, Modifiers};

    #[test]
    fn about_opens_its_window_and_escape_closes_it() {
        let (mut p, mut s) = (Project::empty(), UiState::new());
        (FEATURE.apply)("About Pro Wave", &mut p, &mut s);
        assert!(s.show_about);
        let mut h = Harness::new(800.0, 600.0);
        h.settle(|ui| window(ui.ctx(), &mut s));
        let id = egui::Id::unique("about");
        let shown = h.ctx.memory(|m| m.area_rect(id));
        assert!(shown.is_some_and(|r| r.width() >= 380.0), "{shown:?}");

        let escape = Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        h.frame(vec![escape], |ui| window(ui.ctx(), &mut s));
        assert!(!s.show_about);
    }
}
