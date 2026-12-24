//! Project Audio, Chartroom, the Project Chooser, the Skimmer, the Drum Vault and the Sound
//! Library Manager, used as with a mouse and keys. Every folder read or written is the test's.

mod support;

use std::path::Path;

use gpui::{Entity, TestAppContext, VisualTestContext};
use prowave_document::model::TrackKind;
use prowave_document::waker::Waker;
use prowave_gpui::shell::Shell;
use prowave_studio::session::Session;

use support::browsers::{dialogs, double_click, session, wait, write_wav};
use support::*;

fn open_in<'a>(
    cx: &'a mut TestAppContext,
    session: Session,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    open_session(cx, session, true)
}

fn pick(shell: &Entity<Shell>, cx: &mut VisualTestContext, id: &str) {
    shell.update_in(cx, |shell, window, cx| shell.pick(id, window, cx));
    cx.run_until_parked();
}

/// Adds `path` to the song as a new region and selects it.
fn import(shell: &Entity<Shell>, cx: &mut VisualTestContext, path: &Path) {
    change(shell, cx, |s| {
        s.import(path, &Waker::new(|_| {}));
    });
    wait(cx, "the import", |cx| {
        read(shell, cx, |s| {
            s.project.tracks.iter().any(|t| !t.regions.is_empty())
        })
    });
}

fn regions(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    read(shell, cx, |s| {
        s.project.tracks.iter().map(|t| t.regions.len()).sum()
    })
}

#[gpui::test]
fn project_audio_lists_the_files_and_carries_out_its_menus(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let take = dir.path().join("take.wav");
    write_wav(&take);
    cx.executor().allow_parking();
    let (shell, cx) = open_in(cx, session(dir.path()));
    let asked = dialogs(&shell, cx);
    pick(&shell, cx, "Project Audio");
    assert!(drawn(cx, "pool-audio-file"));
    assert!(!drawn(cx, "pool:0"), "no files yet");
    // Audio File > Add Audio File asks for a file.
    asked.borrow_mut().answers.push(take.clone());
    click(cx, "pool-audio-file");
    choose(cx, &["Add Audio File"]);
    wait(cx, "the file", |cx| drawn(cx, "pool:0"));
    assert_eq!(asked.borrow().asked, 1);
    // A click on the file selects it; the arrow shows its regions once it has some.
    click(cx, "pool:0");
    let selected = read(&shell, cx, |s| s.ui.browser.project_audio.selected.len());
    assert_eq!(selected, 1);
    click(cx, "pool-audio-file");
    choose(cx, &["Add Region"]);
    wait(cx, "the region", |cx| regions(&shell, cx) == 1);
    click(cx, "pool-fold:0");
    assert!(drawn(cx, "pool:1"), "the region under its file");
    click(cx, "pool:1");
    assert!(read(&shell, cx, |s| s.ui.tracks.selected.is_some()));
    click(cx, "pool-view");
    choose(cx, &["Hide All Regions"]);
    assert!(!drawn(cx, "pool:1"));
    // The window closes from its title bar as the menu entry does.
    pick(&shell, cx, "Project Audio");
    assert!(!drawn(cx, "pool-audio-file"));
    assert!(take.exists());
}

#[gpui::test]
fn the_chartroom_finds_a_command_and_runs_it(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let (shell, cx) = open_in(cx, session(dir.path()));
    pick(&shell, cx, "Chartroom");
    assert!(drawn(cx, "chartroom"));
    assert!(drawn(cx, "command:0"));
    cx.simulate_input("new aux");
    cx.run_until_parked();
    let names = shell.read_with(cx, |s, _| s.chartroom_names());
    assert_eq!(names.first(), Some(&"New Aux Track"), "{names:?}");
    key(cx, "enter");
    assert!(!drawn(cx, "chartroom"));
    assert_eq!(read(&shell, cx, |s| s.project.tracks.len()), 2);
    // The keys it took did not reach the song.
    assert!(!read(&shell, cx, |s| s.project.playing));
    // Escape closes without running anything.
    pick(&shell, cx, "Chartroom");
    cx.simulate_input("new aux");
    key(cx, "escape");
    assert!(!drawn(cx, "chartroom"));
    assert_eq!(read(&shell, cx, |s| s.project.tracks.len()), 2);
}

#[gpui::test]
fn the_chartroom_moves_with_the_arrows_and_closes_on_a_press_outside(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let (shell, cx) = open_in(cx, session(dir.path()));
    pick(&shell, cx, "Chartroom");
    let at = |s: &Session| s.ui.chartroom.at;
    assert_eq!(read(&shell, cx, at), 0);
    for _ in 0..14 {
        key(cx, "down");
    }
    assert_eq!(read(&shell, cx, at), 14);
    assert!(drawn(cx, "command:14"), "scrolled into view");
    key(cx, "up");
    assert_eq!(read(&shell, cx, at), 13);
    cx.simulate_input("qqqqzzz");
    cx.run_until_parked();
    assert!(!drawn(cx, "command:0"), "no results");
    let below = bounds(cx, "chartroom").bottom_left() + gpui::point(gpui::px(0.0), gpui::px(200.0));
    cx.simulate_click(below, gpui::Modifiers::none());
    assert!(!drawn(cx, "chartroom"));
}

#[gpui::test]
fn the_project_chooser_starts_a_project_from_a_template(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let (shell, cx) = open_in(cx, session(dir.path()));
    let tracks = |s: &Session| s.project.tracks.len();
    pick(&shell, cx, "New from Template…");
    assert!(drawn(cx, "chooser"));
    assert!(!drawn(cx, "lanes"), "it covers the window");
    // Escape and Cancel go back to the open project.
    key(cx, "escape");
    assert!(!drawn(cx, "chooser"));
    pick(&shell, cx, "New from Template…");
    click(cx, "chooser-cancel");
    assert!(!drawn(cx, "chooser"));
    assert_eq!(read(&shell, cx, tracks), 1);
    // Songwriter, chosen with the button.
    pick(&shell, cx, "New from Template…");
    click(cx, "chooser-tile:1");
    click(cx, "chooser-choose");
    assert!(!drawn(cx, "chooser"));
    assert_eq!(read(&shell, cx, tracks), 4);
}

#[gpui::test]
fn the_project_chooser_takes_a_double_click_and_return(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let (shell, cx) = open_in(cx, session(dir.path()));
    let tracks = |s: &Session| s.project.tracks.len();
    pick(&shell, cx, "New from Template…");
    double_click(cx, "chooser-tile:3");
    assert!(!drawn(cx, "chooser"));
    assert_eq!(read(&shell, cx, tracks), 3, "Podcast");
    pick(&shell, cx, "New from Template…");
    click(cx, "chooser-section:0");
    key(cx, "enter");
    assert!(!drawn(cx, "chooser"));
    assert_eq!(read(&shell, cx, tracks), 1, "an empty project");
    pick(&shell, cx, "New from Template…");
    click(cx, "chooser-section:1");
    assert!(!drawn(cx, "chooser-tile:0"));
}

#[gpui::test]
fn the_drum_vault_sorts_a_folder_and_loads_the_kit(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let drums = dir.path().join("drums");
    std::fs::create_dir(&drums).expect("a folder");
    for name in ["Kick 1.wav", "Kick 2.wav", "Snare.wav", "Closed Hat.wav"] {
        write_wav(&drums.join(name));
    }
    cx.executor().allow_parking();
    let (shell, cx) = open_in(cx, session(dir.path()));
    let asked = dialogs(&shell, cx);
    pick(&shell, cx, "Onyx Drum Vault");
    assert!(drawn(cx, "vault-open"));
    asked.borrow_mut().answers.push(drums.clone());
    click(cx, "vault-open");
    wait(cx, "the folder", |cx| drawn(cx, "vault-sample:0"));
    assert!(drawn(cx, "vault-sample:3"));
    wait(cx, "the lengths", |cx| {
        read(&shell, cx, |s| s.ui.shelf.lengths.len()) == 4
    });
    // The chips keep the list to one kind.
    click(cx, "vault-kind:KICK");
    assert!(drawn(cx, "vault-sample:1"));
    assert!(!drawn(cx, "vault-sample:2"));
    click(cx, "vault-kind:All");
    assert!(drawn(cx, "vault-sample:3"));
    // The audio track takes no kit: the button does nothing.
    click(cx, "vault-load");
    assert_eq!(read(&shell, cx, |s| s.ui.shelf.note.clone()), None);
    change(&shell, cx, |s| {
        s.project.add_track(TrackKind::Instrument);
        s.project.selected_track = 1;
    });
    click(cx, "vault-load");
    let note = read(&shell, cx, |s| s.ui.shelf.note.clone()).expect("a note");
    assert!(
        note.starts_with("Put 3 samples"),
        "one of the two kicks: {note}"
    );
    assert!(read(&shell, cx, |s| s.project.tracks[1].drums.is_some()));
    assert!(drawn(cx, "vault-pad:0"));
}

#[gpui::test]
fn the_skimmer_cleans_the_selected_region(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let take = dir.path().join("take.wav");
    write_wav(&take);
    cx.executor().allow_parking();
    let (shell, cx) = open_in(cx, session(dir.path()));
    import(&shell, cx, &take);
    pick(&shell, cx, "Skimmer");
    assert!(drawn(cx, "skimmer-clean"));
    let settings = |s: &Session| s.ui.skimmer.settings.unwrap_or_default();
    let dc = read(&shell, cx, settings).dc;
    click(cx, "skimmer-dc");
    assert_eq!(read(&shell, cx, settings).dc, !dc);
    click(cx, "skimmer-dc");
    let track = read(&shell, cx, |s| {
        s.project.tracks.iter().position(|t| !t.regions.is_empty())
    });
    let track = track.expect("a region");
    change(&shell, cx, |s| s.ui.tracks.select_only(track, 0));
    let file = |s: &Session| {
        let tracks = s.project.tracks.iter();
        let region = tracks.flat_map(|t| &t.regions).next();
        region
            .and_then(|r| r.audio.as_ref())
            .map(|a| a.file.path.clone())
    };
    let before = read(&shell, cx, file);
    click(cx, "skimmer-clean");
    wait(cx, "the cleaning", |cx| {
        read(&shell, cx, |s| s.ui.skimmer.job.is_none())
    });
    let after = read(&shell, cx, file);
    assert_ne!(
        after,
        before,
        "{:?}",
        read(&shell, cx, |s| s.ui.status.clone())
    );
    assert!(take.exists(), "the recording is left as it was");
    key(cx, UNDO);
    assert_eq!(read(&shell, cx, file), before);
}

#[gpui::test]
fn the_sound_library_removes_only_after_asking(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let kits = dir.path().join("kits");
    let templates = dir.path().join("templates");
    std::fs::create_dir_all(kits.join("My Kit")).expect("a folder");
    std::fs::create_dir_all(&templates).expect("a folder");
    write_wav(&kits.join("My Kit/kick.wav"));
    let mut given = session(dir.path());
    given.ui.file_menu.library.dirs = Some([kits.clone(), templates]);
    let (shell, cx) = open_in(cx, given);
    pick(&shell, cx, "Open in Sound Library Manager");
    assert!(drawn(cx, "sounds-install"));
    assert!(drawn(cx, "sounds-delete:1"), "the kit under its heading");
    click(cx, "sounds-delete:1");
    click(cx, "sounds-cancel");
    assert!(kits.join("My Kit").exists());
    click(cx, "sounds-delete:1");
    click(cx, "sounds-remove");
    assert!(!kits.join("My Kit").exists());
    assert!(!drawn(cx, "sounds-delete:1"));
}

#[gpui::test]
fn a_drum_kit_that_cannot_be_unpacked_is_reported(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let kits = dir.path().join("kits");
    let templates = dir.path().join("templates");
    std::fs::create_dir_all(&kits).expect("a folder");
    let broken = dir.path().join("broken.h2drumkit");
    std::fs::write(&broken, b"not an archive").expect("written");
    let mut given = session(dir.path());
    given.ui.file_menu.library.dirs = Some([kits.clone(), templates]);
    let (shell, cx) = open_in(cx, given);
    let asked = dialogs(&shell, cx);
    pick(&shell, cx, "Open in Sound Library Manager");
    change(&shell, cx, |s| s.ui.status = None);
    asked.borrow_mut().answers.push(broken.clone());
    click(cx, "sounds-install");
    wait(cx, "the answer", |cx| !status(&shell, cx).is_empty());
    assert!(broken.exists());
    let left = std::fs::read_dir(&kits).expect("the kits").count();
    assert_eq!(left, 0, "nothing half unpacked");
}
