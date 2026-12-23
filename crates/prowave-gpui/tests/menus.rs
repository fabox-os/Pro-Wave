//! The shell's menus through GPUI's test context: the menu bar holds the tree of
//! `prowave-studio`'s tables, and the pop-ups, strip slots and tooltips open from their places.

mod support;

use gpui::{SharedString, TestAppContext};
use prowave_document::i18n::tr;
use prowave_gpui::shell::{Choice, Pane, AUDIO};
use prowave_studio::keys;
use prowave_studio::menus::{is_checkable, submenu, MENUS};
use prowave_ui_kit::{Anchoring, MenuCommand, MenuEntry, MenuSpec};
use support::*;

/// What the studio tables say `labels` should show: `None` for a separator.
fn matches_table(labels: &[&str], entries: &[MenuEntry]) {
    // The Alternatives submenu ends with the alternatives themselves, after the table's own.
    assert!(entries.len() >= labels.len(), "{labels:?}");
    for (&label, entry) in labels.iter().zip(entries) {
        if label == "-" {
            assert!(matches!(entry, MenuEntry::Separator), "{labels:?}");
            continue;
        }
        assert_eq!(
            entry.title().map(SharedString::as_ref),
            Some(tr(label)),
            "in {labels:?}"
        );
        match entry {
            MenuEntry::Submenu(below) => match submenu(label) {
                Some(labels) => matches_table(labels, &below.entries),
                None => assert_eq!(label, "Open Recent"),
            },
            MenuEntry::Item(item) => {
                assert_eq!(item.id, label);
                assert_eq!(item.checked.is_some(), is_checkable(label), "{label}");
                assert_eq!(
                    item.shortcut.is_some(),
                    keys::shortcut_of(label).is_some(),
                    "{label}"
                );
            }
            other => panic!("{label}: {other:?}"),
        }
    }
}

/// Every entry that can be chosen, so that every submenu can be opened.
fn open_to_all(entries: &[MenuEntry]) -> Vec<MenuEntry> {
    entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Item(item) => {
                let mut item = item.clone();
                item.enabled = true;
                MenuEntry::Item(item)
            }
            MenuEntry::Submenu(below) => {
                MenuEntry::submenu(below.title.clone(), open_to_all(&below.entries))
            }
            other => other.clone(),
        })
        .collect()
}

/// The titles of the submenus below `entries`, each as the path to it.
fn submenu_paths(entries: &[MenuEntry], above: &[SharedString], into: &mut Vec<Vec<SharedString>>) {
    for entry in entries {
        if let MenuEntry::Submenu(below) = entry {
            let mut path = above.to_vec();
            path.push(below.title.clone());
            into.push(path.clone());
            submenu_paths(&below.entries, &path, into);
        }
    }
}

fn entries_at<'a>(entries: &'a [MenuEntry], path: &[SharedString]) -> &'a [MenuEntry] {
    let Some((first, rest)) = path.split_first() else {
        return entries;
    };
    let below = entries.iter().find_map(|e| match e {
        MenuEntry::Submenu(below) if below.title == *first => Some(&below.entries[..]),
        _ => None,
    });
    entries_at(below.expect("a submenu"), rest)
}

#[gpui::test]
fn the_menu_tree_is_the_one_of_studios_tables(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let tree = shell.read_with(cx, |shell, _| shell.menu_tree());
    assert_eq!(tree.len(), MENUS.len());
    for ((title, entries), (name, labels)) in tree.iter().zip(MENUS) {
        assert_eq!(title.to_string(), tr(name).to_string());
        assert_eq!(entries.len(), labels.len(), "{name}");
        matches_table(labels, entries);
    }
}

#[gpui::test]
fn every_entry_of_the_menu_tree_is_drawn(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let tree = shell.read_with(cx, |shell, _| shell.menu_tree());
    let host = shell.read_with(cx, |shell, _| shell.menu_host().clone());
    let (mut rows, mut submenus) = (0, 0);
    for (title, entries) in &tree {
        // Through the menu bar, as the user opens it.
        click(cx, &format!("menubar:{title}"));
        for entry in entries.iter().filter_map(MenuEntry::title) {
            assert!(drawn(cx, &format!("menu:0:{entry}")), "{title} > {entry}");
        }
        key(cx, "escape");

        // Greyed submenus do not open there, so the same menu again with all of it enabled.
        let all = open_to_all(entries);
        let mut paths = vec![Vec::new()];
        submenu_paths(&all, &[], &mut paths);
        for path in paths {
            let spec = MenuSpec::new(all.clone(), Anchoring::At(gpui::point(px(10.), px(30.))));
            cx.update(|window, cx| {
                host.update(cx, |host, cx| host.show(spec, |_, _, _| {}, window, cx));
                let menu = host.read(cx).menu().expect("open").clone();
                let titles: Vec<&str> = path.iter().map(SharedString::as_ref).collect();
                menu.update(cx, |menu, cx| menu.expand(&titles, cx));
            });
            cx.run_until_parked();
            submenus += usize::from(!path.is_empty());
            for entry in entries_at(&all, &path).iter().filter_map(MenuEntry::title) {
                let row = format!("menu:{}:{entry}", path.len());
                assert!(drawn(cx, &row), "{title} > {path:?} > {entry}");
                rows += 1;
            }
            key(cx, "escape");
            cx.update(|window, cx| host.update(cx, |host, cx| host.close(window, cx)));
            cx.run_until_parked();
        }
    }
    // A walk that stopped early would still pass the loop: count what the tables say.
    let tables: Vec<&str> = MENUS.iter().flat_map(|(_, l)| l.iter().copied()).collect();
    let (entries, below) = count(&tables);
    assert_eq!(submenus, below);
    assert!(
        rows >= entries,
        "{rows} rows drawn, {entries} in the tables"
    );
    println!("{rows} rows and {submenus} submenus drawn");
}

/// The entries and submenus the tables hold from `labels` down.
fn count(labels: &[&str]) -> (usize, usize) {
    labels
        .iter()
        .filter(|&&l| l != "-")
        .fold((0, 0), |(entries, submenus), &label| {
            let below = submenu(label).map_or((0, 0), count);
            let is_submenu = submenu(label).is_some() || label == "Open Recent";
            (
                entries + 1 + below.0,
                submenus + usize::from(is_submenu) + below.1,
            )
        })
}

fn status(
    shell: &gpui::Entity<prowave_gpui::shell::Shell>,
    cx: &mut gpui::VisualTestContext,
) -> String {
    demo(shell, cx, |d| d.status.clone().unwrap_or_default())
}

#[gpui::test]
fn choosing_in_the_menu_bar_reports_the_entry_by_pointer_and_keys(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    click(cx, "menubar:View");
    choose(cx, &["Show Smart Controls"]);
    assert_eq!(status(&shell, cx), "Chose: Show Smart Controls");
    assert!(drawn(cx, "menubar-status"));
    assert!(!drawn(cx, "menu-panel:0"));

    // F10, along the bar to Edit, and its first entry that can be chosen.
    key(cx, "f10");
    key(cx, "right");
    key(cx, "enter");
    let chosen = status(&shell, cx);
    assert_ne!(chosen, "Chose: Show Smart Controls");

    // The keys are back with the shell: the bar opens again.
    key(cx, "f10");
    assert!(drawn(cx, "menu-panel:0"));
    key(cx, "escape");
    assert!(!drawn(cx, "menu-panel:0"));
    assert_eq!(status(&shell, cx), chosen);
}

#[gpui::test]
fn the_check_marks_follow_the_shell(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let checked = |shell: &gpui::Entity<prowave_gpui::shell::Shell>,
                   cx: &mut gpui::VisualTestContext,
                   title: &str| {
        let tree = shell.read_with(cx, |shell, _| shell.menu_tree());
        tree.iter()
            .flat_map(|(_, entries)| entries)
            .find_map(|e| match e {
                MenuEntry::Item(item) if item.title == title => item.checked,
                _ => None,
            })
    };
    assert_eq!(checked(&shell, cx, "Show Mixer"), Some(true));
    assert_eq!(checked(&shell, cx, "Show Inspector"), Some(true));
    click(cx, "pane-editors");
    click(cx, "view-inspector");
    assert_eq!(demo(&shell, cx, |d| d.pane), Pane::Editor);
    assert_eq!(checked(&shell, cx, "Show Mixer"), Some(false));
    assert_eq!(checked(&shell, cx, "Show Inspector"), Some(false));
}

#[gpui::test]
fn a_command_from_the_system_menu_bar_is_reported(cx: &mut TestAppContext) {
    let (shell, cx) = open_with(cx, false);
    assert!(!drawn(cx, "menubar:File"));
    cx.dispatch_action(MenuCommand { id: "Save".into() });
    assert_eq!(status(&shell, cx), "Chose: Save");
    assert!(drawn(cx, "status"));
    cx.update(|_, cx| prowave_gpui::shell::install_system_menus(cx));
}

#[gpui::test]
fn the_strip_slots_choose_from_their_menus(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);

    click(cx, "mixer-audio-input");
    choose(cx, &["Input 2"]);
    assert_eq!(demo(&shell, cx, |d| d.channels[AUDIO].input), 2);
    click(cx, "mixer-audio-input");
    choose(cx, &["No Input"]);
    assert_eq!(demo(&shell, cx, |d| d.channels[AUDIO].input), 0);

    click(cx, "mixer-audio-output");
    choose(cx, &["Bus 3"]);
    assert_eq!(demo(&shell, cx, |d| d.channels[AUDIO].output), 3);

    click(cx, "mixer-audio-send");
    choose(cx, &["Bus", "Bus 5"]);
    let send = |cx: &mut gpui::VisualTestContext| {
        demo(&shell, cx, |d| {
            let strip = &d.channels[AUDIO];
            strip.send.map(|_| strip.send_bus)
        })
    };
    assert_eq!(send(cx), Some(5));
    right_click(cx, "mixer-audio-send");
    choose(cx, &["No Send"]);
    assert_eq!(send(cx), None);

    // The same strip in the inspector shows what was chosen in the Mixer.
    assert!(drawn(cx, "inspector-audio-output"));
}

#[gpui::test]
fn a_filled_effect_slot_moves_and_bypasses_from_its_menu(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let names = |cx: &mut gpui::VisualTestContext| {
        demo(&shell, cx, |d| {
            let inserts = &d.channels[AUDIO].inserts;
            inserts.iter().map(|i| i.name).collect::<Vec<_>>()
        })
    };
    click(cx, "mixer-audio-fx0");
    choose(cx, &["EQ", "Channel EQ", "Stereo"]);
    click(cx, "mixer-audio-fx1");
    choose(cx, &["Dynamics", "Compressor", "Stereo"]);
    assert_eq!(names(cx), ["Channel EQ", "Compressor"]);
    right_click(cx, "mixer-audio-fx1-open");
    choose(cx, &["Move Up"]);
    assert_eq!(names(cx), ["Compressor", "Channel EQ"]);
    right_click(cx, "mixer-audio-fx0-open");
    choose(cx, &["Bypass"]);
    assert!(demo(&shell, cx, |d| d.channels[AUDIO].inserts[0].bypass));
    // The arrow part offers No Plug-in, which empties the slot.
    click(cx, "mixer-audio-fx0-menu");
    choose(cx, &["No Plug-in"]);
    assert_eq!(names(cx), ["Channel EQ"]);
}

#[gpui::test]
fn the_toolbar_pop_ups_keep_the_choice_and_menus_report(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    // Wide enough for every pop-up of the toolbars.
    cx.simulate_resize(gpui::size(px(1920.), px(1080.)));
    cx.run_until_parked();
    let chosen = |cx: &mut gpui::VisualTestContext, choice| demo(&shell, cx, |d| d.chosen(choice));

    click(cx, "snap");
    choose(cx, &["Bar"]);
    assert_eq!(chosen(cx, Choice::Snap), 1);
    // The rest of Logic's Snap menu.
    click(cx, "snap");
    choose(cx, &["Snap to Grid"]);
    click(cx, "snap");
    choose(cx, &["Snap Regions to Relative Value"]);
    assert!(demo(&shell, cx, |d| d.is_lit("snap to grid")));
    assert!(demo(&shell, cx, |d| d.is_lit("snap relative")));
    assert_eq!(chosen(cx, Choice::Snap), 1);
    click(cx, "drag");
    choose(cx, &["X-Fade"]);
    assert_eq!(chosen(cx, Choice::Drag), 2);
    // By keys: the pop-up opens over its button with the chosen entry lit.
    click(cx, "drag");
    key(cx, "down");
    key(cx, "enter");
    assert_eq!(chosen(cx, Choice::Drag), 3);

    click(cx, "tool");
    choose(cx, &["Eraser Tool"]);
    assert_ne!(chosen(cx, Choice::Tool), 0);
    click(cx, "sends-bus");
    choose(cx, &["Bus 1"]);
    assert_eq!(chosen(cx, Choice::SendsOnFaders), 1);

    click(cx, "tracks-view-menu");
    assert!(drawn(cx, "menu-panel:0"));
    key(cx, "down");
    key(cx, "enter");
    assert_eq!(status(&shell, cx), "Chose: Zoom to Fit");
    assert!(!drawn(cx, "menu-panel:0"));
}

#[gpui::test]
fn the_editor_has_its_own_pop_ups(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    click(cx, "pane-editors");
    click(cx, "quantize");
    choose(cx, &["1/8 Note"]);
    let quantize = demo(&shell, cx, |d| d.chosen(Choice::Quantize));
    assert_ne!(quantize, 3);
    for id in [
        "editor-edit",
        "editor-functions",
        "editor-view",
        "scale",
        "editor-snap",
    ] {
        click(cx, id);
        assert!(drawn(cx, "menu-panel:0"), "{id}");
        key(cx, "escape");
        assert!(!drawn(cx, "menu-panel:0"), "{id}");
    }
}

#[gpui::test]
fn the_icon_buttons_say_what_they_are(cx: &mut TestAppContext) {
    let (_shell, cx) = open(cx);
    for button in [
        "view-library",
        "view-inspector",
        "pane-smart",
        "pane-mixer",
        "play",
        "record",
        "cycle",
        "metronome",
        "lists",
        "browsers",
    ] {
        assert!(!drawn(cx, "tooltip"), "before {button}");
        hover(cx, button);
        pass(cx, 700);
        assert!(drawn(cx, "tooltip"), "{button}");
        // Somewhere with nothing to say.
        cx.simulate_mouse_move(
            gpui::point(px(700.), px(600.)),
            None,
            gpui::Modifiers::none(),
        );
        pass(cx, 700);
    }
}

fn px(value: f32) -> gpui::Pixels {
    gpui::px(value)
}
