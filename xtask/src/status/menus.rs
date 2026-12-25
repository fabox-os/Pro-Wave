//! Counts the menu entries of the app that do something.

use super::{between, quoted, Group, State};
use std::path::Path;

/// The quoted entries that a source file other than `menus.rs` runs: the File commands, the
/// Project Settings tabs, and the `LABELS` list of a module (`menu_features.rs`).
pub(super) fn handled_in(source: &str) -> String {
    [
        between(source, "pub fn from_menu", "\n}"),
        between(
            source,
            "pub fn from_menu(label: &str) -> Option<Self>",
            "fn title",
        ),
        between(source, "const LABELS: &[&str] = &[", "];"),
    ]
    .concat()
}

/// The source of the menu bar: `menus.rs` and the lists moved into files of their own.
pub(super) fn menu_sources(root: &Path) -> Result<String, String> {
    let src = root.join("crates/prowave-studio/src");
    let mut files = vec![src.join("menus.rs")];
    if let Ok(dir) = std::fs::read_dir(src.join("menus")) {
        files.extend(dir.filter_map(|entry| Some(entry.ok()?.path())));
    }
    let mut all = String::new();
    for file in files {
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        all.push_str(&text.replace("\r\n", "\n"));
    }
    Ok(all)
}

/// Each menu of `menus.rs` with its entries, submenus opened. A menu entry that opens the list
/// of languages or of recent projects is left out: it says nothing about the work done.
pub(super) fn menu_groups(menus: &str, handled: &str) -> Vec<Group> {
    let enabled = between(menus, "fn enabled(", "/// Start of every region");
    let works = |label: &str| quoted(enabled).contains(&label) || quoted(handled).contains(&label);
    let submenus = between(menus, "const SUBMENUS", "/// What is in the submenu");
    // A submenu's entries are written in place or named by a constant list.
    let children = |title: &str| -> Option<Vec<&str>> {
        let entry = submenus
            .split("\n    (")
            .find(|e| quoted(e).first() == Some(&title))?;
        let inline = quoted(entry);
        if inline.len() > 1 {
            return Some(inline[1..].to_vec());
        }
        let name = entry.split_once(", ")?.1.split(')').next()?.trim();
        let list = quoted(between(menus, &format!("const {name}: &[&str]"), "\n];"));
        (!list.is_empty()).then_some(list)
    };
    let table = between(menus, "const MENUS", "];");
    let mut groups = Vec::new();
    for line in table.lines() {
        let Some((name, constant)) = line.trim().strip_prefix("(\"").and_then(|l| {
            let (name, rest) = l.split_once("\", ")?;
            Some((name, rest.trim_end_matches("),")))
        }) else {
            continue;
        };
        let block = between(menus, &format!("const {constant}: &[&str]"), "\n];");
        let mut items = Vec::new();
        for label in quoted(block) {
            if matches!(label, "-" | "Open Recent" | "Language") {
                continue;
            }
            match children(label) {
                Some(list) => items.extend(list.into_iter().map(works)),
                None => items.push(works(label)),
            }
        }
        groups.push(Group {
            name: name.to_string(),
            items: items
                .into_iter()
                .map(|on| if on { State::Done } else { State::Todo })
                .collect(),
        });
    }
    groups
}

/// [`handled_in`] every source file of the app and of its logic, in their folders too.
pub(super) fn handled_sources(root: &Path) -> Result<String, String> {
    let mut folders = vec![
        root.join("crates/prowave-app/src"),
        root.join("crates/prowave-studio/src"),
    ];
    let mut handled = String::new();
    while let Some(dir) = folders.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|x| x == "rs") {
                let source = std::fs::read_to_string(&path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                handled.push_str(&handled_in(&source));
            }
        }
    }
    Ok(handled)
}
