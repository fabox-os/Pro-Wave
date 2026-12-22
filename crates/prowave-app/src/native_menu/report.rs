//! The macOS menu bar, checked from inside the running app: with `PROWAVE_MENU_REPORT=<file>`
//! the app reads back the menus AppKit holds, compares them with the menu lists, picks one
//! entry as a click would, sees that the app followed, saves a picture of its window beside
//! the file and writes what it found there. CI runs this on the built `Pro Wave.app`; the last
//! line is `result: ok` or `result: FAILED: …`.

use crate::i18n::tr;
use crate::menus;

/// One menu item as AppKit holds it.
#[derive(Debug, Default, Clone)]
pub(super) struct Node {
    pub(super) title: String,
    pub(super) checked: bool,
    pub(super) enabled: bool,
    pub(super) children: Vec<Node>,
}

fn find<'a>(nodes: &'a [Node], title: &str) -> Option<&'a Node> {
    nodes.iter().find(|n| n.title == title)
}

fn expect(shown: &[Node], labels: &[&str], at: &str, missing: &mut Vec<String>) {
    for &label in labels {
        if label == "-" || super::kind(label) == super::Kind::Skip {
            continue;
        }
        let Some(node) = find(shown, tr(label)) else {
            missing.push(format!("{at} > {label}"));
            continue;
        };
        if let Some(children) = menus::submenu(label) {
            expect(
                &node.children,
                children,
                &format!("{at} > {label}"),
                missing,
            );
        }
    }
}

/// The entries of the menu lists that are not in the menu bar `shown`.
pub(super) fn missing(shown: &[Node]) -> Vec<String> {
    let mut missing = Vec::new();
    for (title, labels) in menus::MENUS {
        match find(shown, tr(title)) {
            Some(menu) => expect(&menu.children, labels, title, &mut missing),
            None => missing.push(title.to_string()),
        }
    }
    missing
}

/// The menu bar as indented text, `[x]` before a checked item and `(off)` after a greyed one.
pub(super) fn listing(nodes: &[Node], depth: usize, out: &mut String) {
    for node in nodes {
        let title = if node.title.is_empty() {
            "--"
        } else {
            &node.title
        };
        let checked = if node.checked { "[x] " } else { "" };
        let off = if node.enabled || node.title.is_empty() {
            ""
        } else {
            " (off)"
        };
        out.push_str(&format!("{}{checked}{title}{off}\n", "  ".repeat(depth)));
        listing(&node.children, depth + 1, out);
    }
}

#[cfg(target_os = "macos")]
pub(super) use running::Report;

#[cfg(target_os = "macos")]
mod running {
    use super::{find, listing, missing, Node};
    use crate::bench::{save_png, ShotOutcome};
    use crate::i18n::tr;
    use crate::UiState;
    use std::ffi::{c_char, c_void, CStr};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    const VARIABLE: &str = "PROWAVE_MENU_REPORT";
    /// Frames before the menus are read (the app has settled).
    const READ_AT: u32 = 90;
    /// Frames after the click before the app is looked at again.
    const LOOK_AT: u32 = READ_AT + 10;
    const GIVE_UP_AT: u32 = LOOK_AT + 600;
    /// The entry picked: a plain switch of the app's, in the View menu.
    const PICKED: (&str, &str) = ("View", "Show Inspector");

    type Id = *mut c_void;

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }

    /// `objc_msgSend` as a method of the type given.
    ///
    /// # Safety
    /// `F` is an `unsafe extern "C" fn(Id, *const c_void, ...)` matching the method called.
    unsafe fn method<F: Copy>() -> F {
        let send = objc_msgSend as unsafe extern "C" fn();
        // SAFETY: a function pointer read as the type of the method it will reach.
        unsafe { std::mem::transmute_copy(&send) }
    }

    /// Sends a message without arguments that returns `R`.
    ///
    /// # Safety
    /// `object` is null or a live object whose `selector` takes nothing and returns `R`.
    unsafe fn get<R>(object: Id, selector: &CStr) -> R {
        // SAFETY: the caller's contract. A message to nil returns zero.
        unsafe {
            let f: unsafe extern "C" fn(Id, *const c_void) -> R = method();
            f(object, sel_registerName(selector.as_ptr()))
        }
    }

    /// # Safety
    /// As [`get`], for a method that takes one `NSInteger`.
    unsafe fn get_at<R>(object: Id, selector: &CStr, at: isize) -> R {
        // SAFETY: the caller's contract.
        unsafe {
            let f: unsafe extern "C" fn(Id, *const c_void, isize) -> R = method();
            f(object, sel_registerName(selector.as_ptr()), at)
        }
    }

    /// # Safety
    /// `string` is null or an `NSString`.
    unsafe fn text(string: Id) -> String {
        // SAFETY: `UTF8String` returns a NUL-terminated string that lives as long as the
        // autorelease pool, which outlives this copy.
        unsafe {
            let chars: *const c_char = get(string, c"UTF8String");
            if chars.is_null() {
                String::new()
            } else {
                CStr::from_ptr(chars).to_string_lossy().into_owned()
            }
        }
    }

    fn application() -> Id {
        // SAFETY: the shared application object exists once the window does; main thread.
        unsafe {
            get(
                objc_getClass(c"NSApplication".as_ptr()),
                c"sharedApplication",
            )
        }
    }

    /// The items of an `NSMenu` and what is under them.
    ///
    /// # Safety
    /// `menu` is null or a live `NSMenu`; main thread.
    unsafe fn read(menu: Id, depth: u32) -> Vec<Node> {
        // SAFETY: the documented NSMenu and NSMenuItem methods, with their types.
        unsafe {
            let count: isize = get(menu, c"numberOfItems");
            (0..count.clamp(0, 500))
                .map(|i| {
                    let item: Id = get_at(menu, c"itemAtIndex:", i);
                    let submenu: Id = get(item, c"submenu");
                    let mut title = text(get(item, c"title"));
                    if title.is_empty() && !submenu.is_null() {
                        title = text(get(submenu, c"title"));
                    }
                    Node {
                        title,
                        checked: get::<isize>(item, c"state") == 1,
                        enabled: get::<u8>(item, c"isEnabled") != 0,
                        children: if submenu.is_null() || depth > 3 {
                            Vec::new()
                        } else {
                            read(submenu, depth + 1)
                        },
                    }
                })
                .collect()
        }
    }

    fn menu_bar() -> Vec<Node> {
        // SAFETY: the application's main menu, on the main thread (the UI's).
        unsafe { read(get(application(), c"mainMenu"), 0) }
    }

    /// Picks the entry `item` of the menu `menu` as a click does. False if it is not there.
    fn pick(menu: &str, item: &str) -> bool {
        // SAFETY: as in `read`; `performActionForItemAtIndex:` takes an index in range.
        unsafe {
            let bar: Id = get(application(), c"mainMenu");
            let Some(top) = read(bar, 0).iter().position(|n| n.title == menu) else {
                return false;
            };
            let top: Id = get_at(bar, c"itemAtIndex:", top as isize);
            let submenu: Id = get(top, c"submenu");
            let Some(at) = read(submenu, 3).iter().position(|n| n.title == item) else {
                return false;
            };
            get_at::<()>(submenu, c"performActionForItemAtIndex:", at as isize);
            true
        }
    }

    fn checked_in(bar: &[Node]) -> Option<bool> {
        let menu = find(bar, tr(PICKED.0))?;
        find(&menu.children, tr(PICKED.1)).map(|n| n.checked)
    }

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
            // SAFETY: plain getters of the application and its window; main thread.
            let (active, visible) = unsafe {
                let window: Id = get(application(), c"mainWindow");
                (
                    get::<u8>(application(), c"isActive") != 0,
                    !window.is_null() && get::<u8>(window, c"isVisible") != 0,
                )
            };
            self.line(format!(
                "application active: {active}, main window visible: {visible}"
            ));
            self.before = s.show_inspector;
            let shown = checked_in(&bar);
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
            let shown = checked_in(&menu_bar());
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The menu bar as the lists describe it.
    fn whole() -> Vec<Node> {
        fn item(label: &str) -> Node {
            Node {
                title: tr(label).to_string(),
                enabled: true,
                children: menus::submenu(label)
                    .map(|c| c.iter().map(|l| item(l)).collect())
                    .unwrap_or_default(),
                ..Node::default()
            }
        }
        menus::MENUS
            .iter()
            .map(|(title, labels)| Node {
                children: labels.iter().map(|l| item(l)).collect(),
                ..item(title)
            })
            .collect()
    }

    #[test]
    fn a_whole_menu_bar_misses_nothing_and_a_hole_is_named() {
        let mut bar = whole();
        assert_eq!(missing(&bar), Vec::<String>::new());
        bar[0].children.retain(|n| n.title != tr("Save"));
        assert_eq!(missing(&bar), vec!["File > Save".to_string()]);
    }

    #[test]
    fn the_listing_shows_checks_and_greyed_items() {
        let bar = [Node {
            title: "View".into(),
            enabled: true,
            children: vec![Node {
                title: "Show Mixer".into(),
                checked: true,
                ..Node::default()
            }],
            ..Node::default()
        }];
        let mut out = String::new();
        listing(&bar, 0, &mut out);
        assert_eq!(out, "View\n  [x] Show Mixer (off)\n");
    }
}
