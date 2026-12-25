use crate::model::Project;
use crate::tracks_area::tools::zoom_into;
use crate::tracks_area::tools::{apply, Pending};
use crate::tracks_area::TracksView;

use crate::model::TrackKind;

#[test]
fn scissors_cut_once_or_into_equal_pieces() {
    let mut p = Project::empty();
    let t = p.add_track(TrackKind::Instrument);
    p.add_midi_region(t, 1.0, 4.0).unwrap();
    let mut v = TracksView::default();
    let mut status = None;
    let pending = Pending::Split {
        at: 4.0,
        targets: vec![(t, 0)],
        equal: true,
    };
    assert!(apply(pending, &mut p, &mut v, &mut status));
    let mut starts: Vec<f32> = p.tracks[t].regions.iter().map(|r| r.start_bar).collect();
    starts.sort_by(f32::total_cmp);
    assert_eq!(starts, [1.0, 2.0, 3.0, 4.0]);
    // Glue puts two of them back together.
    assert!(apply(Pending::Glue(t, 0), &mut p, &mut v, &mut status));
    assert_eq!(p.tracks[t].regions.len(), 3);
    assert_eq!(p.tracks[t].regions[0].len_bars, 2.0);
}

#[test]
fn zooming_into_a_rectangle_scales_and_scrolls_to_it() {
    let mut v = TracksView::default();
    (v.bar_w, v.row_h, v.scroll_x, v.scroll_y) = (100.0, 80.0, 0.0, 0.0);
    // The lanes and the rectangle dragged in them, as (x, y) and (width, height).
    zoom_into(&mut v, (400.0, 200.0), (100.0, 50.0), (100.0, 100.0));
    assert_eq!((v.bar_w, v.row_h), (400.0, 160.0));
    assert_eq!((v.scroll_x, v.scroll_y), (400.0, 100.0));
}
