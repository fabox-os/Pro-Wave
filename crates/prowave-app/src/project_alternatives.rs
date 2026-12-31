//! Project alternatives: independent, named arrangements inside one project. Sources are shared,
//! never deleted or overwritten by creating, switching or deleting an alternative.
use crate::{i18n::tr, model::Project, App};
use std::sync::Arc;

pub const MAX_ALTERNATIVES: usize = 16;

#[derive(Clone)]
pub struct Alternative {
    pub name: String,
    /// Flat arrangement with no alternative children; audio buffers and source paths are shared.
    pub arrangement: Arc<Project>,
}

pub fn valid_name(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty() && name.chars().count() <= 64 && !name.chars().any(char::is_control))
        .then(|| name.to_owned())
}

fn active(p: &Project) -> &str {
    p.active_alternative.as_deref().unwrap_or("Original")
}

fn available(p: &Project, name: &str, include_active: bool) -> bool {
    (!include_active || active(p) != name) && !p.alternatives.iter().any(|a| a.name == name)
}

fn snapshot(p: &Project) -> Arc<Project> {
    let mut snap = p.clone();
    snap.active_alternative = None;
    snap.alternatives.clear();
    snap.playing = false;
    snap.recording = false;
    snap.counting_in = false;
    snap.spotlight = None;
    Arc::new(snap)
}

/// Duplicate the current arrangement, then edit the named copy.
fn create(p: &mut Project, name: &str) -> bool {
    let Some(name) = valid_name(name) else {
        return false;
    };
    if p.alternatives.len() + 1 >= MAX_ALTERNATIVES || !available(p, &name, true) {
        return false;
    }
    p.alternatives.push(Alternative {
        name: active(p).to_owned(),
        arrangement: snapshot(p),
    });
    p.active_alternative = Some(name);
    true
}

fn rename(p: &mut Project, name: &str) -> bool {
    let Some(name) = valid_name(name) else {
        return false;
    };
    if !available(p, &name, false) {
        return false;
    }
    p.active_alternative = Some(name);
    true
}

/// Swap the live arrangement with the selected snapshot, preserving all unsaved edits.
fn switch(p: &mut Project, index: usize) -> bool {
    if index >= p.alternatives.len() {
        return false;
    }
    let old = snapshot(p);
    let name = active(p).to_owned();
    let chosen = p.alternatives.remove(index);
    let mut next = (*chosen.arrangement).clone();
    next.name.clone_from(&p.name);
    next.song_rev = p.song_rev.wrapping_add(1);
    next.alternatives = std::mem::take(&mut p.alternatives);
    next.alternatives.insert(
        index,
        Alternative {
            name,
            arrangement: old,
        },
    );
    next.active_alternative = Some(chosen.name);
    *p = next;
    true
}

/// Delete only an explicitly selected alternative. The current arrangement always survives.
fn delete(p: &mut Project, index: usize) -> bool {
    if index >= p.alternatives.len() {
        return false;
    }
    p.alternatives.remove(index);
    true
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Manage,
    New,
    Rename,
    Delete,
}

#[derive(Default)]
pub struct State {
    mode: Option<Mode>,
    name: String,
    confirm: Option<usize>,
}

impl State {
    pub fn open(&mut self, p: &Project, mode: Mode) {
        self.mode = Some(mode);
        self.confirm = None;
        self.name = if mode == Mode::Rename {
            active(p).to_owned()
        } else {
            String::new()
        };
    }
}

#[derive(Clone)]
enum Action {
    Close,
    Manage,
    New,
    Rename,
    Create(String),
    SetName(String),
    Switch(usize),
    Confirm(usize),
    Delete(usize),
}

impl App {
    pub fn can_edit_alternatives(&self) -> bool {
        !self.project.playing
            && !self.project.recording
            && !self.ui.rec.active()
            && !self.ui.audio_rec.active()
            && self.bounce.is_none()
            && self.region_bounce.is_none()
            && !self.ui.vst3_snapshot_pending
            && !self.ui.flex.busy()
            && !self.ui.flex.marker_dragging
            && self.ui.chooser.is_none()
    }

    fn alternative_action(&mut self, action: Action) {
        if !self.can_edit_alternatives() {
            self.ui.alternatives = State::default();
            self.ui.status = Some(tr("Stop playback or recording first.").into());
            return;
        }
        let state = &mut self.ui.alternatives;
        let p = &mut self.project;
        match action {
            Action::Close => *state = State::default(),
            Action::Manage => state.open(p, Mode::Manage),
            Action::New => state.open(p, Mode::New),
            Action::Rename => state.open(p, Mode::Rename),
            Action::Create(name) => {
                if create(p, &name) {
                    state.open(p, Mode::Manage);
                }
            }
            Action::SetName(name) => {
                if rename(p, &name) {
                    state.open(p, Mode::Manage);
                }
            }
            Action::Confirm(index) => state.confirm = Some(index),
            Action::Delete(index) => {
                if state.confirm == Some(index) && delete(p, index) {
                    state.open(p, Mode::Manage);
                }
            }
            Action::Switch(index) => {
                if switch(p, index) {
                    // Same project file and saved baseline; only arrangement/editor state changes.
                    // Reset workers, selection, and history so an undo cannot cross arrangements.
                    self.mcp_bridge = None;
                    self.ui.mcp_enabled = false;
                    if let Some(sync) = self.sync.as_mut() {
                        sync.reset_vst3_instruments();
                    }
                    self.ui.reset_views();
                    self.ui.track_dialog = None;
                    self.ui.show_drum_machine = None;
                    self.ui.drum_held = None;
                    self.ui.sysex_entry = None;
                    self.ui.score = crate::score::ScoreView::default();
                    self.ui.score_heard = None;
                    self.ui.lists = crate::event_list::ListView::default();
                    self.ui.steps = crate::step_editor::StepView::default();
                    self.ui.transform = crate::transform_ui::TransformView::default();
                    self.ui.groove = crate::groove::GrooveState::default();
                    self.ui.ripple = crate::ripplegrid::RippleState::default();
                    self.ui.skimmer = crate::skimmer_ui::Skimmer::default();
                    self.ui.undo_cmd = None;
                    self.history.reset(&self.project);
                    self.ui.alternatives = State::default();
                }
            }
        }
    }

    pub fn show_project_alternatives(&mut self, ctx: &egui::Context) {
        let p = &self.project;
        let state = &mut self.ui.alternatives;
        let Some(mode) = state.mode else { return };
        let mut action = None;
        let screen = ctx.content_rect();
        let width = (screen.width() - 48.0).clamp(210.0, 460.0);
        let list_height = (screen.height() - 200.0).clamp(90.0, 300.0);
        let accent = crate::studio_panel::MUTED;
        let modal = egui::Modal::new(egui::Id::unique("project_alternatives"))
            .frame(crate::studio_panel::frame(accent))
            .show(ctx, |ui| {
                alternate_style(ui);
                ui.set_width(width);
                let title = match mode {
                    Mode::Manage => tr("Project Alternatives…"),
                    Mode::New => tr("New Alternative…"),
                    Mode::Rename => tr("Rename Alternative…"),
                    Mode::Delete => tr("Delete Alternative"),
                };
                alternate_title(ui, title, &p.name);
                let count = format!("{}: {}", tr("Tracks"), p.tracks.len());
                if matches!(mode, Mode::New | Mode::Rename) {
                    active_row(ui, active(p), &count);
                    ui.label(tr("Name"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.name)
                            .char_limit(64)
                            .desired_width(f32::INFINITY),
                    );
                    let valid = valid_name(&state.name)
                        .is_some_and(|n| available(p, &n, mode == Mode::New));
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(tr("Cancel")).clicked() {
                            action = Some(Action::Manage);
                        }
                        if ui.add_enabled(valid, egui::Button::new(tr("OK"))).clicked() {
                            action = Some(if mode == Mode::New {
                                Action::Create(state.name.clone())
                            } else {
                                Action::SetName(state.name.clone())
                            });
                        }
                    });
                } else {
                    alternate_list(ui, list_height, "project_alternative_rows", |ui| {
                        active_row(ui, active(p), &count);
                        for (i, alternative) in p.alternatives.iter().enumerate() {
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                inactive_name(
                                    ui,
                                    &alternative.name,
                                    &format!(
                                        "{}: {}",
                                        tr("Tracks"),
                                        alternative.arrangement.tracks.len()
                                    ),
                                );
                                if state.confirm == Some(i) {
                                    if ui.button(tr("Cancel")).clicked() {
                                        action = Some(Action::Manage);
                                    }
                                    if ui.button(tr("Delete Alternative")).clicked() {
                                        action = Some(Action::Delete(i));
                                    }
                                } else {
                                    if mode == Mode::Manage && ui.button(tr("Open")).clicked() {
                                        action = Some(Action::Switch(i));
                                    }
                                    if ui.button(tr("Delete")).clicked() {
                                        action = Some(Action::Confirm(i));
                                    }
                                }
                            });
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                p.alternatives.len() + 1 < MAX_ALTERNATIVES,
                                egui::Button::new(tr("New")),
                            )
                            .on_hover_text(tr("New Alternative…"))
                            .clicked()
                        {
                            action = Some(Action::New);
                        }
                        if ui
                            .button(tr("Rename"))
                            .on_hover_text(tr("Rename Alternative…"))
                            .clicked()
                        {
                            action = Some(Action::Rename);
                        }
                        if ui.button(tr("Close")).clicked() {
                            action = Some(Action::Close);
                        }
                    });
                }
            });
        if modal.should_close() && action.is_none() {
            action = Some(Action::Close);
        }
        if let Some(action) = action {
            self.alternative_action(action);
        }
    }
}

/// Quiet native manager chrome shared by project arrangements and track playlists.
pub(crate) fn alternate_style(ui: &mut egui::Ui) {
    crate::studio_panel::style(ui, crate::studio_panel::MUTED);
    ui.style_mut().spacing.item_spacing = egui::vec2(6.0, 5.0);
    ui.style_mut().spacing.button_padding = egui::vec2(7.0, 3.0);
}

pub(crate) fn alternate_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(egui::RichText::new(title).size(16.0).strong());
    ui.label(
        egui::RichText::new(subtitle)
            .small()
            .color(crate::studio_panel::MUTED),
    );
    ui.add_space(3.0);
}

/// Single list enclosure, not separate decorative cards for each arrangement.
pub(crate) fn alternate_list(
    ui: &mut egui::Ui,
    height: f32,
    id: &'static str,
    rows: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .fill(crate::studio_panel::WELL)
        .stroke(egui::Stroke::new(1.0, crate::studio_panel::EDGE))
        .corner_radius(3)
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt(id)
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, rows);
        });
}

pub(crate) fn active_row(ui: &mut egui::Ui, name: &str, count: &str) {
    egui::Frame::new()
        .fill(egui::Color32::from_gray(46))
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(5, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("✓")
                        .strong()
                        .color(crate::studio_panel::TEXT),
                );
                let font = egui::FontId::proportional(13.0);
                let text = crate::mixer::elide(
                    ui.painter(),
                    name,
                    &font,
                    (ui.available_width() - 130.0).max(64.0),
                );
                ui.label(egui::RichText::new(text).strong())
                    .on_hover_text(name);
                ui.label(
                    egui::RichText::new(tr("Current"))
                        .small()
                        .color(crate::studio_panel::MUTED),
                );
                ui.label(
                    egui::RichText::new(count)
                        .small()
                        .color(crate::studio_panel::MUTED),
                );
            });
        });
}

pub(crate) fn inactive_name(ui: &mut egui::Ui, name: &str, count: &str) {
    let font = egui::FontId::proportional(13.0);
    let text = crate::mixer::elide(
        ui.painter(),
        name,
        &font,
        (ui.available_width() * 0.41).max(65.0),
    );
    ui.label(text).on_hover_text(name);
    ui.label(
        egui::RichText::new(count)
            .small()
            .color(crate::studio_panel::MUTED),
    );
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        file_commands::{content, tests::app, FileCmd},
        import::import_audio,
        menus, project_io,
    };
    use std::fs;

    #[test]
    fn menu_create_switch_delete_save_reopen_embeds_shared_and_inactive_media() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut a = app();
        let shared = dir.path().join("shared.wav");
        let second = dir.path().join("only-original.wav");
        project_io::tests::write_wav(&shared);
        project_io::tests::write_wav(&second);
        import_audio(&mut a.project, &shared, &ctx).unwrap();
        import_audio(&mut a.project, &second, &ctx).unwrap();
        let archive = dir.path().join("Arrangement.prowave");
        assert!(a.save_to(&archive));
        let before = a.saved.clone();
        let original_file = fs::read(&archive).unwrap();

        for (menu, mode) in [
            ("Project Alternatives…", Mode::Manage),
            ("New Alternative…", Mode::New),
            ("Rename Alternative…", Mode::Rename),
        ] {
            assert!(menus::enabled(menu, &a.project, &a.ui));
            menus::apply(menu, &mut a.project, &mut a.ui);
            assert_eq!(a.ui.file_cmd.take(), Some(FileCmd::Alternatives(mode)));
            a.run_file_cmd(FileCmd::Alternatives(mode), &ctx);
            assert_eq!(a.ui.alternatives.mode, Some(mode));
        }
        a.alternative_action(Action::Create("Radio Edit".into()));
        assert_eq!(active(&a.project), "Radio Edit");
        assert_eq!(a.project.alternatives.len(), 1);
        // Change just the live copy, removing a source used by the inactive original.
        a.project.tracks.pop();
        a.project.tempo = 111.0;
        a.project.tracks[0].regions[0].notes[0].pitch = 72;
        assert_eq!(a.saved, before);
        assert_ne!(content(&a.project), before);
        assert_eq!(fs::read(&archive).unwrap(), original_file);
        assert_eq!(a.path.as_deref(), Some(archive.as_path()));
        let (_, media) = project_io::to_doc(&a.project);
        assert_eq!(media.len(), 2);

        a.alternative_action(Action::Switch(0));
        assert_eq!(active(&a.project), "Original");
        assert_ne!(a.project.tempo, 111.0);
        let last = a.project.tracks.last_mut().unwrap();
        last.regions[0].params.gain_db = -3.0;
        a.alternative_action(Action::Switch(0));
        assert_eq!(a.project.tempo, 111.0);
        assert_eq!(a.project.tracks[0].regions[0].notes[0].pitch, 72);
        a.alternative_action(Action::SetName("Final Edit".into()));
        assert_eq!(active(&a.project), "Final Edit");
        assert!(a.save_to(&archive));
        fs::remove_file(&shared).unwrap();
        fs::remove_file(&second).unwrap();
        let (mut p, w) = project_io::open_project(&archive, &ctx).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(active(&p), "Final Edit");
        assert_eq!(p.tracks[0].regions[0].notes[0].pitch, 72);
        assert!(switch(&mut p, 0));
        let last = p.tracks.last().unwrap();
        assert_eq!(last.regions[0].params.gain_db, -3.0);
        assert!(last.regions[0].audio.as_ref().unwrap().file.path.is_file());
        assert_eq!(active(&p), "Original");

        a.project = p;
        a.alternative_action(Action::Delete(0));
        assert_eq!(a.project.alternatives.len(), 1); // unconfirmed
        a.alternative_action(Action::Confirm(0));
        a.alternative_action(Action::Delete(0));
        assert!(a.project.alternatives.is_empty());
        assert!(a.project.tracks.last().unwrap().regions[0].audio.is_some());
    }

    #[test]
    fn invalid_names_limits_and_playback_are_guarded() {
        let mut a = app();
        assert!(!create(&mut a.project, ""));
        assert!(!create(&mut a.project, "A\nB"));
        assert!(!create(&mut a.project, "Original"));
        for i in 1..MAX_ALTERNATIVES {
            assert!(create(&mut a.project, &format!("Alternative {i}")));
        }
        assert!(!create(&mut a.project, "Too many"));
        assert!(!rename(&mut a.project, "Original"));
        assert!(!switch(&mut a.project, 999));
        a.project.playing = true;
        let old = active(&a.project).to_owned();
        a.alternative_action(Action::Switch(0));
        assert_eq!(active(&a.project), old);
        assert!(!menus::enabled("Project Alternatives…", &a.project, &a.ui));
    }

    #[test]
    fn hostile_nested_alternatives_are_not_loaded_recursively() {
        let mut doc = prowave_project::ProjectDoc::default();
        doc.alternatives.push(prowave_project::AlternativeDoc {
            name: "Outer".into(),
            arrangement: Box::new(prowave_project::ProjectDoc {
                alternatives: vec![prowave_project::AlternativeDoc {
                    name: "Nested".into(),
                    arrangement: Box::default(),
                }],
                ..Default::default()
            }),
        });
        let (p, _) =
            project_io::from_doc(&doc, std::path::Path::new(""), &egui::Context::default());
        assert_eq!(p.alternatives.len(), 1);
        assert!(p.alternatives[0].arrangement.alternatives.is_empty());
    }
    #[test]
    fn studio_manager_draws_current_and_guarded_delete_without_mutating_arrangement() {
        let mut a = app();
        assert!(create(
            &mut a.project,
            "A long alternative name for narrow screens"
        ));
        a.ui.alternatives.open(&a.project, Mode::Manage);
        let mut h = crate::ui_test::Harness::new(390.0, 530.0);
        h.settle(|ui| a.show_project_alternatives(ui.ctx()));
        assert_eq!(a.project.alternatives.len(), 1);
        a.alternative_action(Action::Confirm(0));
        h.settle(|ui| a.show_project_alternatives(ui.ctx()));
        assert_eq!(a.ui.alternatives.confirm, Some(0));
        assert_eq!(
            a.project.alternatives.len(),
            1,
            "rendering a guard never confirms it"
        );
        a.alternative_action(Action::New);
        h.settle(|ui| a.show_project_alternatives(ui.ctx()));
        assert_eq!(a.ui.alternatives.mode, Some(Mode::New));
        assert_eq!(a.project.alternatives.len(), 1);
    }
}
