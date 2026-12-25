//! The shell's menus through GPUI's test context: the menu bar holds the tree of
//! `prowave-studio`'s tables, and the pop-ups, strip slots and tooltips open from their places.

mod support;

use gpui::{SharedString, TestAppContext};
use prowave_document::i18n::tr;
use prowave_engine::InputSource;
use prowave_gpui::shell::Pane;
use prowave_studio::keys;
use prowave_studio::menus::{is_checkable, submenu, MENUS};
use prowave_studio::session::Session;
use prowave_studio::tracks_area::{DragMode, Snap, TrackTool};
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

#[gpui::test]
fn choosing_in_the_menu_bar_runs_the_entry_by_pointer_and_keys(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let inspector = |s: &Session| s.ui.show_inspector;
    click(cx, "menubar:View");
    choose(cx, &["Show Inspector"]);
    assert!(!read(&shell, cx, inspector));
    assert!(!drawn(cx, "menu-panel:0"));

    // F10 along the bar to Track, and New Aux Track.
    key(cx, "f10");
    key(cx, "right");
    key(cx, "right");
    assert!(drawn(cx, "menu-panel:0"));
    click(cx, "menu:0:New Aux Track");
    assert_eq!(read(&shell, cx, |s| s.project.tracks.len()), 2);

    // The keys are back with the shell: the bar opens again, and the key commands work.
    key(cx, "f10");
    assert!(drawn(cx, "menu-panel:0"));
    key(cx, "escape");
    assert!(!drawn(cx, "menu-panel:0"));
    key(cx, "space");
    assert!(read(&shell, cx, |s| s.project.playing));
}

#[gpui::test]
fn the_check_marks_and_greyed_entries_follow_the_session(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let item = |cx: &mut gpui::VisualTestContext, title: &str| {
        let tree = shell.read_with(cx, |shell, _| shell.menu_tree());
        tree.iter()
            .flat_map(|(_, entries)| entries)
            .find_map(|e| match e {
                MenuEntry::Item(item) if item.title == title => Some(item.clone()),
                _ => None,
            })
            .expect("an entry")
    };
    assert_eq!(item(cx, "Show Mixer").checked, Some(true));
    assert_eq!(item(cx, "Show Inspector").checked, Some(true));
    assert!(!item(cx, "Undo").enabled);
    click(cx, "pane-editors");
    click(cx, "view-inspector");
    assert_eq!(shell.read_with(cx, |s, _| s.pane()), Pane::Editor);
    assert_eq!(item(cx, "Show Mixer").checked, Some(false));
    assert_eq!(item(cx, "Show Inspector").checked, Some(false));
    click(cx, "track-M");
    assert!(item(cx, "Undo").enabled);
}

#[gpui::test]
fn a_command_from_the_system_menu_bar_runs(cx: &mut TestAppContext) {
    let (shell, cx) = open_session(cx, prowave_gpui::scenes::session(), false);
    assert!(!drawn(cx, "menubar:File"));
    cx.dispatch_action(MenuCommand {
        id: "New Aux Track".into(),
    });
    cx.run_until_parked();
    assert_eq!(read(&shell, cx, |s| s.project.tracks.len()), 2);
    cx.dispatch_action(MenuCommand {
        id: "Show Live Loops".into(),
    });
    cx.run_until_parked();
    assert!(drawn(cx, "live-loops"));
    // Without a bar, the status line lies over the foot of the window.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.change(|s| s.ui.status = Some("Saved".into()), window, cx);
        });
    });
    cx.run_until_parked();
    assert!(drawn(cx, "status"));
    cx.update(|_, cx| {
        let session = prowave_gpui::scenes::session();
        prowave_gpui::shell::install_system_menus(&session, cx)
    });
}

#[gpui::test]
fn the_strip_slots_choose_from_their_menus(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let track = |s: &Session| (s.project.tracks[0].input, s.project.tracks[0].output);

    click(cx, "mixer-t0-input");
    choose(cx, &["Input 2"]);
    assert_eq!(read(&shell, cx, track).0, InputSource::Mono(1));
    click(cx, "mixer-t0-input");
    choose(cx, &["No Input"]);
    assert_eq!(read(&shell, cx, track).0, InputSource::None);

    click(cx, "mixer-t0-output");
    choose(cx, &["Bus 3"]);
    assert_eq!(read(&shell, cx, track).1, 3);

    // A send to a new bus makes its Aux strip, as in the egui app.
    let bus = |s: &Session| s.project.tracks[0].sends.first().and_then(|s| s.bus);
    click(cx, "mixer-t0-send");
    choose(cx, &["Bus", "Bus 5"]);
    assert_eq!(read(&shell, cx, bus), Some(5));
    assert_eq!(read(&shell, cx, |s| s.project.tracks.len()), 2);
    assert!(drawn(cx, "mixer-t1-fader"));
    right_click(cx, "mixer-t0-send");
    choose(cx, &["No Send"]);
    assert_eq!(read(&shell, cx, bus), None);

    click(cx, "mixer-t0-group");
    choose(cx, &["New Group"]);
    assert_eq!(read(&shell, cx, |s| s.project.groups.len()), 1);
    // The same strip in the inspector shows what was chosen in the Mixer.
    assert!(drawn(cx, "inspector-t0-output"));
}

#[gpui::test]
fn a_filled_effect_slot_moves_and_bypasses_from_its_menu(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let names = |s: &Session| {
        let inserts = &s.project.tracks[0].inserts;
        inserts
            .iter()
            .map(|i| i.name().to_string())
            .collect::<Vec<_>>()
    };
    click(cx, "mixer-t0-fx0");
    choose(cx, &["EQ", "Channel EQ", "Stereo"]);
    close_plugin(&shell, cx);
    click(cx, "mixer-t0-fx1");
    choose(cx, &["Dynamics", "Compressor", "Stereo"]);
    assert_eq!(read(&shell, cx, names), ["Channel EQ", "Compressor"]);
    close_plugin(&shell, cx);
    right_click(cx, "mixer-t0-fx1-open");
    choose(cx, &["Move Up"]);
    assert_eq!(read(&shell, cx, names), ["Compressor", "Channel EQ"]);
    right_click(cx, "mixer-t0-fx0-open");
    choose(cx, &["Bypass"]);
    assert!(read(&shell, cx, |s| s.project.tracks[0].inserts[0].bypass));
    // The arrow part offers No Plug-in, which empties the slot.
    click(cx, "mixer-t0-fx0-menu");
    choose(cx, &["No Plug-in"]);
    assert_eq!(read(&shell, cx, names), ["Channel EQ"]);
}

#[gpui::test]
fn the_toolbar_pop_ups_and_menus_change_the_view(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    // Wide enough for every pop-up of the toolbars.
    cx.simulate_resize(gpui::size(px(1920.), px(1080.)));
    cx.run_until_parked();

    click(cx, "snap");
    choose(cx, &["Bar"]);
    assert_eq!(read(&shell, cx, |s| s.ui.tracks.snap), Snap::Bar);
    // The rest of Logic's Snap menu.
    let mooring = |s: &Session| (s.ui.tracks.mooring.on, s.ui.tracks.mooring.relative);
    let before = read(&shell, cx, mooring);
    click(cx, "snap");
    choose(cx, &["Snap to Grid"]);
    assert_eq!(read(&shell, cx, mooring).0, !before.0);
    click(cx, "snap");
    choose(cx, &["Snap Regions to Relative Value"]);
    assert!(read(&shell, cx, mooring).1);
    click(cx, "drag");
    choose(cx, &["X-Fade"]);
    assert_eq!(read(&shell, cx, |s| s.ui.tracks.drag_mode), DragMode::XFade);
    // By keys: the pop-up opens over its button with the chosen entry lit.
    click(cx, "drag");
    key(cx, "down");
    key(cx, "enter");
    assert_ne!(read(&shell, cx, |s| s.ui.tracks.drag_mode), DragMode::XFade);
    assert!(!read(&shell, cx, |s| s.project.playing));

    click(cx, "tool");
    choose(cx, &["Eraser Tool"]);
    assert_ne!(read(&shell, cx, |s| s.ui.tracks.tool), TrackTool::Pointer);
    click(cx, "sends-bus");
    choose(cx, &["Bus 1"]);
    assert_eq!(read(&shell, cx, |s| s.ui.mixer.sends_on_faders), Some(1));

    let wide = read(&shell, cx, |s| s.ui.tracks.bar_w);
    click(cx, "tracks-view-menu");
    choose(cx, &["Zoom In"]);
    assert_eq!(read(&shell, cx, |s| s.ui.tracks.bar_w), wide * 1.25);
    assert!(!drawn(cx, "menu-panel:0"));
}

#[gpui::test]
fn the_editor_has_its_own_pop_ups(cx: &mut TestAppContext) {
    let (shell, cx) = support::lanes::open_project(cx, support::lanes::project(&[&[(0.0, 2.0)]]));
    click(cx, "pane-editors");
    let grid = read(&shell, cx, |s| s.ui.piano.quantize.grid);
    click(cx, "quantize");
    choose(cx, &["1/8 Note"]);
    assert_ne!(read(&shell, cx, |s| s.ui.piano.quantize.grid), grid);
    click(cx, "scale");
    choose(cx, &["D"]);
    assert_eq!(read(&shell, cx, |s| s.ui.piano.scale_root), Some(2));
    for id in [
        "editor-edit",
        "editor-functions",
        "editor-view",
        "scale",
        "mode",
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
