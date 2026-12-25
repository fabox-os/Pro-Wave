//! File > New… / Open… / Open Recent / Save / Save As… / Save A Copy As… / Revert to Saved:
//! native dialogs (rfd), key commands and the "save changes?" and "revert?" prompts.

pub use prowave_document::project_io::{content, content_with_media};
pub use reveal::{open_external, reveal};
pub mod reveal;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use crate::start_screen::Template;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileCmd {
    New,
    /// Closes the project and leaves a new, empty one.
    Close,
    Open,
    Save,
    SaveAs,
    /// Writes the project to another file, which does not become the current one.
    SaveCopy,
    /// Reloads the project from its file, after asking.
    Revert,
    /// Opens `ViewState::recent_pick` (File > Open Recent).
    OpenRecent,
    /// Starts a new project from a template (Project Chooser).
    NewFrom(Template),
    /// Starts a new project from the saved template in `ViewState::recent_pick`.
    NewFromSaved,
    /// Renames the project (Project Management > Rename Project…, see `rename_project`).
    Rename,
    /// Closes the window, after the "save changes?" question (see `tidemark`).
    Quit,
}

impl FileCmd {
    /// Logic's key commands: Cmd+N, Cmd+O, Cmd+S, Shift+Cmd+S (Ctrl on Windows/Linux). The
    /// other commands are menu-only.
    pub fn shortcut(self) -> Option<Shortcut> {
        let (modifiers, key) = match self {
            FileCmd::New => (Modifiers::COMMAND, Key::N),
            FileCmd::Open => (Modifiers::COMMAND, Key::O),
            FileCmd::Save => (Modifiers::COMMAND, Key::S),
            FileCmd::SaveAs => (Modifiers::COMMAND | Modifiers::SHIFT, Key::S),
            FileCmd::Close
            | FileCmd::SaveCopy
            | FileCmd::Revert
            | FileCmd::OpenRecent
            | FileCmd::NewFrom(_)
            | FileCmd::NewFromSaved
            | FileCmd::Rename
            | FileCmd::Quit => return None,
        };
        Some(Shortcut::new(modifiers, key))
    }

    /// The File menu entry that runs this command.
    pub fn from_menu(label: &str) -> Option<Self> {
        match label {
            "New…" => Some(FileCmd::New),
            "Close Project" => Some(FileCmd::Close),
            "Open…" => Some(FileCmd::Open),
            "Save" => Some(FileCmd::Save),
            "Save As…" => Some(FileCmd::SaveAs),
            "Save A Copy As…" => Some(FileCmd::SaveCopy),
            "Revert to Saved" => Some(FileCmd::Revert),
            _ => None,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
