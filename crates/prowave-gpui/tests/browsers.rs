//! The Library, the Loop Browser and the File Browser, used as with a mouse and keys over a
//! session with no audio device. Every folder read or written is the test's own.

mod support;

use std::path::Path;

use gpui::{point, px, Entity, TestAppContext, VisualTestContext};
use prowave_document::model::TrackKind;
use prowave_gpui::shell::Shell;
use prowave_studio::file_browser::scan::Sort;
use prowave_studio::file_browser::Tab;
use prowave_studio::library::CATEGORIES;
use prowave_studio::session::Session;

use support::browsers::{dialogs, double_click, drag_to, session, wait, write_loop, write_wav};
use support::*;

/// The shell on a session that keeps everything in `dir`.
fn open_in<'a>(
    cx: &'a mut TestAppContext,
    dir: &Path,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    open_session(cx, session(dir), true)
}

fn tracks(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<(TrackKind, usize)> {
    read(shell, cx, |s| {
        let tracks = s.project.tracks.iter();
        tracks.map(|t| (t.kind, t.regions.len())).collect()
    })
}

fn type_in(cx: &mut VisualTestContext, field: &str, text: &str) {
    click(cx, field);
    cx.simulate_input(text);
    cx.run_until_parked();
}

/// The place on the lanes of track `row`, `along` points from their left edge.
fn lane(cx: &mut VisualTestContext, along: f32, row: f32) -> gpui::Point<gpui::Pixels> {
    let lanes = bounds(cx, "lanes");
    point(
        lanes.left() + px(along),
        lanes.top() + px(row * 72.0 + 20.0),
    )
}

#[gpui::test]
fn a_patch_chosen_in_the_library_goes_on_the_selected_track(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let (shell, cx) = open_in(cx, dir.path());
    click(cx, "view-library");
    assert!(drawn(cx, "library"));
    assert!(drawn(cx, "library-track"));
    assert!(!drawn(cx, "patch:0"), "no category is chosen yet");
    let with_patches = CATEGORIES.iter().position(|c| !c.patches.is_empty());
    let category = format!("category:{}", with_patches.expect("a category"));
    click(cx, &category);
    let shown = shell.read_with(cx, |s, _| s.shown_patches());
    assert!(!shown.is_empty());
    assert!(drawn(cx, "patch:0"));
    let before = undo_steps(&shell, cx);
    click(cx, "patch:0");
    assert_eq!(undo_steps(&shell, cx), before + 1);
    let name = |s: &Session| s.project.tracks[0].name.clone();
    assert_eq!(read(&shell, cx, name), shown[0].to_string());
    key(cx, UNDO);
    assert_ne!(read(&shell, cx, name), shown[0].to_string());
    // A second click on the category closes it.
    click(cx, &category);
    assert!(!drawn(cx, "patch:0"));
}

#[gpui::test]
fn searching_sounds_lists_patches_of_every_category(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let (shell, cx) = open_in(cx, dir.path());
    click(cx, "view-library");
    type_in(cx, "library-search", "a");
    let found = shell.read_with(cx, |s, _| s.shown_patches().len());
    assert!(found > 3, "{found}");
    assert!(!drawn(cx, "category:0"), "one column of results");
    cx.simulate_input("zzzzqq");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.shown_patches()).is_empty());
    assert!(!drawn(cx, "patch:0"));
}

#[gpui::test]
fn search_in_library_shows_it_and_takes_the_typing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let (shell, cx) = open_in(cx, dir.path());
    // What the key command "Search in Library" asks for.
    change(&shell, cx, |s| {
        s.ui.show_library = true;
        s.ui.library.focus_search = true;
    });
    cx.simulate_input("bass");
    cx.run_until_parked();
    assert_eq!(read(&shell, cx, |s| s.ui.library.search.clone()), "bass");
    assert!(!shell.read_with(cx, |s, _| s.shown_patches()).is_empty());
}

#[gpui::test]
fn a_patch_is_saved_under_a_name_and_deleted_after_asking(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let (shell, cx) = open_in(cx, dir.path());
    click(cx, "view-library");
    click(cx, "library-save");
    assert!(drawn(cx, "prompt"), "the name is asked for");
    // The name is selected: typing replaces it. Keys do not reach the song meanwhile.
    cx.simulate_input("bad/name");
    key(cx, "enter");
    assert!(
        drawn(cx, "prompt"),
        "a name that is no file name is refused"
    );
    key(cx, SELECT_ALL);
    cx.simulate_input("Mine");
    key(cx, "enter");
    assert!(!drawn(cx, "prompt"));
    let saved: Vec<_> = std::fs::read_dir(dir.path().join("settings/patches"))
        .expect("the patches")
        .filter_map(Result::ok)
        .collect();
    assert_eq!(saved.len(), 1);
    // Delete… asks, Cancel keeps it, Delete removes it.
    click(cx, "library-delete");
    assert!(drawn(cx, "prompt"));
    click(cx, "prompt-cancel");
    assert!(saved[0].path().exists());
    click(cx, "library-delete");
    click(cx, "prompt-delete");
    assert!(!saved[0].path().exists());
}

#[gpui::test]
fn the_loop_browser_lists_searches_and_narrows_a_folder(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    write_loop(&dir.path().join("Funk Bass.caf"), "Bass", "Funk", false);
    write_loop(&dir.path().join("Urban Beat.caf"), "Drums", "Urban", false);
    write_wav(&dir.path().join("plain.wav"));
    let (shell, cx) = open_in(cx, dir.path());
    click(cx, "loops");
    assert_eq!(read(&shell, cx, |s| s.ui.browser.open), Some(Tab::Loops));
    wait(cx, "the loops", |cx| {
        shell.read_with(cx, |s, _| s.shown_loops().len()) == 3
    });
    assert!(drawn(cx, "loop-browser"));
    type_in(cx, "loops-search", "bass");
    assert_eq!(
        shell.read_with(cx, |s, _| s.shown_loops()),
        ["Funk Bass.caf"]
    );
    // Cmd+A and Delete clear the field again.
    key(cx, SELECT_ALL);
    key(cx, "backspace");
    assert_eq!(shell.read_with(cx, |s, _| s.shown_loops().len()), 3);
    click(cx, "loops-tab-genre");
    click(cx, "loop-word:Urban");
    assert_eq!(
        shell.read_with(cx, |s, _| s.shown_loops()),
        ["Urban Beat.caf"]
    );
    click(cx, "loops-tab-instrument");
    click(cx, "loop-word:Bass");
    assert!(shell.read_with(cx, |s, _| s.shown_loops()).is_empty());
    click(cx, "loops-reset");
    assert_eq!(shell.read_with(cx, |s, _| s.shown_loops().len()), 3);
}

#[gpui::test]
fn a_loop_is_previewed_added_at_the_playhead_and_dragged_onto_a_track(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    write_loop(&dir.path().join("Beat.caf"), "Drums", "Urban", false);
    write_loop(&dir.path().join("Keys.caf"), "Keyboards", "Urban", true);
    // Matching a loop to the project is done on a thread that wakes the window.
    cx.executor().allow_parking();
    let (shell, cx) = open_in(cx, dir.path());
    click(cx, "loops");
    wait(cx, "the loops", |cx| {
        shell.read_with(cx, |s, _| s.shown_loops().len()) == 2
    });
    // Without an audio device a click cannot play, and changes nothing in the song.
    click(cx, "loop:0");
    assert_eq!(undo_steps(&shell, cx), 0);
    change(&shell, cx, |s| s.project.position_beats = 8.0);
    double_click(cx, "loop:0");
    wait(cx, "the loop", |cx| tracks(&shell, cx).len() == 2);
    assert_eq!(tracks(&shell, cx)[1], (TrackKind::Audio, 1));
    let start = read(&shell, cx, |s| s.project.tracks[1].regions[0].start_bar);
    assert_eq!(start, 3.0, "at the playhead");
    // The green loop dragged under the last track makes an instrument track.
    let below = lane(cx, 4.0, 3.0);
    drag_to(cx, "loop:1", below);
    wait(cx, "the instrument loop", |cx| {
        tracks(&shell, cx).len() == 3
    });
    let made = tracks(&shell, cx);
    assert_eq!(made[2], (TrackKind::Instrument, 1), "{made:?}");
    // The blue one dragged onto the first audio track lands on it, at the bar there.
    let on_first = lane(cx, 4.0, 0.0);
    drag_to(cx, "loop:0", on_first);
    wait(cx, "the dragged loop", |cx| tracks(&shell, cx)[0].1 == 1);
    assert_eq!(tracks(&shell, cx).len(), 3);
    let start = read(&shell, cx, |s| s.project.tracks[0].regions[0].start_bar);
    assert_eq!(start, 1.0);
}

#[gpui::test]
fn escape_lets_go_of_a_dragged_loop(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    write_loop(&dir.path().join("Beat.caf"), "Drums", "Urban", false);
    let (shell, cx) = open_in(cx, dir.path());
    click(cx, "loops");
    wait(cx, "the loops", |cx| {
        shell.read_with(cx, |s, _| s.shown_loops().len()) == 1
    });
    let from = center(cx, "loop:0");
    let to = lane(cx, 40.0, 0.0);
    let none = gpui::Modifiers::none();
    cx.simulate_mouse_down(from, gpui::MouseButton::Left, none);
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, none);
    cx.run_until_parked();
    assert!(cx.update(|_, cx| cx.has_active_drag()));
    key(cx, "escape");
    assert!(!cx.update(|_, cx| cx.has_active_drag()));
    cx.simulate_mouse_up(to, gpui::MouseButton::Left, none);
    cx.run_until_parked();
    assert_eq!(tracks(&shell, cx), [(TrackKind::Audio, 0)]);
}

#[gpui::test]
fn choose_folder_lists_the_loops_of_another_folder(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let other = dir.path().join("more");
    std::fs::create_dir(&other).expect("a folder");
    write_wav(&other.join("one.wav"));
    write_wav(&other.join("two.wav"));
    let (shell, cx) = open_in(cx, dir.path());
    let asked = dialogs(&shell, cx);
    click(cx, "loops");
    asked.borrow_mut().answers.push(other.clone());
    click(cx, "loops-folder");
    wait(cx, "the other folder", |cx| {
        shell.read_with(cx, |s, _| s.shown_loops()) == ["one.wav", "two.wav"]
    });
    let kept = std::fs::read_to_string(dir.path().join("settings/loop-folder"));
    assert_eq!(kept.expect("remembered"), other.display().to_string());
}

/// A folder with a folder in it, two sounds and a file that is not one.
fn a_tree(dir: &Path) {
    std::fs::create_dir(dir).expect("a folder");
    std::fs::create_dir(dir.join("Sub")).expect("a folder");
    write_wav(&dir.join("Sub/inner.wav"));
    write_wav(&dir.join("kick.wav"));
    std::fs::write(dir.join("big.wav"), vec![0_u8; 40_000]).expect("written");
    std::fs::write(dir.join("notes.txt"), "hello").expect("written");
}

/// The File Browser on `music`, with the settings in `dir`.
fn open_files<'a>(
    cx: &'a mut TestAppContext,
    dir: &Path,
    music: &Path,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    let (shell, cx) = open_in(cx, dir);
    click(cx, "browsers");
    change(&shell, cx, |s| s.ui.browser.files.go(music.to_path_buf()));
    wait(cx, "the folder", |cx| {
        shell.read_with(cx, |s, _| s.shown_files().contains(&"kick.wav".into()))
    });
    (shell, cx)
}

fn files(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    let shown = shell.read_with(cx, |s, _| s.shown_files());
    shown.iter().map(ToString::to_string).collect()
}

#[gpui::test]
fn the_file_browser_walks_folders_and_sorts(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let music = dir.path().join("music");
    a_tree(&music);
    // Importing reads on threads that wake the window.
    cx.executor().allow_parking();
    let (shell, cx) = open_files(cx, dir.path(), &music);
    let names = files(&shell, cx);
    assert!(!names.contains(&"notes.txt".to_string()), "{names:?}");
    assert_eq!(names[0], "Sub", "folders first");
    click(cx, "files-by-size");
    assert_eq!(read(&shell, cx, |s| s.ui.browser.files.sort), Sort::Size);
    wait(cx, "the sorted folder", |cx| files(&shell, cx).len() >= 3);
    let big = files(&shell, cx);
    let at = |name: &str| big.iter().position(|n| n == name);
    assert!(at("big.wav") < at("kick.wav"), "{big:?}");
    // A click opens a folder; Back and the folder above go out again.
    click(cx, "file:0");
    wait(cx, "the folder", |cx| files(&shell, cx) == ["inner.wav"]);
    click(cx, "files-back");
    wait(cx, "back", |cx| {
        files(&shell, cx).contains(&"kick.wav".into())
    });
    click(cx, "file:0");
    wait(cx, "the folder", |cx| files(&shell, cx) == ["inner.wav"]);
    click(cx, "files-up");
    wait(cx, "up", |cx| {
        files(&shell, cx).contains(&"kick.wav".into())
    });
    type_in(cx, "files-search", "kic");
    assert_eq!(files(&shell, cx), ["kick.wav"]);
}

#[gpui::test]
fn a_file_is_added_with_a_double_click_or_dragged_onto_the_lanes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    let music = dir.path().join("music");
    a_tree(&music);
    // Importing reads on threads that wake the window.
    cx.executor().allow_parking();
    let (shell, cx) = open_files(cx, dir.path(), &music);
    let row = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        let at = files(shell, cx).iter().position(|n| n == "kick.wav");
        format!("file:{}", at.expect("listed"))
    };
    let kick = row(&shell, cx);
    click(cx, &kick);
    assert_eq!(
        tracks(&shell, cx),
        [(TrackKind::Audio, 0)],
        "one click only plays"
    );
    double_click(cx, &kick);
    wait(cx, "the file", |cx| {
        tracks(&shell, cx).iter().map(|t| t.1).sum::<usize>() == 1
    });
    let before: usize = tracks(&shell, cx).iter().map(|t| t.1).sum();
    let below = lane(cx, 4.0, 4.0);
    let kick = row(&shell, cx);
    drag_to(cx, &kick, below);
    wait(cx, "the dragged file", |cx| {
        tracks(&shell, cx).iter().map(|t| t.1).sum::<usize>() == before + 1
    });
    assert!(
        music.join("kick.wav").exists(),
        "the file stays where it was"
    );
}

#[gpui::test]
fn a_long_folder_builds_only_the_rows_in_view(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("a folder");
    for i in 0..3_000 {
        std::fs::write(dir.path().join(format!("loop {i:05}.wav")), b"").expect("written");
    }
    let (shell, cx) = open_in(cx, dir.path());
    click(cx, "loops");
    wait(cx, "the folder", |cx| {
        shell.read_with(cx, |s, _| s.shown_loops().len()) == 3_000
    });
    assert!(drawn(cx, "loop:0"));
    assert!(!drawn(cx, "loop:500"), "far below the window");
}
