//! The panes right of the Tracks area: their frame, and the Note Pad over the project's notes.
//! Its field is made when first shown and kept, so that it keeps its scroll and cursor.

use gpui::{div, AppContext, Context, Div, Entity, ParentElement, Styled, Subscription, Window};
use prowave_document::project_io::MAX_NOTES;
use prowave_ui_kit::{dp, DpStyled, TextField, TextFieldEvent};

use super::choices::say;
use super::{Look, Shell};

/// Widths of the two panes, as in the egui app.
pub(super) const LISTS_W: f32 = 330.0;
pub(super) const NOTES_W: f32 = 260.0;

/// The Note Pad's field.
pub(super) struct Notes {
    pub field: Entity<TextField>,
    _events: Subscription,
}

impl Shell {
    pub(super) fn make_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.notes.is_some() {
            return;
        }
        let home = self.focus.clone();
        let text = self.session.project.notes.clone();
        let field = cx.new(|cx| {
            let mut field = TextField::new("notes", window, cx)
                .multiline()
                .limit(MAX_NOTES)
                .home(home);
            field.set_text(&text, cx);
            field
        });
        let events = cx.subscribe_in(&field, window, |shell, _, event, window, cx| {
            if let TextFieldEvent::Changed(text) = event {
                shell.session.project.notes = text.to_string();
                // A burst of typing is one undo step.
                shell.settle(window, cx);
            }
        });
        self.notes = Some(Notes {
            field,
            _events: events,
        });
    }

    /// Puts the project's notes into the field when they changed under it: another project, or
    /// Undo.
    pub(super) fn follow_notes(&mut self, cx: &mut Context<Self>) {
        let Some(notes) = &self.notes else {
            return;
        };
        let text = &self.session.project.notes;
        if notes.field.read(cx).text() != text.as_str() {
            notes.field.update(cx, |field, cx| field.set_text(text, cx));
        }
    }

    /// The Note Pad's field, once shown.
    pub fn notes_field(&self) -> Option<&Entity<TextField>> {
        self.notes.as_ref().map(|notes| &notes.field)
    }
}

/// The frame of a right pane, `width` points wide.
pub(super) fn pane(look: &Look, width: f32) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .min_h_0()
        .w(dp(width))
        .bg(look.theme.inspector)
        .border_l_dp(1.0)
        .border_color(look.theme.split)
}

pub(super) fn notes(look: &Look, notes: &Notes) -> Div {
    pane(look, NOTES_W)
        .child(div().flex_shrink_0().p(dp(8.0)).child(say("Notes")))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .px(dp(6.0))
                .pb(dp(6.0))
                .child(notes.field.clone()),
        )
}
