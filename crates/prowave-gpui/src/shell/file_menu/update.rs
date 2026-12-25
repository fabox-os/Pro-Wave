//! Help > Check for Updates…: the window of what the updater found, and following it. The
//! check and the install are [`prowave_studio::updater`]'s.

use std::time::Duration;

use gpui::{div, ClipboardItem, Context, Div, ParentElement, Stateful, Styled, Window};
use prowave_document::i18n::{tr, trf};
use prowave_studio::updater::{clean_notes, progress_text, Release, Stage, Updater};
use prowave_ui_kit::dp;

use super::super::choices::say;
use super::super::{Look, Shell};
use super::widgets::{bar, button, heading, warning};

/// How often a check or a download is looked at.
const LOOK: Duration = Duration::from_millis(200);

pub(in crate::shell) struct Updates {
    updater: Updater,
    /// The window was asked for: tells its closing from there being nothing to show.
    up: bool,
}

impl Default for Updates {
    /// Announces a newer release and replaces nothing, until [`Shell::start_updates`].
    fn default() -> Self {
        Self {
            updater: Updater::new(env!("CARGO_PKG_VERSION"), false),
            up: false,
        }
    }
}

impl Shell {
    /// Looks for updates as the program starts. `installs`: whether this program is one a
    /// release file can replace.
    pub fn start_updates(&mut self, installs: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.file.updater.updater = Updater::new(env!("CARGO_PKG_VERSION"), installs);
        self.file.updater.updater.check_at_startup();
        self.acted(window, cx);
    }

    /// Help > Check for Updates….
    pub(in crate::shell) fn check_for_updates(&mut self) {
        self.file.updater.updater.start_check(true);
    }

    /// Moves the check or the download on, and keeps the window up while there is something to
    /// say.
    pub(super) fn follow_updater(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let updates = &mut self.file.updater;
        let ui = &mut self.session.ui;
        // Closing the window is "Later".
        if updates.up && !ui.show_update {
            updates.updater.dismiss();
        }
        updates.updater.poll();
        ui.show_update = updates.updater.shown();
        updates.up = ui.show_update;
        if updates.updater.busy() {
            self.schedule(LOOK, window, cx);
        }
    }

    /// Close and update: the helper waits for this program to close. The window only offers it
    /// with nothing left to save.
    fn close_and_update(&mut self, cx: &mut Context<Self>) {
        if self.session.has_unsaved_changes() || !self.file.updater.updater.launch() {
            cx.notify();
            return;
        }
        // As File > Quit ends the run, from whichever window this was asked in.
        self.session.tidemark.quit_confirmed = true;
        if self.session.close_requested() {
            self.shut_down();
            cx.quit();
        }
    }
}

/// A button of the window that changes what the updater does.
fn act(
    look: &Look,
    id: &'static str,
    text: &str,
    enabled: bool,
    run: impl Fn(&mut Updater) + 'static,
) -> prowave_ui_kit::Button {
    button(look, id, text, enabled, move |shell, window, cx| {
        run(&mut shell.file.updater.updater);
        shell.acted(window, cx);
    })
}

fn download_page(release: &Release) -> prowave_ui_kit::Button {
    let page = release.page.clone();
    prowave_ui_kit::Button::new("update-page")
        .text(say("Download page"))
        .min_width(90.0)
        .on_click(move |_, cx| cx.open_url(&page))
}

fn choices() -> Div {
    div().flex().flex_wrap().gap(dp(8.0)).pt(dp(6.0))
}

pub(super) fn content(look: &Look, state: &Updates, body: Stateful<Div>) -> Stateful<Div> {
    let updater = &state.updater;
    let current = updater.version();
    let close = |look: &Look| act(look, "update-close", "Close", true, Updater::dismiss);
    match updater.stage() {
        Stage::Available(release) => {
            let install = release.asset.as_ref().map(|_| {
                let release = release.clone();
                act(look, "update-install", "Install update", true, move |u| {
                    u.start_install(release.clone())
                })
            });
            let version = release.version.clone();
            body.child(heading(trf(
                "Pro Wave {} is available",
                &[&release.version],
            )))
            .child(trf("You have {}.", &[&current]))
            .child(div().flex_shrink_0().child(clean_notes(&release.notes)))
            .child(
                choices()
                    .children(install)
                    .child(download_page(release))
                    .child(act(look, "update-later", "Later", true, Updater::dismiss))
                    .child(act(
                        look,
                        "update-skip",
                        "Skip this version",
                        true,
                        move |u| u.skip(&version),
                    )),
            )
        }
        Stage::Installing(_, progress, _) => {
            let (text, fraction) = progress_text(progress);
            body.child(text).child(bar(look, fraction))
        }
        Stage::Ready(release, _) => {
            let unsaved = look.session.has_unsaved_changes();
            let restart = button(
                look,
                "update-restart",
                "Close and update",
                !unsaved,
                |shell, _, cx| shell.close_and_update(cx),
            );
            body.child(heading(trf(
                "Pro Wave {} is ready to install",
                &[&release.version],
            )))
            .child(say("Pro Wave will close, update and open again."))
            .children(unsaved.then(|| warning(look, tr("Save your project before updating"))))
            .child(choices().child(restart).child(act(
                look,
                "update-later",
                "Later",
                true,
                Updater::dismiss,
            )))
        }
        Stage::Saved(release, path, command) => {
            let copied = command.clone();
            let copy = button(
                look,
                "update-copy",
                "Copy command",
                true,
                move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                },
            );
            body.child(trf(
                "Pro Wave {} was downloaded and checked: {}",
                &[&release.version, &path.display()],
            ))
            .child(say("To install it, run this in a terminal:"))
            .child(
                div()
                    .flex_shrink_0()
                    .p(dp(6.0))
                    .bg(look.theme.field)
                    .child(command.clone()),
            )
            .child(choices().child(copy).child(close(look)))
        }
        Stage::UpToDate => body
            .child(trf("Pro Wave is up to date ({}).", &[&current]))
            .child(choices().child(close(look))),
        Stage::Failed(e) => body
            .child(trf("The update did not work: {}", &[e]))
            .child(choices().child(close(look))),
        Stage::Idle | Stage::Checking(_) => body,
    }
}
