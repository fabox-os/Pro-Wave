//! The Library at the left and the Loop Browser or All Files at the right: the lists they show,
//! worked out after each tick, their search fields, and what keeps them going (a walk of a
//! folder, a folder being listed, a preview being made).

mod drag;
mod files;
mod library;
mod loops;
mod rows;

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, SharedString, Subscription, UniformListScrollHandle, Window,
};
use prowave_studio::file_browser::Tab;
use prowave_studio::file_dialog::FileDialogSpec;
use prowave_studio::library::Dialog;
use prowave_ui_kit::{CommitBy, TextField, TextFieldEvent};

pub(super) use drag::BrowserDrag;
pub(super) use files::files;
pub(super) use library::library;
pub(super) use loops::loops;
pub use loops::Keywords;
pub(super) use rows::{footer, row as pane_row};

use super::files::Answer;
use super::Shell;

/// How often a walk of a folder, a listing or a preview under way is looked at.
const LOOK_AGAIN: Duration = Duration::from_millis(30);

/// The search field of one of the panes.
pub(super) struct Field {
    pub field: Entity<TextField>,
    _events: Subscription,
}

/// What the browsers keep between frames, besides the session's view state.
#[derive(Default)]
pub(super) struct State {
    pub library_search: Option<Field>,
    pub loops_search: Option<Field>,
    pub files_search: Option<Field>,
    /// The name field of the Library's Save… dialog.
    pub name: Option<Field>,
    pub library: library::Lists,
    pub loops: loops::List,
    pub files: files::List,
}

/// Which pane's search.
#[derive(Clone, Copy)]
enum Search {
    Library,
    Loops,
    Files,
}

impl Search {
    fn parts(self) -> (&'static str, &'static str) {
        match self {
            Search::Library => ("library-search", "Search Sounds"),
            Search::Loops => ("loops-search", "Search Loops"),
            Search::Files => ("files-search", "Search"),
        }
    }
}

impl Shell {
    fn search_text(&self, search: Search) -> &str {
        let ui = &self.session.ui;
        match search {
            Search::Library => &ui.library.search,
            Search::Loops => &ui.browser.loops.search,
            Search::Files => &ui.browser.files.search,
        }
    }

    fn search_typed(&mut self, search: Search, text: &str) {
        let ui = &mut self.session.ui;
        let into = match search {
            Search::Library => &mut ui.library.search,
            Search::Loops => &mut ui.browser.loops.search,
            Search::Files => &mut ui.browser.files.search,
        };
        *into = text.to_string();
    }

    fn make_field(&self, search: Search, window: &mut Window, cx: &mut Context<Self>) -> Field {
        let (name, hint) = search.parts();
        let home = self.focus.clone();
        let text = self.search_text(search).to_string();
        let field = cx.new(|cx| {
            let mut field = TextField::new(name, window, cx)
                .bare()
                .placeholder(prowave_document::i18n::tr(hint))
                .limit(200)
                .home(home);
            field.set_text(&text, cx);
            field
        });
        let events = cx.subscribe_in(&field, window, move |shell, _, event, _, cx| {
            if let TextFieldEvent::Changed(text) = event {
                shell.search_typed(search, text);
                shell.refresh_browsers();
                cx.notify();
            }
        });
        Field {
            field,
            _events: events,
        }
    }

    /// The search fields of the panes on show, made when first needed.
    pub(super) fn make_browser_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.session.ui.browser.open;
        if self.session.ui.show_library && self.browse.library_search.is_none() {
            self.browse.library_search = Some(self.make_field(Search::Library, window, cx));
        }
        if open == Some(Tab::Loops) && self.browse.loops_search.is_none() {
            self.browse.loops_search = Some(self.make_field(Search::Loops, window, cx));
        }
        if open == Some(Tab::Files) && self.browse.files_search.is_none() {
            self.browse.files_search = Some(self.make_field(Search::Files, window, cx));
        }
    }

    /// Works out what the panes on show list.
    pub(super) fn refresh_browsers(&mut self) {
        let ui = &mut self.session.ui;
        if ui.show_library {
            self.browse.library.refresh(&mut ui.library);
        }
        match ui.browser.open {
            Some(Tab::Loops) => self.browse.loops.refresh(&ui.browser.loops),
            Some(Tab::Files) => self.browse.files.refresh(&ui.browser.files),
            None => {}
        }
    }

    /// Keeps the panes in step with the view state after a tick, and asks for the next look
    /// while something is still coming.
    pub(super) fn follow_browsers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ui = &mut self.session.ui;
        let mut again = match ui.browser.open {
            Some(Tab::Loops) => ui.browser.loops.collect(),
            Some(Tab::Files) => ui.browser.files.refresh_in_background(|| {}),
            None => false,
        };
        // A preview under way is given to the engine by a later tick.
        again |= ui.browser.preview.job.is_some();
        self.refresh_browsers();
        // What was typed is dropped with the folder it was typed for.
        for (search, field) in [
            (Search::Library, &self.browse.library_search),
            (Search::Loops, &self.browse.loops_search),
            (Search::Files, &self.browse.files_search),
        ] {
            let Some(field) = field.as_ref().map(|f| f.field.clone()) else {
                continue;
            };
            let text = self.search_text(search).to_string();
            if field.read(cx).text() != text {
                field.update(cx, |field, cx| field.set_text(&text, cx));
            }
        }
        if self.session.ui.show_library && std::mem::take(&mut self.session.ui.library.focus_search)
        {
            self.make_browser_fields(window, cx);
            if let Some(field) = self.browse.library_search.as_ref().map(|f| f.field.clone()) {
                // Not before it is drawn, and after the key that asked for it is over.
                cx.defer_in(window, move |_, window, cx| {
                    field.update(cx, |field, cx| field.focus(window, cx));
                });
            }
        }
        self.follow_patch_name(window, cx);
        if again {
            self.schedule(LOOK_AGAIN, window, cx);
        }
    }

    /// The field of the Save… dialog, there while it is, with the name selected to start.
    fn follow_patch_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Save { name, .. }) = &self.session.ui.library.dialog else {
            self.browse.name = None;
            return;
        };
        if self.browse.name.is_some() {
            return;
        }
        let name = name.clone();
        let home = self.focus.clone();
        let field = cx.new(|cx| TextField::new("patch-name", window, cx).home(home));
        field.update(cx, |field, cx| field.set_text(&name, cx));
        let events = cx.subscribe_in(&field, window, |shell, _, event, window, cx| match event {
            TextFieldEvent::Changed(text) => {
                if let Some(Dialog::Save { name, .. }) = &mut shell.session.ui.library.dialog {
                    *name = text.to_string();
                }
            }
            TextFieldEvent::Commit {
                by: CommitBy::Enter,
                ..
            } => shell.answer(Answer::Confirm, window, cx),
            TextFieldEvent::Commit { .. } | TextFieldEvent::Cancel => {}
        });
        self.browse.name = Some(Field {
            field,
            _events: events,
        });
        self.focus_patch_name(window, cx);
    }

    /// Gives the name field of the Save… dialog the keyboard, with all of it selected.
    pub(super) fn focus_patch_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Not before it is drawn, and after the key that asked is done with it.
        cx.defer_in(window, |shell, window, cx| {
            if shell.session.ui.library.dialog.is_none() {
                return;
            }
            if let Some(name) = &shell.browse.name {
                name.field.update(cx, |field, cx| {
                    field.focus(window, cx);
                    field.select_all(cx);
                });
            }
        });
    }

    /// Puts up the file dialog `spec` and does `then` with the path chosen.
    pub(super) fn pick_then(
        &mut self,
        spec: FileDialogSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, PathBuf, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        if self.asking {
            return;
        }
        self.asking = true;
        let answer = (self.pick_file.clone())(spec, window, cx);
        cx.spawn_in(window, async move |shell, cx| {
            let path = answer.await;
            // The window may be gone.
            let _ = shell.update_in(cx, |shell, window, cx| {
                shell.asking = false;
                if let Some(path) = path {
                    then(shell, path, window, cx);
                }
                shell.acted(window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// The paths the Loop Browser shows now, in order (tests).
    pub fn shown_loops(&self) -> Vec<SharedString> {
        let found = &self.session.ui.browser.loops.found;
        self.browse
            .loops
            .shown()
            .iter()
            .filter_map(|&i| found.get(i).map(|e| e.name.clone().into()))
            .collect()
    }

    /// The names All Files shows now, in order (tests).
    pub fn shown_files(&self) -> Vec<SharedString> {
        let entries = &self.session.ui.browser.files.entries;
        self.browse
            .files
            .shown()
            .iter()
            .filter_map(|&i| entries.get(i).map(|e| e.name.clone().into()))
            .collect()
    }

    /// Where the Loop Browser's list is scrolled (tests).
    pub fn loops_list(&self) -> UniformListScrollHandle {
        self.browse.loops.scroll.clone()
    }
}
