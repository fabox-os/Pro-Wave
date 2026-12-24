//! File > Print and File > Page Setup… through GPUI's test context, against real files. Nothing
//! is sent to a printer.

mod support;

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{Entity, Task, TestAppContext, VisualTestContext};
use prowave_document::model::{Note, Project, TrackKind};
use prowave_document::page_setup::Paper;
use prowave_gpui::shell::{PickFile, Shell};
use prowave_studio::session::Session;
use support::{change, choose, click, drawn, key, open_session, read, undo_steps};

fn song(notes: bool) -> Session {
    let mut p = Project::empty();
    p.name = "Song".into();
    p.tracks.clear();
    let t = p.add_track(TrackKind::Instrument);
    let r = p.add_midi_region(t, 0.0, 4.0).expect("a region");
    if notes {
        p.tracks[t].regions[r].notes = vec![Note {
            start: 0.0,
            len: 1.0,
            pitch: 72,
            vel: 90,
            ..Note::default()
        }];
    }
    p.selected_track = t;
    let mut session = Session::new(p, "test");
    session.ui.control_on = false;
    session.ui.show_library = false;
    session
}

fn pick(shell: &Entity<Shell>, cx: &mut VisualTestContext, id: &str) {
    shell.update_in(cx, |shell, window, cx| shell.pick(id, window, cx));
    cx.run_until_parked();
}

/// Makes the save dialog answer `answer`.
fn answer(shell: &Entity<Shell>, cx: &mut VisualTestContext, answer: Option<PathBuf>) {
    let pick: PickFile = Rc::new(move |_, _, _| Task::ready(answer.clone()));
    shell.update(cx, |shell, _| shell.set_file_dialogs(pick));
}

fn parts(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<(bool, bool)> {
    read(shell, cx, |s| {
        s.ui.file_menu
            .print
            .dialog
            .map(|p| (p.arrangement, p.score))
    })
}

#[gpui::test]
fn print_saves_the_arrangement_and_the_score_as_a_pdf(cx: &mut TestAppContext) {
    let (shell, cx) = open_session(cx, song(true), true);
    pick(&shell, cx, "Print");
    assert!(drawn(cx, "print"));
    assert_eq!(parts(&shell, cx), Some((true, false)));
    click(cx, "print-score");
    assert_eq!(parts(&shell, cx), Some((true, true)));
    // Unchecked, there is nothing to print.
    click(cx, "print-arrangement");
    click(cx, "print-score");
    assert_eq!(parts(&shell, cx), Some((false, false)));
    click(cx, "print-pdf");
    assert!(drawn(cx, "print"), "a button with nothing to do");
    click(cx, "print-score");
    assert_eq!(parts(&shell, cx), Some((false, true)));
    // Cancelled in the file dialog, the sheet stays.
    answer(&shell, cx, None);
    click(cx, "print-pdf");
    assert!(drawn(cx, "print"));
    let path = std::env::temp_dir().join(format!("prowave-gpui-print-{}.pdf", std::process::id()));
    answer(&shell, cx, Some(path.clone()));
    click(cx, "print-pdf");
    assert!(!drawn(cx, "print"));
    let pdf = std::fs::read(&path).expect("the PDF");
    let _ = std::fs::remove_file(&path);
    assert!(pdf.starts_with(b"%PDF-"), "{}", pdf.len());
}

#[gpui::test]
fn print_closes_with_escape_and_cancel_and_offers_no_empty_score(cx: &mut TestAppContext) {
    let (shell, cx) = open_session(cx, song(false), true);
    pick(&shell, cx, "Print");
    assert_eq!(parts(&shell, cx), Some((true, false)));
    click(cx, "print-score");
    assert_eq!(parts(&shell, cx), Some((true, false)), "no notes, no score");
    key(cx, "escape");
    assert!(!drawn(cx, "print"));
    pick(&shell, cx, "Print");
    click(cx, "print-cancel");
    assert!(!drawn(cx, "print"));
}

#[gpui::test]
fn page_setup_changes_the_page_only_on_ok(cx: &mut TestAppContext) {
    let (shell, cx) = open_session(cx, song(true), true);
    change(&shell, cx, |_| {});
    let before = read(&shell, cx, |s| s.project.page);
    assert!(before.paper == Paper::A4 && before.landscape);
    pick(&shell, cx, "Page Setup…");
    assert!(drawn(cx, "page-setup"));
    click(cx, "paper");
    choose(cx, &[Paper::Letter.name()]);
    click(cx, "portrait");
    click(cx, "page-cancel");
    assert!(!drawn(cx, "page-setup"));
    assert_eq!(read(&shell, cx, |s| s.project.page), before);
    pick(&shell, cx, "Page Setup…");
    let steps = undo_steps(&shell, cx);
    click(cx, "paper");
    choose(cx, &[Paper::Letter.name()]);
    click(cx, "portrait");
    click(cx, "page-ok");
    let after = read(&shell, cx, |s| s.project.page);
    assert!(after.paper == Paper::Letter && !after.landscape);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
}
