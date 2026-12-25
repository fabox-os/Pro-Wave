//! The GPUI program's run of the macOS menu check (see [`prowave_studio::menu_report`]). The
//! picture of the window is the script's (`screencapture`): GPUI hands none out outside its
//! tests.

use std::path::PathBuf;
use std::time::Duration;

use gpui::{App, Entity, Window};
use prowave_document::i18n::tr;
use prowave_studio::menu_report::appkit::{active_and_visible, menu_bar, pick};
use prowave_studio::menu_report::{listing, missing, picked_is_checked, PICKED, VARIABLE};

use crate::shell::Shell;

/// How long the program is left to settle before the menus are read.
const SETTLE: Duration = Duration::from_secs(3);
/// How long after the click before the program is looked at again.
const FOLLOW: Duration = Duration::from_secs(1);

struct Report {
    file: PathBuf,
    text: String,
    failures: Vec<String>,
}

impl Report {
    fn line(&mut self, line: String) {
        self.text.push_str(&line);
        self.text.push('\n');
        // Written as it goes, so that a run that stops half way shows how far it got.
        if let Err(error) = std::fs::write(&self.file, &self.text) {
            tracing::error!("cannot write the menu report: {error}");
        }
    }

    fn require(&mut self, what: &str, ok: bool) {
        if !ok {
            self.failures.push(what.to_string());
        }
    }

    /// Reads the menus and picks [`PICKED`]. `before` is the program's switch now.
    fn read_and_pick(&mut self, before: bool) {
        let bar = menu_bar();
        let titles: Vec<&str> = bar.iter().map(|n| n.title.as_str()).collect();
        self.line(format!("menu bar: {}", titles.join(" | ")));
        let mut tree = String::new();
        listing(&bar, 1, &mut tree);
        self.line(tree);
        let missing = missing(&bar);
        self.line(format!("missing entries: {missing:?}"));
        self.require("entries are missing from the menu bar", missing.is_empty());
        let (active, visible) = active_and_visible();
        self.line(format!(
            "application active: {active}, main window visible: {visible}"
        ));
        let shown = picked_is_checked(&bar);
        self.line(format!("{}: app {before}, menu check {shown:?}", PICKED.1));
        self.require("the check mark follows the app", shown == Some(before));
        let picked = pick(tr(PICKED.0), tr(PICKED.1));
        self.line(format!("picked {} > {}: {picked}", PICKED.0, PICKED.1));
        self.require("the entry can be picked", picked);
    }

    fn look_again(&mut self, before: bool, now: bool) {
        let shown = picked_is_checked(&menu_bar());
        self.line(format!("after the click: app {now}, menu check {shown:?}"));
        self.require("the app followed the menu", now != before);
        self.require("the check mark followed", shown == Some(now));
        let line = if self.failures.is_empty() {
            "result: ok".to_string()
        } else {
            format!("result: FAILED: {}", self.failures.join("; "))
        };
        self.line(line);
    }
}

/// Runs the check when `PROWAVE_MENU_REPORT` names a file for it.
pub fn start(shell: Entity<Shell>, window: &mut Window, cx: &mut App) {
    let Some(file) = std::env::var_os(VARIABLE).map(PathBuf::from) else {
        return;
    };
    let mut report = Report {
        file,
        text: String::new(),
        failures: Vec::new(),
    };
    report.line("first frame drawn".to_string());
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(SETTLE).await;
            let inspector = |cx: &mut gpui::AsyncWindowContext| {
                cx.update(|window, cx| {
                    shell.update(cx, |shell, cx| {
                        // The Project Chooser is not in the way of what is checked.
                        shell.change(|session| session.ui.chooser = None, window, cx);
                        shell.session().ui.show_inspector
                    })
                })
            };
            // The window may be gone.
            let Ok(before) = inspector(cx) else { return };
            // Outside any update: AppKit calls back into GPUI when an entry is picked.
            report.read_and_pick(before);
            cx.background_executor().timer(FOLLOW).await;
            let Ok(now) = inspector(cx) else { return };
            report.look_again(before, now);
        })
        .detach();
}
