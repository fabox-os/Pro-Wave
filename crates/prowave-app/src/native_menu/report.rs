//! The macOS menu bar, checked from inside the running app: with `PROWAVE_MENU_REPORT=<file>`
//! the app reads back the menus AppKit holds, compares them with the menu lists, picks one
//! entry as a click would, sees that the app followed, saves a picture of its window beside
//! the file and writes what it found there. CI runs this on the built `Pro Wave.app`; the last
//! line is `result: ok` or `result: FAILED: …`.

#[cfg(target_os = "macos")]
pub(super) use running::Report;

#[cfg(target_os = "macos")]
mod running {
    use crate::bench::{save_png, ShotOutcome};
    use crate::i18n::tr;
    use crate::UiState;
    use prowave_studio::menu_report::appkit::{active_and_visible, menu_bar, pick};
    use prowave_studio::menu_report::{listing, missing, picked_is_checked, PICKED, VARIABLE};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    /// Frames before the menus are read (the app has settled).
    const READ_AT: u32 = 90;
    /// Frames after the click before the app is looked at again.
    const LOOK_AT: u32 = READ_AT + 10;
    const GIVE_UP_AT: u32 = LOOK_AT + 600;

    pub(in super::super) struct Report {
        file: PathBuf,
        frame: u32,
        text: String,
        failures: Vec<String>,
        /// The app's switch before the click.
        before: bool,
        picture: Arc<Mutex<Option<ShotOutcome>>>,
        done: bool,
    }

    impl Report {
        pub(in super::super) fn from_env() -> Option<Report> {
            let file = PathBuf::from(std::env::var_os(VARIABLE)?);
            Some(Report {
                file,
                frame: 0,
                text: String::new(),
                failures: Vec::new(),
                before: false,
                picture: Default::default(),
                done: false,
            })
        }

        fn line(&mut self, line: String) {
            self.text.push_str(&line);
            self.text.push('\n');
            // Written as it goes, so that a run that stops half way shows how far it got.
            if let Err(e) = std::fs::write(&self.file, &self.text) {
                tracing::error!("cannot write the menu report: {e}");
            }
        }

        fn require(&mut self, what: &str, ok: bool) {
            if !ok {
                self.failures.push(what.to_string());
            }
        }

        fn read_the_menus(&mut self, s: &UiState) {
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
            self.before = s.show_inspector;
            let shown = picked_is_checked(&bar);
            self.line(format!(
                "{}: app {}, menu check {shown:?}",
                PICKED.1, self.before
            ));
            self.require("the check mark follows the app", shown == Some(self.before));
            let picked = pick(tr(PICKED.0), tr(PICKED.1));
            self.line(format!("picked {} > {}: {picked}", PICKED.0, PICKED.1));
            self.require("the entry can be picked", picked);
        }

        fn look_again(&mut self, ctx: &egui::Context, s: &UiState) {
            let now = s.show_inspector;
            let shown = picked_is_checked(&menu_bar());
            self.line(format!("after the click: app {now}, menu check {shown:?}"));
            self.require("the app followed the menu", now != self.before);
            self.require("the check mark followed", shown == Some(now));
            let file = self.file.with_extension("png");
            let outcome = self.picture.clone();
            ctx.request_screenshot(move |image| {
                if let Ok(mut slot) = outcome.lock() {
                    *slot = Some(save_png(&file, &image));
                }
            });
        }

        fn finish(&mut self) {
            let line = if self.failures.is_empty() {
                "result: ok".to_string()
            } else {
                format!("result: FAILED: {}", self.failures.join("; "))
            };
            self.line(line);
            self.done = true;
        }

        /// Call once per frame, after the menus' own update.
        pub(in super::super) fn frame(&mut self, ctx: &egui::Context, s: &mut UiState) {
            if self.done {
                return;
            }
            ctx.request_repaint();
            self.frame += 1;
            match self.frame {
                1 => {
                    s.chooser = None;
                    self.line("first frame drawn".to_string());
                }
                READ_AT => self.read_the_menus(s),
                LOOK_AT => self.look_again(ctx, s),
                _ => {}
            }
            let picture = self.picture.lock().ok().and_then(|mut slot| slot.take());
            if let Some(outcome) = picture {
                self.line(format!("picture of the window: {outcome:?}"));
                self.require("a picture of the window", outcome == ShotOutcome::Saved);
                self.finish();
            } else if self.frame >= GIVE_UP_AT {
                self.require("the window handed out a picture", false);
                self.finish();
            }
        }
    }
}
