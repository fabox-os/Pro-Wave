//! The sheets of Project Management: Consolidate and Delete Unused Files.

use gpui::{
    div, Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    Window,
};
use prowave_document::i18n::tr;
use prowave_studio::{clean_up, consolidate};
use prowave_ui_kit::dp;

use super::super::choices::say;
use super::super::dialogs::widgets::{check, line};
use super::super::{Look, Shell};
use super::widgets::{button, buttons, cancel, frame, heading};

pub(super) fn consolidate_sheet(look: &Look) -> Option<Div> {
    let wanted = look.view().file_menu.consolidate.choice?;
    // The audio files are always copied.
    let audio = check(
        look,
        "consolidate-audio",
        say("Audio files"),
        true,
        false,
        |_, _| {},
    );
    let kinds = consolidate::KINDS
        .into_iter()
        .zip(wanted)
        .enumerate()
        .map(|(i, (kind, on))| {
            line().child(check(
                look,
                format!("consolidate-{i}"),
                consolidate::kind_name(kind).into(),
                on,
                true,
                move |s, on| {
                    if let Some(wanted) = &mut s.ui.file_menu.consolidate.choice {
                        wanted[i] = on;
                    }
                },
            ))
        });
    let go = button(
        look,
        "consolidate-go",
        "Consolidate",
        true,
        Shell::consolidate,
    );
    Some(
        frame(look, "consolidate", 460.0)
            .child(heading(tr("Consolidate")))
            .child(say("Copy these files into the project:"))
            .child(line().child(audio))
            .children(kinds)
            .child(
                buttons()
                    .child(cancel(look, "consolidate-cancel"))
                    .child(go),
            ),
    )
}

pub(super) fn clean_up_sheet(look: &Look) -> Option<Div> {
    let list = look.view().file_menu.clean_up.window.as_ref()?;
    let count = list.files.iter().filter(|f| f.delete).count();
    let files = list.files.iter().enumerate().map(|(i, f)| {
        let name = f.path.strip_prefix(&list.root).unwrap_or(&f.path);
        let text = format!("{}  ({})", name.display(), clean_up::size_text(f.bytes));
        line().child(check(
            look,
            format!("unused-{i}"),
            text.into(),
            f.delete,
            true,
            move |s, on| {
                let window = s.ui.file_menu.clean_up.window.as_mut();
                if let Some(file) = window.and_then(|w| w.files.get_mut(i)) {
                    file.delete = on;
                }
            },
        ))
    });
    let go = button(
        look,
        "clean-up-go",
        "Delete…",
        count > 0,
        |shell, window, cx| {
            if let Some(list) = &mut shell.session.ui.file_menu.clean_up.window {
                list.asking = true;
            }
            shell.acted(window, cx);
        },
    );
    Some(
        frame(look, "clean-up", 560.0)
            .child(heading(tr("Delete Unused Files")))
            .child(say("These files are not used by the project:"))
            .child(
                div()
                    .id("clean-up-list")
                    .flex()
                    .flex_col()
                    .max_h(dp(260.0))
                    .overflow_y_scroll()
                    .children(files),
            )
            .child(buttons().child(cancel(look, "clean-up-cancel")).child(go)),
    )
}

impl Shell {
    fn consolidate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        if let Some(wanted) = s.file_menu.consolidate.choice.take() {
            consolidate::start(p, s, wanted);
        }
        self.close_file_sheet(window, cx);
    }
}
