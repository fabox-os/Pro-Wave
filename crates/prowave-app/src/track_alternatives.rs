//! Named region playlists on a single track, independent of channel-strip and automation
//! settings. Only the active playlist enters playback; inactive sources survive native saves.
use crate::{
    i18n::tr,
    model::{Project, Region, Track, TrackKind},
    project_alternatives::valid_name,
    App, UiState,
};
use std::sync::Arc;

pub const MAX_PLAYLISTS: usize = 16;

#[derive(Clone, Default)]
pub struct Playlist {
    pub active: Option<String>,
    pub inactive: Vec<TrackAlternative>,
}

#[derive(Clone)]
pub struct TrackAlternative {
    pub name: String,
    pub regions: Arc<Vec<Region>>,
}

pub fn supports(kind: TrackKind) -> bool {
    kind.has_regions()
}

fn active(t: &Track) -> &str {
    t.playlist.active.as_deref().unwrap_or("Original")
}

fn available(t: &Track, name: &str, include_active: bool) -> bool {
    (!include_active || active(t) != name) && !t.playlist.inactive.iter().any(|a| a.name == name)
}

fn create(t: &mut Track, name: &str, duplicate: bool) -> bool {
    let Some(name) = valid_name(name) else {
        return false;
    };
    if !supports(t.kind)
        || t.playlist.inactive.len() + 1 >= MAX_PLAYLISTS
        || !available(t, &name, true)
    {
        return false;
    }
    let previous_name = active(t).to_owned();
    let previous_regions = if duplicate {
        t.regions.clone()
    } else {
        std::mem::take(&mut t.regions)
    };
    t.playlist.inactive.push(TrackAlternative {
        name: previous_name,
        regions: Arc::new(previous_regions),
    });
    t.playlist.active = Some(name);
    true
}

fn switch(t: &mut Track, index: usize) -> bool {
    if !supports(t.kind) || index >= t.playlist.inactive.len() {
        return false;
    }
    let name = active(t).to_owned();
    let previous = t.playlist.inactive.remove(index);
    let next = Arc::unwrap_or_clone(previous.regions);
    let regions = std::mem::replace(&mut t.regions, next);
    t.playlist.inactive.insert(
        index,
        TrackAlternative {
            name,
            regions: Arc::new(regions),
        },
    );
    t.playlist.active = Some(previous.name);
    true
}

fn rename(t: &mut Track, name: &str) -> bool {
    let Some(name) = valid_name(name) else {
        return false;
    };
    if !supports(t.kind) || !available(t, &name, false) {
        return false;
    }
    t.playlist.active = Some(name);
    true
}

fn delete(t: &mut Track, index: usize) -> bool {
    if !supports(t.kind) || index >= t.playlist.inactive.len() {
        return false;
    }
    t.playlist.inactive.remove(index);
    true
}

#[derive(Default)]
pub struct State {
    pub open: bool,
    editing: Option<Edit>,
    name: String,
    confirm: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    New,
    Duplicate,
    Rename,
}

impl State {
    pub fn open(&mut self) {
        *self = Self {
            open: true,
            ..Default::default()
        };
    }
}

#[derive(Clone)]
enum Action {
    Close,
    Manage,
    Begin(Edit),
    Create(String, bool),
    Rename(String),
    Switch(usize),
    Confirm(usize),
    Delete(usize),
}

pub fn enabled(p: &Project, s: &UiState) -> bool {
    p.tracks
        .get(p.selected_track)
        .is_some_and(|t| supports(t.kind))
        && !p.playing
        && !p.recording
        && !p.counting_in
        && !s.rec.active()
        && !s.audio_rec.active()
        && !s.picker_busy
        && !s.bouncing
        && !s.flex.busy()
        && !s.flex.marker_dragging
        && s.chooser.is_none()
        && !s.vst3_snapshot_pending
}

impl App {
    fn track_alternative_action(&mut self, action: Action) {
        if !enabled(&self.project, &self.ui)
            || self.bounce.is_some()
            || self.region_bounce.is_some()
        {
            self.ui.track_alternatives = State::default();
            return;
        }
        let state = &mut self.ui.track_alternatives;
        let ti = self.project.selected_track;
        let t = &mut self.project.tracks[ti];
        match action {
            Action::Close => {
                *state = State::default();
                return;
            }
            Action::Manage => {
                state.open();
                return;
            }
            Action::Begin(edit) => {
                state.editing = Some(edit);
                state.confirm = None;
                state.name = if edit == Edit::Rename {
                    active(t).into()
                } else {
                    String::new()
                };
                return;
            }
            Action::Confirm(index) => {
                state.confirm = Some(index);
                return;
            }
            _ => {}
        }
        // Keep normal project undo history: a switch, new playlist or deletion is a single
        // reversible editing step (even if the user had not finished the preceding gesture).
        self.history.record(&self.project);
        let t = &mut self.project.tracks[ti];
        let (changed, arrangement_changed) = match action {
            Action::Create(name, duplicate) => (create(t, &name, duplicate), !duplicate),
            Action::Rename(name) => (rename(t, &name), false),
            Action::Switch(index) => (switch(t, index), true),
            Action::Delete(index) => (state.confirm == Some(index) && delete(t, index), false),
            _ => (false, false),
        };
        if !changed {
            return;
        }
        state.open();
        if arrangement_changed {
            self.project.song_rev = self.project.song_rev.wrapping_add(1);
            self.project.spotlight = None;
            self.project.stamp_generated();
            self.project.groove_key = 0;
            self.project.groove_onsets = Arc::new(Vec::new());
            self.ui.tracks.clear_selection();
            self.ui.piano = crate::piano_roll::PianoView::default();
            self.ui.audio_editor = crate::audio_editor::AudioEditorView::default();
            self.ui.lists = crate::event_list::ListView::default();
            self.ui.score = crate::score::ScoreView::default();
            self.ui.score_heard = None;
            self.ui.steps = crate::step_editor::StepView::default();
            self.ui.flex = crate::flex_edit::FlexState::default();
            self.ui.groove = crate::groove::GrooveState::default();
            self.ui.skimmer = crate::skimmer_ui::Skimmer::default();
            self.ui.audition.clear();
            self.ui.scene.clear();
            self.ui.piano_focus = false;
        }
        self.history.record(&self.project);
    }

    pub fn show_track_alternatives(&mut self, ctx: &egui::Context) {
        if !self.ui.track_alternatives.open {
            return;
        }
        if !enabled(&self.project, &self.ui) {
            self.ui.track_alternatives = State::default();
            return;
        }
        let t = &self.project.tracks[self.project.selected_track];
        let state = &mut self.ui.track_alternatives;
        let mut action = None;
        use crate::project_alternatives::{
            active_row, alternate_list, alternate_style, alternate_title, inactive_name,
        };
        let screen = ctx.content_rect();
        let width = (screen.width() - 48.0).clamp(210.0, 460.0);
        let list_height = (screen.height() - 200.0).clamp(90.0, 300.0);
        let modal = egui::Modal::new(egui::Id::unique("track_alternatives"))
            .frame(crate::studio_panel::frame(crate::studio_panel::MUTED))
            .show(ctx, |ui| {
                alternate_style(ui);
                ui.set_width(width);
                let title = match state.editing {
                    Some(Edit::New) => tr("New Alternative…"),
                    Some(Edit::Duplicate) => tr("Duplicate Alternative…"),
                    Some(Edit::Rename) => tr("Rename Alternative…"),
                    None => tr("Track Alternatives…"),
                };
                alternate_title(ui, title, &t.name);
                let count = format!("{}: {}", tr("Region"), t.regions.len());
                if let Some(edit) = state.editing {
                    active_row(ui, active(t), &count);
                    ui.label(tr("Name"));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.name)
                            .char_limit(64)
                            .desired_width(f32::INFINITY),
                    );
                    let valid = valid_name(&state.name)
                        .is_some_and(|n| available(t, &n, edit != Edit::Rename));
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(tr("Cancel")).clicked() {
                            action = Some(Action::Manage);
                        }
                        if ui.add_enabled(valid, egui::Button::new(tr("OK"))).clicked() {
                            action = Some(match edit {
                                Edit::Rename => Action::Rename(state.name.clone()),
                                _ => Action::Create(state.name.clone(), edit == Edit::Duplicate),
                            });
                        }
                    });
                } else {
                    alternate_list(ui, list_height, "track_alternative_rows", |ui| {
                        active_row(ui, active(t), &count);
                        for (i, alternative) in t.playlist.inactive.iter().enumerate() {
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                inactive_name(
                                    ui,
                                    &alternative.name,
                                    &format!("{}: {}", tr("Region"), alternative.regions.len()),
                                );
                                if state.confirm == Some(i) {
                                    if ui.button(tr("Cancel")).clicked() {
                                        action = Some(Action::Manage);
                                    }
                                    if ui.button(tr("Delete Alternative")).clicked() {
                                        action = Some(Action::Delete(i));
                                    }
                                } else {
                                    if ui.button(tr("Open")).clicked() {
                                        action = Some(Action::Switch(i));
                                    }
                                    if ui.button(tr("Delete")).clicked() {
                                        action = Some(Action::Confirm(i));
                                    }
                                }
                            });
                        }
                    });
                    let can_add = t.playlist.inactive.len() + 1 < MAX_PLAYLISTS;
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(can_add, egui::Button::new(tr("New")))
                            .on_hover_text(tr("New Alternative…"))
                            .clicked()
                        {
                            action = Some(Action::Begin(Edit::New));
                        }
                        if ui
                            .add_enabled(can_add, egui::Button::new(tr("Duplicate Alternative…")))
                            .clicked()
                        {
                            action = Some(Action::Begin(Edit::Duplicate));
                        }
                        if ui
                            .button(tr("Rename"))
                            .on_hover_text(tr("Rename Alternative…"))
                            .clicked()
                        {
                            action = Some(Action::Begin(Edit::Rename));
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
            self.track_alternative_action(action);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        file_commands::{content, tests::app},
        model::{Note, RegionParams},
        project_io,
    };
    use std::{
        fs,
        sync::atomic::{AtomicBool, AtomicU64},
    };

    fn test_project() -> Project {
        let mut p = Project::empty();
        p.tracks[0].regions.push(Region {
            name: "Test Note".into(),
            start_bar: 1.0,
            len_bars: 1.0,
            notes: vec![Note {
                start: 0.0,
                len: 1.0,
                pitch: 60,
                vel: 100,
            }],
            controls: vec![],
            folder: None,
            generated: None,
            aria: None,
            audio: None,
            params: RegionParams::default(),
        });
        p
    }

    fn peak(p: &Project) -> f32 {
        let progress = AtomicU64::new(0);
        let samples = crate::bounce::render_with_offset(
            p.clone(),
            48_000,
            24_000,
            &progress,
            &progress,
            0,
            &AtomicBool::new(false),
        )
        .unwrap()
        .unwrap();
        samples.iter().map(|x| x.abs()).fold(0.0, f32::max)
    }

    #[test]
    fn actual_menu_switch_selects_only_active_midi_for_render_and_undo() {
        let mut a = app();
        a.project = test_project();
        a.history.reset(&a.project);
        a.saved = content(&a.project);
        let saved = a.saved.clone();
        let initial_peak = peak(&a.project);
        assert!(initial_peak > 0.001);
        assert!(crate::menus::enabled(
            "Track Alternatives…",
            &a.project,
            &a.ui
        ));
        crate::menus::apply("Track Alternatives…", &mut a.project, &mut a.ui);
        assert!(a.ui.track_alternatives.open);
        a.track_alternative_action(Action::Create("Blank".into(), false));
        assert_eq!(active(&a.project.tracks[0]), "Blank");
        assert!(a.project.tracks[0].regions.is_empty());
        assert!(peak(&a.project) < 0.00001);
        assert_eq!(a.saved, saved);
        assert!(a.history.undo(&mut a.project));
        assert_eq!(active(&a.project.tracks[0]), "Original");
        assert!(peak(&a.project) > 0.001);
        assert!(a.history.redo(&mut a.project));
        assert_eq!(active(&a.project.tracks[0]), "Blank");
        a.track_alternative_action(Action::Switch(0));
        assert!(peak(&a.project) > 0.001);
        a.track_alternative_action(Action::Create("Copy".into(), true));
        a.project.tracks[0].regions[0].notes[0].pitch = 72;
        a.project.tracks[0].volume_db = -6.0; // strip settings are shared
        let original = a.project.tracks[0]
            .playlist
            .inactive
            .iter()
            .position(|a| a.name == "Original")
            .unwrap();
        a.track_alternative_action(Action::Switch(original));
        assert_eq!(a.project.tracks[0].regions[0].notes[0].pitch, 60);
        assert_eq!(a.project.tracks[0].volume_db, -6.0);
        a.track_alternative_action(Action::Switch(original));
        assert_eq!(a.project.tracks[0].regions[0].notes[0].pitch, 72);
        a.track_alternative_action(Action::Delete(original));
        assert_eq!(a.project.tracks[0].playlist.inactive.len(), 2);
        a.track_alternative_action(Action::Confirm(original));
        a.track_alternative_action(Action::Delete(original));
        assert_eq!(a.project.tracks[0].playlist.inactive.len(), 1);
        assert!(a.history.undo(&mut a.project));
        assert_eq!(a.project.tracks[0].playlist.inactive.len(), 2);
    }

    #[test]
    fn inactive_audio_media_roundtrip_survives_original_deletion_and_track_reordering() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("playlist.wav");
        project_io::tests::write_wav(&wav);
        let mut p = test_project();
        crate::import::import_audio(&mut p, &wav, &ctx).unwrap();
        let t = &mut p.tracks[1];
        t.regions[0].params.gain_db = -4.0;
        assert!(create(t, "Duplicate", true));
        assert_eq!(project_io::to_doc(&p).1.len(), 1); // deduplicated
        assert!(create(&mut p.tracks[1], "Blank", false));
        p.tracks.swap(0, 1);
        let dest = dir.path().join("Playlists.prowave");
        project_io::save_project(&p, &dest).unwrap();
        assert_eq!(
            prowave_project::read_document(&dest)
                .unwrap()
                .format_version,
            2
        );
        fs::remove_file(wav).unwrap();
        let (mut p, warnings) = project_io::open_project(&dest, &ctx).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let t = &mut p.tracks[0];
        assert_eq!(active(t), "Blank");
        assert!(t.regions.is_empty());
        assert!(switch(t, 0));
        assert_eq!(active(t), "Original");
        let a = t.regions[0].audio.as_ref().unwrap();
        assert!(a.file.path.is_file());
        assert_eq!(t.regions[0].params.gain_db, -4.0);
        assert!(rename(t, "Take 1"));
        assert!(!rename(t, "Blank")); // cannot collide
        assert!(switch(t, 0));
        assert_eq!(active(t), "Blank");
        assert!(t.regions.is_empty());
    }

    #[test]
    fn guards_unsupported_track_and_transport() {
        let mut a = app();
        let t = &mut a.project.tracks[0];
        assert!(!create(t, "Original", false));
        for n in 1..MAX_PLAYLISTS {
            assert!(create(t, &format!("Playlist {n}"), false));
        }
        assert!(!create(t, "Overflow", false));
        a.project.playing = true;
        let old = active(&a.project.tracks[0]).to_owned();
        a.track_alternative_action(Action::Switch(0));
        assert_eq!(active(&a.project.tracks[0]), old);
        assert!(!enabled(&a.project, &a.ui));
        let folder = &mut Track::new("Folder", TrackKind::Folder);
        assert!(!create(folder, "Invalid", false));
    }
    #[test]
    fn studio_track_manager_draws_real_playlist_and_guarded_delete_on_narrow_screen() {
        let mut a = app();
        a.project = test_project();
        assert!(create(
            &mut a.project.tracks[0],
            "Alternative with a long name",
            false
        ));
        a.ui.track_alternatives.open();
        let mut h = crate::ui_test::Harness::new(390.0, 530.0);
        h.settle(|ui| a.show_track_alternatives(ui.ctx()));
        assert!(a.project.tracks[0].regions.is_empty());
        a.track_alternative_action(Action::Confirm(0));
        h.settle(|ui| a.show_track_alternatives(ui.ctx()));
        assert_eq!(a.ui.track_alternatives.confirm, Some(0));
        assert_eq!(a.project.tracks[0].playlist.inactive.len(), 1);
        assert_eq!(a.project.tracks[0].playlist.inactive[0].regions.len(), 1);
        a.track_alternative_action(Action::Begin(Edit::Duplicate));
        h.settle(|ui| a.show_track_alternatives(ui.ctx()));
        assert!(a.ui.track_alternatives.editing == Some(Edit::Duplicate));
        assert_eq!(a.project.tracks[0].playlist.inactive.len(), 1);
    }
}
