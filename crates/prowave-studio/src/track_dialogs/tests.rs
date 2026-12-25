use super::*;
use crate::track_icons::IconKind;

#[test]
fn every_colour_and_icon_has_a_distinct_choice() {
    for (i, a) in TRACK_COLORS.iter().enumerate() {
        assert!(
            TRACK_COLORS[i + 1..].iter().all(|b| b != a),
            "{a:?} repeats"
        );
    }
    for (i, a) in IconKind::ALL.iter().enumerate() {
        assert!(IconKind::ALL[i + 1..].iter().all(|b| b != a));
        assert_eq!(IconKind::from_name(a.name()), Some(*a));
    }
    assert_eq!(IconKind::from_name("nope"), None);
}

#[test]
fn every_header_part_has_a_name_that_round_trips() {
    for part in HeaderPart::ALL {
        assert_eq!(HeaderPart::from_name(part.name()), Some(part));
    }
    assert_eq!(HeaderPart::from_name("nope"), None);
}

#[test]
fn rename_trims_limits_and_refuses_an_empty_name() {
    let mut p = Project::demo();
    assert!(rename_track(&mut p, 0, "  Lead Vox  "));
    assert_eq!(p.tracks[0].name, "Lead Vox");
    assert!(!rename_track(&mut p, 0, "   "), "blank");
    assert_eq!(p.tracks[0].name, "Lead Vox");
    assert!(!rename_track(&mut p, 999, "x"), "no such track");
    let long = "é".repeat(MAX_TRACK_NAME + 10);
    assert!(rename_track(&mut p, 1, &long));
    assert_eq!(p.tracks[1].name.chars().count(), MAX_TRACK_NAME);
}

#[test]
fn hiding_and_showing_a_header_part_is_undone_by_showing_it_again() {
    let mut p = Project::demo();
    set_header_part(&mut p, HeaderPart::Pan, false);
    set_header_part(&mut p, HeaderPart::Pan, false);
    assert_eq!(p.header_hidden, vec![HeaderPart::Pan], "no duplicates");
    set_header_part(&mut p, HeaderPart::Pan, true);
    assert!(p.header_hidden.is_empty());
}

#[test]
fn the_menu_opens_the_right_window_for_the_selected_track() {
    let mut p = Project::demo();
    p.selected_track = 1;
    let name = p.tracks[1].name.clone();
    assert_eq!(
        open_for("Rename Track", &p),
        Some(TrackDialog::Rename { track: 1, name })
    );
    assert_eq!(
        open_for("Assign Track Color…", &p),
        Some(TrackDialog::Color { track: 1 })
    );
    assert_eq!(
        open_for("Assign Track Icon…", &p),
        Some(TrackDialog::Icon { track: 1 })
    );
    assert_eq!(
        open_for("Configure Track Header…", &p),
        Some(TrackDialog::Header)
    );
    assert_eq!(open_for("Cut", &p), None);
    // No track selected (past the end): the track dialogs do not open.
    p.selected_track = 999;
    assert_eq!(open_for("Assign Track Color…", &p), None);
    assert_eq!(open_for("Rename Track", &p), None);
}
