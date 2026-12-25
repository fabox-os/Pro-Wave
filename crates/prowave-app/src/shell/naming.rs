//! The small window of the key commands that ask for a name or a number: Go to Page and Insert
//! Score Text of the Score, and the renames and searches that share it.

use gpui::{
    div, AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Styled, Subscription, Window,
};
use prowave_document::i18n::tr;
use prowave_studio::keys::cmds::naming::{self, Naming, What};
use prowave_ui_kit::{dp, Button, CommitBy, DpStyled, TextField, TextFieldEvent};

use super::choices::say;
use super::prompts::cover;
use super::{Look, Shell};

/// The most characters typed, as `naming::apply` takes.
const MOST: usize = 100;

/// The window's field.
pub(super) struct Field {
    field: Entity<TextField>,
    what: What,
    _events: Subscription,
}

/// The window's title and the text of its confirming button.
fn words(what: &What) -> (&'static str, &'static str) {
    match what {
        What::Marker(_) => ("Rename Marker", "Rename"),
        What::Regions(_) => ("Rename Regions", "Rename"),
        What::MarkerNumber => ("Go to Marker Number", "OK"),
        What::FindTrack => ("Search and Select Track", "OK"),
        What::Signature(_) => ("Time Signature", "OK"),
        What::Alternative(_) => ("Rename Track Alternative", "Rename"),
        What::PatternRow(_) => ("Rename Row", "Rename"),
        What::SavePattern(false) => ("Save Pattern", "Save"),
        What::SavePattern(true) => ("Save Pattern Template", "Save"),
        What::ScorePage => ("Go to Page", "OK"),
        What::ScoreText => ("Insert Score Text", "OK"),
        What::AudioGain => ("Change Gain (dB)", "OK"),
        What::AudioFileName => ("Rename", "OK"),
    }
}

fn asked(shell: &Shell) -> Option<&Naming> {
    shell.session.ui.key_commands.memory.naming.as_ref()
}

impl Shell {
    /// Makes the window's field when a command asks for one, and lets go of it after.
    pub(super) fn follow_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = asked(self).cloned() else {
            self.naming = None;
            return;
        };
        if self.naming.as_ref().is_some_and(|f| f.what == naming.what) {
            return;
        }
        let home = self.focus.clone();
        let field = cx.new(|cx| TextField::new("naming", window, cx).limit(MOST).home(home));
        field.update(cx, |field, cx| {
            field.set_text(&naming.text, cx);
            field.select_all(cx);
            field.focus(window, cx);
        });
        let events = cx.subscribe_in(&field, window, |shell, _, event, window, cx| match event {
            TextFieldEvent::Changed(text) => {
                if let Some(naming) = &mut shell.session.ui.key_commands.memory.naming {
                    naming.text = text.to_string();
                }
            }
            // A press on Cancel also ends the edit: only Return and OK take the name.
            TextFieldEvent::Commit {
                by: CommitBy::Enter,
                ..
            } => shell.answer_naming(true, window, cx),
            TextFieldEvent::Cancel => shell.answer_naming(false, window, cx),
            TextFieldEvent::Commit { .. } => {}
        });
        self.naming = Some(Field {
            field,
            what: naming.what,
            _events: events,
        });
        cx.notify();
    }

    /// The field of the window that asks for a name or a number.
    pub fn naming_field(&self) -> Option<&Entity<TextField>> {
        self.naming.as_ref().map(|f| &f.field)
    }

    /// OK or Cancel.
    pub(super) fn answer_naming(&mut self, ok: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.session.ui.key_commands.memory.naming.take() else {
            return;
        };
        self.naming = None;
        window.focus(&self.focus, cx);
        if ok {
            self.with_window_keys(|session| {
                naming::apply(&mut session.project, &mut session.ui, &naming);
            });
        }
        self.acted(window, cx);
    }
}

/// The window, while a command asks.
pub(super) fn overlay(look: &Look, shown: Option<&Field>) -> Option<AnyElement> {
    let naming = look.view().key_commands.memory.naming.as_ref()?;
    let (title, ok) = words(&naming.what);
    let t = look.theme;
    let button = |id: &'static str, text: &str, answer: bool| {
        Button::new(id)
            .text(say(text))
            .width(96.0)
            .on_click(look.on_shell(move |shell, window, cx| {
                shell.answer_naming(answer, window, cx);
            }))
    };
    let sheet = div()
        .debug_selector(|| "naming".to_string())
        .flex()
        .flex_col()
        .gap(dp(10.0))
        .w(dp(360.0))
        .p(dp(16.0))
        .rounded(dp(8.0))
        .bg(t.inspector)
        .border_dp(1.0)
        .border_color(t.split)
        .child(div().text_size(dp(13.0)).child(tr(title).to_string()))
        .children(shown.map(|f| div().child(f.field.clone())))
        .child(
            div()
                .flex()
                .justify_end()
                .gap(dp(8.0))
                .child(button("naming-cancel", "Cancel", false))
                .child(button("naming-ok", ok, true)),
        );
    Some(
        cover(0.5)
            .flex()
            .items_center()
            .justify_center()
            .child(sheet)
            .into_any_element(),
    )
}
