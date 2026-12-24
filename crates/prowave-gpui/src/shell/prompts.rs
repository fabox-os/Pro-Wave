//! The questions the window stops for: save the changes, revert to the saved file, recover what
//! an earlier run left, a name for a patch, and whether to delete one. Nothing behind a
//! question can be used until it is answered.

use gpui::{
    div, hsla, AnyElement, Context, Div, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Styled,
};
use prowave_document::i18n::{tr, trf};
use prowave_studio::file_dialog::{recover_prompt, revert_prompt, save_prompt};
use prowave_studio::library::Dialog;
use prowave_studio::prompts::name_help;
use prowave_studio::tidemark;
use prowave_ui_kit::{dp, Button, DpStyled};

use super::browse::Field;
use super::choices::say;
use super::files::Answer;
use super::{Look, Shell};

/// A button of a question: its id, its text and the answer it gives.
type Reply = (&'static str, &'static str, Answer);

/// What is asked, and the answers in the order of their buttons.
fn question(look: &Look) -> Option<([String; 2], Vec<Reply>)> {
    let ui = look.view();
    match &ui.library.dialog {
        Some(Dialog::Save { error, .. }) => {
            let help = if *error { name_help() } else { tr("Name") };
            return Some((
                [tr("Save Patch").to_string(), help.to_string()],
                vec![
                    ("prompt-cancel", "Cancel", Answer::Cancel),
                    ("prompt-save", "Save", Answer::Confirm),
                ],
            ));
        }
        Some(Dialog::Delete(patch)) => {
            return Some((
                [
                    trf("Delete the patch “{}”?", &[&patch.name]),
                    tr("This cannot be undone.").to_string(),
                ],
                vec![
                    ("prompt-cancel", "Cancel", Answer::Cancel),
                    ("prompt-delete", "Delete", Answer::Confirm),
                ],
            ));
        }
        None => {}
    }
    if ui.ask_save.is_some() {
        return Some((
            save_prompt(look.project()),
            vec![
                ("prompt-dont-save", "Don't Save", Answer::DontSave),
                ("prompt-cancel", "Cancel", Answer::Cancel),
                ("prompt-save", "Save", Answer::Save),
            ],
        ));
    }
    if ui.ask_revert {
        return Some((
            revert_prompt(look.project()),
            vec![
                ("prompt-cancel", "Cancel", Answer::Cancel),
                ("prompt-revert", "Revert", Answer::Revert),
            ],
        ));
    }
    let offer = look.session.tidemark.offers.first()?;
    Some((
        recover_prompt(&offer.name, &tidemark::time_text(offer.written)),
        vec![
            ("prompt-discard", "Discard", Answer::Discard),
            ("prompt-recover", "Recover", Answer::Recover),
        ],
    ))
}

/// A sheet over the whole window that takes every press.
pub(super) fn cover(dim: f32) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .bg(hsla(0.0, 0.0, 0.0, dim))
}

/// The question on screen, or, while a file dialog is up, a cover that keeps the window still.
pub(super) fn overlay(
    look: &Look,
    focus: &FocusHandle,
    asking: bool,
    name: Option<&Field>,
) -> Option<AnyElement> {
    if asking {
        let cover = cover(0.2).debug_selector(|| "file-dialog-cover".to_string());
        return Some(cover.into_any_element());
    }
    let ([title, detail], answers) = question(look)?;
    let t = look.theme;
    let buttons = answers.into_iter().map(|(id, text, answer)| {
        let click = look.on_shell(move |shell: &mut Shell, window, cx: &mut Context<Shell>| {
            shell.answer(answer, window, cx);
        });
        Button::new(id).text(say(text)).width(96.0).on_click(click)
    });
    let sheet = div()
        .debug_selector(|| "prompt".to_string())
        .track_focus(focus)
        .flex()
        .flex_col()
        .gap(dp(10.0))
        .w(dp(440.0))
        .p(dp(16.0))
        .rounded(dp(8.0))
        .bg(t.inspector)
        .border_dp(1.0)
        .border_color(t.split)
        .child(div().text_size(dp(13.0)).child(title))
        .child(div().text_color(t.text_dim).child(detail))
        .children(name.map(|f| div().child(f.field.clone())))
        .child(div().flex().justify_end().gap(dp(8.0)).children(buttons));
    Some(
        cover(0.5)
            .flex()
            .items_center()
            .justify_center()
            .child(sheet)
            .into_any_element(),
    )
}
