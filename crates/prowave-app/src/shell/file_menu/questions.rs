//! The small questions of the File menu (a name to type, or something about to be thrown away)
//! and the one text field a sheet can have.

use gpui::{div, AppContext, Context, Div, Entity, ParentElement, Styled, Subscription, Window};
use prowave_document::i18n::{tr, trf};
use prowave_studio::alternatives_ui::{self, Ask};
use prowave_studio::file_menu::FileMenu;
use prowave_studio::prompts::Reply;
use prowave_studio::signing::MAX_SIGNER_CHARS;
use prowave_studio::{clean_up, rename_project, templates, ViewState};
use prowave_ui_kit::{dp, CommitBy, TextField, TextFieldEvent};

use super::super::choices::say;
use super::super::{Look, Shell};
use super::widgets::{self, button, buttons, frame, heading};
use super::{current, Sheet};

/// The most characters typed as a name or a title.
const MAX_TEXT: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum Question {
    Template,
    ReplaceTemplate,
    Rename,
    NewAlternative,
    RenameAlternative,
    DeleteAlternative,
    DeleteFiles,
}

pub(super) fn asked(menu: &FileMenu) -> Option<Question> {
    if let Some(w) = &menu.template.window {
        return Some(match w.asking {
            true => Question::ReplaceTemplate,
            false => Question::Template,
        });
    }
    if menu.rename.window.is_some() {
        return Some(Question::Rename);
    }
    if let Some(ask) = &menu.alternatives.ask {
        return Some(match ask {
            Ask::New { .. } => Question::NewAlternative,
            Ask::Rename { .. } => Question::RenameAlternative,
            Ask::Delete { .. } => Question::DeleteAlternative,
        });
    }
    let asking = menu.clean_up.window.as_ref().is_some_and(|w| w.asking);
    asking.then_some(Question::DeleteFiles)
}

impl Question {
    /// Whether it asks for a name.
    fn names(self) -> bool {
        matches!(
            self,
            Question::Template
                | Question::Rename
                | Question::NewAlternative
                | Question::RenameAlternative
        )
    }
}

/// The text field of the sheet on screen.
pub(in crate::shell) struct Field {
    sheet: Sheet,
    pub(super) entity: Entity<TextField>,
    _events: Subscription,
}

/// The text the field of `sheet` edits, if it has one.
fn text_of(sheet: Sheet, s: &mut ViewState) -> Option<&mut String> {
    let menu = &mut s.file_menu;
    match sheet {
        Sheet::Share => menu.share.dialog.as_mut().map(|o| &mut o.title),
        Sheet::TracksInPlace => menu.in_place.dialog.as_mut().map(|o| &mut o.name),
        Sheet::RegionsInPlace => menu.in_regions.dialog.as_mut().map(|o| &mut o.name),
        Sheet::Signature => menu.signing.dialog.as_mut().map(|p| &mut p.name),
        Sheet::Question(Question::Template) => menu.template.window.as_mut().map(|w| &mut w.name),
        Sheet::Question(Question::Rename) => menu.rename.window.as_mut().map(|w| &mut w.name),
        Sheet::Question(Question::NewAlternative | Question::RenameAlternative) => {
            match menu.alternatives.ask.as_mut() {
                Some(Ask::New { name, .. } | Ask::Rename { name, .. }) => Some(name),
                _ => None,
            }
        }
        _ => None,
    }
}

impl Shell {
    /// Makes the field of the sheet on screen, and lets go of it after. A question's name takes
    /// the keyboard at once.
    pub(super) fn follow_sheet_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sheet) = current(&self.session.ui) else {
            self.file.field = None;
            return;
        };
        let Some(text) = text_of(sheet, &mut self.session.ui).cloned() else {
            self.file.field = None;
            return;
        };
        if let Some(field) = self.file.field.as_ref().filter(|f| f.sheet == sheet) {
            let read = field.entity.read(cx);
            if !read.is_editing() && read.text() != text {
                field
                    .entity
                    .update(cx, |field, cx| field.set_text(&text, cx));
            }
            return;
        }
        let limit = match sheet {
            Sheet::Signature => MAX_SIGNER_CHARS,
            _ => MAX_TEXT,
        };
        let home = self.focus.clone();
        let entity = cx.new(|cx| {
            TextField::new("file-sheet-name", window, cx)
                .limit(limit)
                .home(home)
        });
        let named = matches!(sheet, Sheet::Question(q) if q.names());
        entity.update(cx, |field, cx| {
            field.set_text(&text, cx);
            if named {
                field.select_all(cx);
                field.focus(window, cx);
            }
        });
        let events = cx.subscribe_in(&entity, window, move |shell, _, event, window, cx| {
            match event {
                TextFieldEvent::Changed(text) => shell.type_in_sheet(sheet, text, cx),
                TextFieldEvent::Commit { text, by } => {
                    shell.type_in_sheet(sheet, text, cx);
                    // A press on Cancel also ends the edit: only Return takes the name here.
                    if let (Sheet::Question(question), CommitBy::Enter) = (sheet, by) {
                        shell.answer_question(question, true, window, cx);
                    }
                }
                TextFieldEvent::Cancel => {
                    if let Sheet::Question(question) = sheet {
                        shell.answer_question(question, false, window, cx);
                    }
                }
            }
        });
        self.file.field = Some(Field {
            sheet,
            entity,
            _events: events,
        });
        cx.notify();
    }

    fn type_in_sheet(&mut self, sheet: Sheet, typed: &str, cx: &mut Context<Self>) {
        let Some(text) = text_of(sheet, &mut self.session.ui) else {
            return;
        };
        if text == typed {
            return;
        }
        *text = typed.to_string();
        // The signature's name is kept as it is typed.
        if sheet == Sheet::Signature {
            let state = &mut self.session.ui.file_menu.signing;
            if let Some(prefs) = state.dialog.clone() {
                state.save_prefs(&prefs);
            }
        }
        cx.notify();
    }

    /// The confirming button of a question, or its Cancel.
    pub(super) fn answer_question(
        &mut self,
        question: Question,
        ok: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reply = if ok { Reply::Ok } else { Reply::Cancel };
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        match question {
            Question::Template | Question::ReplaceTemplate => templates::answer(p, s, reply),
            Question::Rename => rename_project::answer(s, reply),
            Question::NewAlternative
            | Question::RenameAlternative
            | Question::DeleteAlternative => alternatives_ui::answer(p, s, reply),
            Question::DeleteFiles => clean_up::answer(p, s, reply),
        }
        // A name that was refused, or the question before this one, stays.
        self.file.field = None;
        window.focus(&self.focus, cx);
        self.acted(window, cx);
    }
}

/// What a question says: its heading, what it asks and the confirming button.
struct Words {
    title: String,
    detail: Vec<String>,
    error: Option<String>,
    ok: &'static str,
}

fn words(look: &Look, question: Question) -> Words {
    let menu = &look.view().file_menu;
    let name_words = |title: &str, ok: &'static str, error: Option<String>| Words {
        title: tr(title).to_string(),
        detail: Vec::new(),
        error,
        ok,
    };
    // A question has the program's name over it, as the "save changes?" one does.
    let confirm = |question: String, detail: &str, ok: &'static str| Words {
        title: "Pro Wave".into(),
        detail: vec![question, tr(detail).to_string()],
        error: None,
        ok,
    };
    match question {
        Question::Template => {
            let error = menu.template.window.as_ref().and_then(|w| w.error);
            name_words("Save as Template", "Save", error.map(Into::into))
        }
        Question::ReplaceTemplate => {
            let name = menu.template.window.as_ref().map(|w| w.name.trim());
            confirm(
                trf("Replace the template \"{}\"?", &[&name.unwrap_or_default()]),
                "The one saved before is lost.",
                "Replace",
            )
        }
        Question::Rename => {
            let error = menu.rename.window.as_ref().and_then(|w| w.error.clone());
            name_words("Rename Project", "Rename", error)
        }
        Question::NewAlternative | Question::RenameAlternative => {
            let error = match &menu.alternatives.ask {
                Some(Ask::New { error, .. } | Ask::Rename { error, .. }) => error.clone(),
                _ => None,
            };
            match question {
                Question::NewAlternative => name_words("New Alternative", "Done", error),
                _ => name_words("Rename Alternative", "Rename", error),
            }
        }
        Question::DeleteAlternative => {
            let name = match &menu.alternatives.ask {
                Some(Ask::Delete { name, .. }) => name.clone(),
                _ => String::new(),
            };
            confirm(
                trf("Delete the alternative \"{}\"?", &[&name]),
                "This cannot be undone.",
                "Delete",
            )
        }
        Question::DeleteFiles => {
            let count = menu
                .clean_up
                .window
                .as_ref()
                .map_or(0, |w| w.files.iter().filter(|f| f.delete).count());
            confirm(
                trf("Delete {} files?", &[&count]),
                "This cannot be undone, and the undo history is cleared.",
                "Delete",
            )
        }
    }
}

pub(super) fn sheet(look: &Look, question: Question, name: Option<&Field>) -> Div {
    let words = words(look, question);
    let answer = |id: &'static str, text: &str, ok: bool| {
        button(look, id, text, true, move |shell, window, cx| {
            shell.answer_question(question, ok, window, cx);
        })
    };
    let width = if question.names() { 360.0 } else { 380.0 };
    let mut body = frame(look, "file-question", width).child(heading(words.title));
    if question.names() {
        body = body
            .child(say("Name"))
            .child(widgets::field(name, width - 34.0));
    }
    body.children(words.detail.into_iter().map(|line| div().child(line)))
        .children(
            words
                .error
                .map(|e| div().text_color(look.theme.record).child(e)),
        )
        .child(
            buttons()
                .gap(dp(8.0))
                .child(answer("question-cancel", "Cancel", false))
                .child(answer("question-ok", words.ok, true)),
        )
}
