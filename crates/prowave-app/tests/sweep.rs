//! Every entry of the menu bar, picked on a song with a region selected: none of them does
//! nothing without a word.

mod support;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Entity, Task, TestAppContext, VisualTestContext};
use prowave_app::shell::{PickFile, Shell};
use prowave_document::i18n::Lang;
use prowave_studio::session::Session;
use prowave_ui_kit::MenuEntry;
use support::*;

/// Entries that change nothing here, as in the egui app: what they would select or move to is
/// already so.
const NOTHING_TO_DO: &[&str] = &[
    "alternative:0",
    "Select Equal Regions",
    "Go to Next Region",
    "Actual Interface Size",
    "Enter Full Screen",
    "Bring All to Front",
];

/// Entries that change a setting the status line and the window do not show; their check mark
/// does.
const SETTINGS: &[&str] = &[
    "Record Enable",
    "MPE Input",
    "Autopunch",
    "Pre-Fader Metering",
    "Check for Updates Automatically",
];

/// Entries this test leaves alone: they write the user's settings or start another program,
/// or the test window cannot do them.
fn skipped(id: &str) -> bool {
    const SKIPPED: &[&str] = &[
        "Minimize",
        "Zoom",
        "Show in File Manager",
        "Allow Control by Other Programs",
        "Bigger Interface Size",
        "Smaller Interface Size",
        // It asks the network, and says what it found when the answer is there.
        "Check for Updates…",
    ];
    // A language entry changes the texts of every test running beside this one.
    SKIPPED.contains(&id) || Lang::from_native_name(id).is_some()
}

fn song() -> Session {
    let mut session = prowave_app::scenes::session();
    let mut project = prowave_document::model::Project::demo();
    project.add_marker(8.0);
    project.position_beats = 6.0;
    session.replace(project, None);
    session.ui.tracks.selected = Some((0, 0));
    session
}

/// What can be seen of the application after an entry was picked.
fn seen(shell: &Entity<Shell>, cx: &mut VisualTestContext, dialogs: usize) -> String {
    let prompt = drawn(cx, "prompt") || drawn(cx, "file-sheet");
    let live = drawn(cx, "live-view");
    let (panel, renaming, menu) = shell.read_with(cx, |shell, cx| {
        (
            shell.panels().read(cx).ids(),
            shell.rename_field().is_some(),
            shell.menu_host().read(cx).menu().is_some(),
        )
    });
    read(shell, cx, |s| {
        let (p, v) = (&s.project, &s.ui);
        let transport = (p.position_beats, p.playing, p.recording, p.cycle);
        let clicks = (p.metronome, p.count_in, p.cycle_start, p.cycle_end);
        let tracks = (p.selected_track, p.show_master_track, p.tracks.len());
        let selection = (
            v.tracks.selected,
            v.tracks.extra.len(),
            v.tracks.track_extra.len(),
        );
        let zoom = (
            v.tracks.bar_w,
            v.tracks.row_h,
            v.tracks.catch,
            v.region_clip.len(),
        );
        let panes = (
            v.show_inspector,
            v.show_mixer,
            v.bottom,
            v.show_lists,
            v.show_notes,
            v.show_toolbar,
            v.show_quick_help,
        );
        let looks = (
            v.view.ruler,
            v.view.grid,
            v.view.markers,
            v.view.track_header,
        );
        let more = (
            v.view.advanced_tools,
            v.ui_scale,
            v.mixer.wide,
            v.status.clone(),
        );
        // The browsers, the Chartroom and the Project Chooser.
        let browsers = (
            v.show_library,
            v.browser.open,
            v.chartroom.open,
            v.chooser.is_some(),
        );
        // The sheets of Print and Page Setup.
        let sheets = (
            v.file_menu.print.dialog.is_some(),
            v.file_menu.page.dialog.is_some(),
            v.new_track.open,
            v.stack_dialog.open,
        );
        // What the global tracks and the automation lanes show.
        let lanes = (
            prowave_studio::global_tracks::shown(v),
            p.markers.len(),
            v.auto_lanes.shown,
            p.tracks
                .iter()
                .map(|t| t.auto.volume.len() + t.auto.pan.len())
                .sum::<usize>(),
        );
        format!(
            "{transport:?} {clicks:?} {tracks:?} {selection:?} {zoom:?} {panes:?} {looks:?} \
             {more:?} {lanes:?} {browsers:?} {sheets:?} {} {panel:?} {prompt} {live} {renaming} \
             {menu} {dialogs}",
            s.has_unsaved_changes(),
        )
    })
}

fn leaves(entries: &[MenuEntry], into: &mut Vec<String>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) if item.enabled => into.push(item.id.to_string()),
            MenuEntry::Submenu(below) => leaves(&below.entries, into),
            _ => {}
        }
    }
}

#[gpui::test]
fn no_menu_entry_does_nothing_in_silence(cx: &mut TestAppContext) {
    let mut ids = Vec::new();
    {
        let (shell, cx) = open_session(cx, song(), true);
        for (_, entries) in shell.read_with(cx, |shell, _| shell.menu_tree()) {
            leaves(&entries, &mut ids);
        }
        cx.update(|window, _| window.remove_window());
    }
    let mut silent = Vec::new();
    let mut picked = 0;
    for id in ids.iter().filter(|id| !skipped(id)) {
        picked += 1;
        let (shell, cx) = open_session(cx, song(), true);
        let asked = Rc::new(Cell::new(0));
        let count = asked.clone();
        let pick: PickFile = Rc::new(move |_, _, _| {
            count.set(count.get() + 1);
            Task::ready(None)
        });
        shell.update(cx, |shell, _| shell.set_file_dialogs(pick));
        // Something to undo.
        change(&shell, cx, |s| s.project.tracks[0].mute = true);
        let before = seen(&shell, cx, asked.get());
        shell.update_in(cx, |shell, window, cx| shell.pick(id, window, cx));
        cx.run_until_parked();
        if seen(&shell, cx, asked.get()) == before {
            silent.push(id.as_str());
        }
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    silent.retain(|id| !NOTHING_TO_DO.contains(id) && !SETTINGS.contains(id));
    assert!(silent.is_empty(), "of {picked} entries: {silent:?}");
    assert!(picked > 150, "{picked}");
}
