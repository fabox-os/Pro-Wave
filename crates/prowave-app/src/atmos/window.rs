//! Mix > Dolby Atmos…: the room on or off, what the monitoring plays of it, and how each
//! track goes into it (Logic: Project Settings > Spatial Audio and the Atmos plug-in).

use super::{objects, placeable};
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::UiState;
use prowave_engine::spatial::{Monitor, Role, MAX_OBJECTS};

const LABELS: &[&str] = &["Dolby Atmos…", "3D Object Panner…"];

/// Which of the two windows are open.
#[derive(Default)]
pub(crate) struct State {
    pub(super) settings: bool,
    /// The track the 3D Object Panner shows.
    pub(super) panner: Option<usize>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.settings || self.panner.is_some()
    }
}

pub(crate) fn role_label(role: Role) -> &'static str {
    match role {
        Role::Stereo => tr("Stereo"),
        Role::Surround => tr("Surround Panner"),
        Role::Object => tr("3D Object"),
    }
}

/// The list of ways a track can go into the room.
pub(super) fn role_choice(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    role: &mut Role,
) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(role_label(*role))
        .show_ui(ui, |ui| {
            for r in [Role::Stereo, Role::Surround, Role::Object] {
                ui.selectable_value(role, r, role_label(r));
            }
        });
}

fn settings(ctx: &egui::Context, p: &mut Project, s: &mut State) {
    let mut open = true;
    egui::Window::new(tr("Dolby Atmos"))
        .id(egui::Id::unique("atmos_window"))
        .open(&mut open)
        .collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.checkbox(&mut p.atmos.on, tr("Dolby Atmos"));
            ui.horizontal(|ui| {
                ui.label(tr("Monitoring"));
                let m = &mut p.atmos.monitor;
                ui.radio_value(m, Monitor::Binaural, tr("Binaural (headphones)"));
                ui.radio_value(m, Monitor::Stereo, tr("Stereo speakers"));
            });
            ui.separator();
            let used = objects(p).len();
            ui.label(trf("7.1.2 bed, {} of {} objects", &[&used, &MAX_OBJECTS]));
            ui.add_enabled_ui(p.atmos.on, |ui| tracks(ui, p, s));
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(tr(
                    "The Stereo Out's effects and fader are heard in the monitoring, but are not in the ADM BWF file.",
                ))
                .weak(),
            );
        });
    s.settings &= open;
}

fn tracks(ui: &mut egui::Ui, p: &mut Project, s: &mut State) {
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            egui::Grid::new("atmos_tracks")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    for (i, t) in p.tracks.iter_mut().enumerate() {
                        if !placeable(t) {
                            continue;
                        }
                        ui.label(&t.name);
                        if t.output > 0 {
                            ui.weak(tr("Plays into a bus"));
                            ui.label("");
                        } else {
                            let role = &mut t.params.spatial.role;
                            role_choice(ui, ("atmos_role", i), role);
                            if ui.button(tr("Panner…")).clicked() {
                                s.panner = Some(i);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let state = &mut s.file_menu.atmos;
    if let Some(track) = super::panner::requested(ctx) {
        state.panner = Some(track);
    }
    if state.settings {
        settings(ctx, p, state);
    }
    if let Some(track) = state.panner {
        if !super::panner::window(ctx, p, track) {
            state.panner = None;
        }
    }
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &[],
    enabled: |label, p, _| {
        label == LABELS[0] || p.tracks.get(p.selected_track).is_some_and(placeable)
    },
    apply: |label, p, s| {
        if label == LABELS[0] {
            s.file_menu.atmos.settings = true;
        } else {
            s.file_menu.atmos.panner = Some(p.selected_track);
        }
    },
    window: Some(WindowId::Atmos),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;

    #[test]
    fn the_menu_opens_the_room_and_the_panner_of_the_selected_track() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        crate::menus::apply("Dolby Atmos…", &mut p, &mut s);
        crate::menus::apply("3D Object Panner…", &mut p, &mut s);
        assert_eq!(s.file_menu.atmos.panner, Some(p.selected_track));
        p.atmos.on = true;
        p.tracks[p.selected_track].params.spatial.role = Role::Object;
        let mut h = Harness::new(900.0, 700.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
        assert!(s.file_menu.atmos.is_open());
    }
}
