//! File > Alternatives (New, Rename, Delete), the list at the foot of that submenu and File >
//! Project Alternatives…, the window that lists them. See `alternatives` for what they are.
use crate::alternatives;
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::prompts::{self, Reply};
use crate::undo::UndoCmd;
use crate::UiState;

const LABELS: &[&str] = &[
    "New Alternative…",
    "Rename Alternative…",
    "Delete Alternative",
    "Project Alternatives…",
];

#[derive(Default)]
pub(crate) struct State {
    /// The Project Alternatives window.
    list: bool,
    ask: Option<Ask>,
}

enum Ask {
    /// The name of a new alternative.
    New {
        name: String,
        error: Option<String>,
    },
    /// The new name of alternative `at`.
    Rename {
        at: usize,
        name: String,
        error: Option<String>,
    },
    Delete {
        at: usize,
        name: String,
    },
}

impl State {
    /// Whether the Project Alternatives window is open, and closing it (File > Close).
    pub(crate) fn list_open(&self) -> bool {
        self.list
    }

    pub(crate) fn close_list(&mut self) {
        self.list = false;
    }

    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.list || self.ask.is_some()
    }
}

/// After another alternative was put on screen: forget what indexes into the one before, and its
/// undo steps (each alternative has its own editing).
fn shown(s: &mut UiState, p: &Project) {
    let windows = std::mem::take(&mut s.file_menu);
    s.reset_views();
    s.file_menu = windows;
    s.undo_cmd = Some(UndoCmd::Clear);
    let names = p.alternatives.names();
    if let Some(name) = names.get(p.alternatives.current()) {
        s.status = Some(trf("alternative: {}", &[name]));
    }
}

/// Whether another alternative can take over: not while something records into or renders the
/// one on screen.
pub(crate) fn can_switch(p: &Project, s: &UiState) -> bool {
    !p.recording && !s.file_menu.rendering()
}

/// Puts alternative `to` on screen (a line of the Alternatives submenu or of the window).
pub(crate) fn show_alternative(p: &mut Project, s: &mut UiState, to: usize) {
    if can_switch(p, s) && alternatives::switch(p, to) {
        shown(s, p);
    }
}

fn enabled(label: &str, p: &Project, s: &UiState) -> bool {
    match label {
        // The main alternative cannot be deleted, and nothing changes under a render.
        "New Alternative…" => can_switch(p, s),
        "Delete Alternative" => p.alternatives.current() > 0 && can_switch(p, s),
        "Rename Alternative…" => p.alternatives.len() > 1,
        _ => true,
    }
}

fn ask_delete(p: &Project, at: usize) -> Option<Ask> {
    let name = p.alternatives.names().get(at)?.clone();
    Some(Ask::Delete { at, name })
}

fn ask_rename(p: &Project, at: usize) -> Option<Ask> {
    let name = p.alternatives.names().get(at)?.clone();
    Some(Ask::Rename {
        at,
        name,
        error: None,
    })
}

fn ask_new(p: &Project) -> Ask {
    Ask::New {
        name: alternatives::free_name(p),
        error: None,
    }
}

fn apply(label: &str, p: &mut Project, s: &mut UiState) {
    let current = p.alternatives.current();
    match label {
        "New Alternative…" => s.file_menu.alternatives.ask = Some(ask_new(p)),
        "Rename Alternative…" => s.file_menu.alternatives.ask = ask_rename(p, current),
        "Delete Alternative" => s.file_menu.alternatives.ask = ask_delete(p, current),
        _ => s.file_menu.alternatives.list = true,
    }
}

/// Why `name` cannot be the name of alternative `at` (`None`: a new one), if it cannot.
fn refusal(p: &Project, name: &str, at: Option<usize>) -> Option<String> {
    if at.is_none() && p.alternatives.len() >= alternatives::MAX_ALTERNATIVES {
        return Some(trf(
            "A project can have {} alternatives.",
            &[&alternatives::MAX_ALTERNATIVES],
        ));
    }
    match prompts::valid_name(name) {
        None => Some(prompts::name_help().to_string()),
        Some(name) if !alternatives::name_is_free(p, &name, at) => {
            Some(tr("Another alternative has that name.").to_string())
        }
        Some(_) => None,
    }
}

/// Applies the answer to the question on screen.
fn answer(p: &mut Project, s: &mut UiState, reply: Reply) {
    let Some(ask) = s.file_menu.alternatives.ask.take() else {
        return;
    };
    if reply == Reply::Cancel {
        return;
    }
    match ask {
        Ask::New { name, .. } => match refusal(p, &name, None) {
            Some(error) => {
                s.file_menu.alternatives.ask = Some(Ask::New {
                    name,
                    error: Some(error),
                });
            }
            None => {
                if alternatives::create(p, name.trim()) {
                    shown(s, p);
                }
            }
        },
        Ask::Rename { at, name, .. } => match refusal(p, &name, Some(at)) {
            Some(error) => {
                s.file_menu.alternatives.ask = Some(Ask::Rename {
                    at,
                    name,
                    error: Some(error),
                });
            }
            None => {
                alternatives::rename(p, at, name.trim());
            }
        },
        Ask::Delete { at, .. } => {
            let was_shown = at == p.alternatives.current();
            if alternatives::delete(p, at) {
                if was_shown {
                    shown(s, p);
                } else {
                    s.undo_cmd = Some(UndoCmd::Clear);
                }
            }
        }
    }
}

fn question(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(ask) = s.file_menu.alternatives.ask.as_mut() else {
        return;
    };
    let reply = match ask {
        Ask::New { name, error } => prompts::name_window(
            ctx,
            "new-alternative",
            tr("New Alternative"),
            name,
            tr("Done"),
            error.as_deref(),
        ),
        Ask::Rename { name, error, .. } => prompts::name_window(
            ctx,
            "rename-alternative",
            tr("Rename Alternative"),
            name,
            tr("Rename"),
            error.as_deref(),
        ),
        Ask::Delete { name, .. } => prompts::confirm(
            ctx,
            "delete-alternative",
            &trf("Delete the alternative \"{}\"?", &[name]),
            tr("This cannot be undone."),
            tr("Delete"),
        ),
    };
    if let Some(reply) = reply {
        answer(p, s, reply);
    }
}

fn list_window(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.file_menu.alternatives.list {
        return;
    }
    let mut open = true;
    let (names, current) = (p.alternatives.names(), p.alternatives.current());
    let busy = !can_switch(p, s);
    let mut switch_to = None;
    let mut ask = None;
    egui::Window::new(tr("Project Alternatives"))
        .id(egui::Id::unique("project-alternatives"))
        .open(&mut open)
        .collapsible(false)
        .default_width(360.0)
        .default_pos([440.0, 110.0])
        .show(ctx, |ui| {
            egui::Grid::new("alternatives")
                .striped(true)
                .show(ui, |ui| {
                    for (i, name) in names.iter().enumerate() {
                        let row = ui.selectable_label(i == current, name);
                        if row.double_clicked() && !busy {
                            switch_to = Some(i);
                        }
                        if ui
                            .add_enabled(i != current && !busy, egui::Button::new(tr("Open")))
                            .clicked()
                        {
                            switch_to = Some(i);
                        }
                        if ui
                            .add_enabled(names.len() > 1, egui::Button::new(tr("Rename…")))
                            .clicked()
                        {
                            ask = ask_rename(p, i);
                        }
                        if ui
                            .add_enabled(i > 0 && !busy, egui::Button::new(tr("Delete")))
                            .clicked()
                        {
                            ask = ask_delete(p, i);
                        }
                        ui.end_row();
                    }
                });
            ui.separator();
            if ui
                .add_enabled(!busy, egui::Button::new(tr("New Alternative…")))
                .clicked()
            {
                ask = Some(ask_new(p));
            }
        });
    s.file_menu.alternatives.list = open;
    if ask.is_some() {
        s.file_menu.alternatives.ask = ask;
    }
    if let Some(to) = switch_to {
        show_alternative(p, s, to);
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    list_window(ctx, p, s);
    question(ctx, p, s);
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply,
    window: Some(WindowId::Alternatives),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::waker::Waker;

    fn name_it(s: &mut UiState, new_name: &str) {
        match s.file_menu.alternatives.ask.as_mut() {
            Some(Ask::New { name, .. } | Ask::Rename { name, .. }) => *name = new_name.into(),
            _ => panic!("no name is asked for"),
        }
    }

    #[test]
    fn the_menu_entries_make_rename_and_delete_an_alternative() {
        let (mut p, mut s) = (Project::demo(), UiState::new());
        assert!(!crate::menus::enabled("Delete Alternative", &p, &s));
        assert!(!crate::menus::enabled("Rename Alternative…", &p, &s));

        crate::menus::apply("New Alternative…", &mut p, &mut s);
        assert!(s.file_menu.alternatives.is_open());
        answer(&mut p, &mut s, Reply::Ok);
        assert_eq!(p.alternatives.names(), ["Main", "Alternative 2"]);
        assert_eq!(p.alternatives.current(), 1);
        assert_eq!(s.undo_cmd, Some(UndoCmd::Clear));

        crate::menus::apply("Rename Alternative…", &mut p, &mut s);
        name_it(&mut s, "Main");
        answer(&mut p, &mut s, Reply::Ok);
        assert!(s.file_menu.alternatives.is_open(), "the name is taken");
        name_it(&mut s, "Radio edit");
        answer(&mut p, &mut s, Reply::Ok);
        assert_eq!(p.alternatives.names(), ["Main", "Radio edit"]);

        crate::menus::apply("Delete Alternative", &mut p, &mut s);
        answer(&mut p, &mut s, Reply::Cancel);
        assert_eq!(p.alternatives.len(), 2, "cancelled");
        crate::menus::apply("Delete Alternative", &mut p, &mut s);
        answer(&mut p, &mut s, Reply::Ok);
        assert_eq!(p.alternatives.len(), 1);
    }

    #[test]
    fn alternatives_are_saved_in_the_project_file_with_their_audio() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("take.wav");
        prowave_document::test_support::write_wav(&wav);
        let waker = Waker::default();
        let mut p = Project::demo();
        p.tempo = 100.0;
        assert!(alternatives::create(&mut p, "With audio"));
        p.tempo = 80.0;
        let t = p.add_track(crate::model::TrackKind::Audio);
        let audio =
            crate::import::audio_region(prowave_engine::AudioFile::open(&wav).unwrap(), &waker);
        p.tracks[t]
            .regions
            .push(crate::model::Region::from_audio("take", 1.0, 1.0, audio));
        // The main one is the one on screen when saving: the audio is only in the other.
        assert!(alternatives::switch(&mut p, 0));
        let saved = crate::project_io::save_project(&p, &dir.path().join("Song")).unwrap();
        std::fs::remove_file(&wav).unwrap();

        let (mut back, warnings) = crate::project_io::open_project(&saved, &waker).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.alternatives.names(), ["Main", "With audio"]);
        assert_eq!((back.alternatives.current(), back.tempo), (0, 100.0));
        assert!(alternatives::switch(&mut back, 1));
        assert_eq!(back.tempo, 80.0);
        let audio = back.tracks.last().unwrap().regions[0]
            .audio
            .as_ref()
            .unwrap();
        assert!(audio.file.path.is_file(), "from inside the project");
        // Saving what was just opened changes nothing.
        assert!(alternatives::switch(&mut back, 0));
        let (first, _) = crate::project_io::open_project(&saved, &waker).unwrap();
        assert_eq!(
            crate::file_commands::content(&back).alternatives.len(),
            crate::file_commands::content(&first).alternatives.len()
        );
    }

    #[test]
    fn the_windows_draw() {
        let (mut p, mut s) = (Project::demo(), UiState::new());
        assert!(alternatives::create(&mut p, "B"));
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        for label in ["Project Alternatives…", "New Alternative…"] {
            crate::menus::apply(label, &mut p, &mut s);
        }
        for _ in 0..3 {
            h.frame(vec![], |ui| show(&ui.ctx().clone(), &mut p, &mut s));
        }
        assert!(s.file_menu.alternatives.list);
    }
}
