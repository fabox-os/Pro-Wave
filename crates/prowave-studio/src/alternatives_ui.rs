//! File > Alternatives (New, Rename, Delete), the list at the foot of that submenu and File >
//! Project Alternatives…, the window that lists them. See `alternatives` for what they are.
use crate::alternatives;
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::prompts::{self, Reply};
use crate::undo::UndoCmd;
use crate::ViewState;

const LABELS: &[&str] = &[
    "New Alternative…",
    "Rename Alternative…",
    "Delete Alternative",
    "Project Alternatives…",
];

#[derive(Default)]
pub struct State {
    /// The Project Alternatives window.
    pub list: bool,
    pub ask: Option<Ask>,
}

pub enum Ask {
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
    pub fn list_open(&self) -> bool {
        self.list
    }

    pub fn close_list(&mut self) {
        self.list = false;
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.list || self.ask.is_some()
    }
}

/// Whether another alternative can take over: not while something records into or renders the
/// one on screen.
pub fn can_switch(p: &Project, s: &ViewState) -> bool {
    !p.recording && !s.file_menu.rendering()
}

/// After another alternative was put on screen: forget what indexes into the one before, and its
/// undo steps (each alternative has its own editing).
pub fn shown(s: &mut ViewState, p: &Project) {
    let windows = std::mem::take(&mut s.file_menu);
    s.reset_views();
    s.file_menu = windows;
    s.undo_cmd = Some(UndoCmd::Clear);
    let names = p.alternatives.names();
    if let Some(name) = names.get(p.alternatives.current()) {
        s.status = Some(trf("alternative: {}", &[name]));
    }
}

/// Puts alternative `to` on screen (a line of the Alternatives submenu or of the window).
pub fn show_alternative(p: &mut Project, s: &mut ViewState, to: usize) {
    if can_switch(p, s) && alternatives::switch(p, to) {
        shown(s, p);
    }
}

fn enabled(label: &str, p: &Project, s: &ViewState) -> bool {
    match label {
        // The main alternative cannot be deleted, and nothing changes under a render.
        "New Alternative…" => can_switch(p, s),
        "Delete Alternative" => p.alternatives.current() > 0 && can_switch(p, s),
        "Rename Alternative…" => p.alternatives.len() > 1,
        _ => true,
    }
}

pub fn ask_delete(p: &Project, at: usize) -> Option<Ask> {
    let name = p.alternatives.names().get(at)?.clone();
    Some(Ask::Delete { at, name })
}

pub fn ask_rename(p: &Project, at: usize) -> Option<Ask> {
    let name = p.alternatives.names().get(at)?.clone();
    Some(Ask::Rename {
        at,
        name,
        error: None,
    })
}

pub fn ask_new(p: &Project) -> Ask {
    Ask::New {
        name: alternatives::free_name(p),
        error: None,
    }
}

fn apply(label: &str, p: &mut Project, s: &mut ViewState) {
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
pub fn answer(p: &mut Project, s: &mut ViewState, reply: Reply) {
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

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply,
    window: Some(WindowId::Alternatives),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
