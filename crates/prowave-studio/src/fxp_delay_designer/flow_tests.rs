
use super::*;

#[test]
fn the_views_go_both_ways_and_the_time_line_fits() {
    for view in VIEWS {
        let mut t = Tap::default();
        view.set_height(&mut t, 0.75);
        assert!((view.height_of(&t) - 0.75).abs() < 0.02, "{view:?}");
    }
    assert_eq!(span_ms(&[]), 1_000.0);
    let late = Tap {
        time_ms: 4_000.0,
        ..Tap::default()
    };
    assert_eq!(span_ms(&[late]), 5_000.0);
}
