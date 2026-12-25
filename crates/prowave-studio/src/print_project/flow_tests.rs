use super::*;
use crate::print_score;
use crate::ViewState;

use std::process::Command;

#[test]
fn a_print_command_that_fails_says_why() {
    let done = run(Command::new("/nonexistent/lp")).recv().unwrap();
    assert!(done.unwrap_err().contains("nonexistent"));
}

#[test]
fn print_offers_a_document_of_the_arrangement_and_the_score() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    crate::menus::apply("Print", &mut p, &mut s);
    assert!(s.file_menu.print.is_open());

    let arrangement = document(
        &p,
        Parts {
            arrangement: true,
            score: false,
        },
    )
    .unwrap();
    let text = crate::pdf::test_support::check(&arrangement);
    assert!(text.contains(&format!("({})", p.name)));
    let path = dir.path().join("song.pdf");
    save(&mut s, &arrangement, path.clone());
    assert_eq!(std::fs::read(&path).unwrap(), arrangement);

    // A track with notes adds score pages.
    p.selected_track = p
        .tracks
        .iter()
        .enumerate()
        .find(|(i, _)| print_score::has_notes(&p, *i))
        .map(|(i, _)| i)
        .unwrap();
    let both = document(
        &p,
        Parts {
            arrangement: true,
            score: true,
        },
    )
    .unwrap();
    assert!(both.len() > arrangement.len());
    let nothing = Parts {
        arrangement: false,
        score: false,
    };
    assert_eq!(document(&p, nothing), None);
}
