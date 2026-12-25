//! The macOS menu bar, checked from inside a running program: with `PROWAVE_MENU_REPORT=<file>`
//! it reads back the menus AppKit holds, compares them with the menu lists, picks one entry as a
//! click would, sees that the program followed, and writes what it found. CI runs this on the
//! built `Pro Wave.app`; the last line is `result: ok` or `result: FAILED: …`. Here is what both
//! interfaces share: the comparison, the listing and the reading of AppKit's menus. Each drives
//! its own run.

use crate::i18n::tr;
use crate::menus;

/// Names the file a run of the check writes to.
pub const VARIABLE: &str = "PROWAVE_MENU_REPORT";

/// The entry picked: a plain switch of the program's, in the View menu.
pub const PICKED: (&str, &str) = ("View", "Show Inspector");

/// macOS shows this one in the application menu, not where the lists have it.
const IN_APPLICATION_MENU: &str = "About Pro Wave";

/// One menu item as AppKit holds it.
#[derive(Debug, Default, Clone)]
pub struct Node {
    pub title: String,
    pub checked: bool,
    pub enabled: bool,
    pub children: Vec<Node>,
}

fn find<'a>(nodes: &'a [Node], title: &str) -> Option<&'a Node> {
    nodes.iter().find(|n| n.title == title)
}

fn expect(shown: &[Node], labels: &[&str], at: &str, missing: &mut Vec<String>) {
    for &label in labels {
        if label == "-" || label == IN_APPLICATION_MENU {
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
pub fn missing(shown: &[Node]) -> Vec<String> {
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
pub fn listing(nodes: &[Node], depth: usize, out: &mut String) {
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

/// Whether the entry [`PICKED`] has a check mark in `bar`, if it is there.
pub fn picked_is_checked(bar: &[Node]) -> Option<bool> {
    let menu = find(bar, tr(PICKED.0))?;
    find(&menu.children, tr(PICKED.1)).map(|n| n.checked)
}

/// What AppKit holds, read on the main thread.
#[cfg(target_os = "macos")]
pub mod appkit {
    use super::Node;
    use std::ffi::{c_char, c_void, CStr};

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

    /// The menu bar as it is now.
    pub fn menu_bar() -> Vec<Node> {
        // SAFETY: the application's main menu, on the main thread (the UI's).
        unsafe { read(get(application(), c"mainMenu"), 0) }
    }

    /// Picks the entry `item` of the menu `menu` as a click does. False if it is not there.
    pub fn pick(menu: &str, item: &str) -> bool {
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

    /// Whether the program is the active one, and its main window on screen.
    pub fn active_and_visible() -> (bool, bool) {
        // SAFETY: plain getters of the application and its window; main thread.
        unsafe {
            let window: Id = get(application(), c"mainWindow");
            (
                get::<u8>(application(), c"isActive") != 0,
                !window.is_null() && get::<u8>(window, c"isVisible") != 0,
            )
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
