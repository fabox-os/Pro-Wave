//! The sheet of File > Project Signature….

use gpui::{Div, ParentElement, Styled};
use prowave_document::i18n::tr;
use prowave_studio::signing::{self, FileStatus};
use prowave_ui_kit::dp;

use super::super::choices::say;
use super::super::dialogs::widgets::{check, line, row};
use super::super::{Look, Shell};
use super::questions::Field;
use super::widgets::{self, button, buttons, frame, heading, warning, weak};

/// What the sheet says of the file and the key, read from disk after a tick rather than as it
/// draws.
pub(super) struct Shown {
    status: FileStatus,
    own: (bool, String),
}

impl Shell {
    pub(super) fn follow_signature(&mut self) {
        let state = &mut self.session.ui.file_menu.signing;
        self.file.signature = state.dialog.is_some().then(|| {
            let store = state.store();
            Shown {
                status: signing::file_status(state, &store),
                own: signing::own_key(&store),
            }
        });
    }
}

pub(super) fn sheet(look: &Look, shown: &Shown, name: Option<&Field>) -> Option<Div> {
    let state = &look.view().file_menu.signing;
    let prefs = state.dialog.as_ref()?;
    let said = |warns: bool, text: &str| {
        if warns {
            warning(look, text.to_string())
        } else {
            gpui::div().child(text.to_string())
        }
    };
    let mut body = frame(look, "project-signature", 520.0)
        .child(heading(tr("Project Signature")))
        .children(shown.status.lines.iter().map(|(w, text)| said(*w, text)));
    if let Some((text, key, under)) = &shown.status.button {
        let (key, under) = (*key, under.clone());
        let trust = button(
            look,
            "signature-trust",
            "",
            true,
            move |shell, window, cx| {
                let state = &mut shell.session.ui.file_menu.signing;
                state.trust(key, under.as_deref());
                shell.acted(window, cx);
            },
        )
        .text(*text);
        body = body.child(line().child(trust));
    }
    let save = check(
        look,
        "signature-every-save",
        say("Sign the project every time it is saved"),
        prefs.sign,
        true,
        |s, on| {
            let state = &mut s.ui.file_menu.signing;
            if let Some(mut prefs) = state.dialog.clone() {
                prefs.sign = on;
                state.save_prefs(&prefs);
                state.dialog = Some(prefs);
            }
        },
    );
    let sign = button(
        look,
        "signature-sign",
        "Sign Saved File",
        state.project.is_some(),
        |shell, window, cx| {
            let state = &mut shell.session.ui.file_menu.signing;
            if let Some(prefs) = state.dialog.clone() {
                state.sign_saved(&prefs.name);
            }
            shell.acted(window, cx);
        },
    );
    let close = button(
        look,
        "signature-close",
        "Close",
        true,
        |shell, window, cx| {
            shell.cancel_file_sheet(window, cx);
        },
    );
    Some(
        body.child(gpui::div().h(dp(1.0)).bg(look.theme.split))
            .child(heading(tr("Your Signature")))
            .child(row("Name").child(widgets::field(name, 280.0)))
            .child(said(shown.own.0, &shown.own.1))
            .child(line().child(save))
            .child(line().child(sign))
            .children(state.error.clone().map(|e| warning(look, e)))
            .child(weak(look, signing::note()))
            .child(buttons().child(close)),
    )
}
