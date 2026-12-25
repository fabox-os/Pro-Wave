
use super::*;

fn bars(b: f64) -> f64 {
    (b / 4.0).round() * 4.0
}

fn p() -> Project {
    let mut p = Project::empty();
    p.cycle_start = 8.0;
    p.cycle_end = 16.0;
    p
}

#[test]
fn a_press_on_the_edges_the_middle_or_outside_begins_the_right_drag() {
    let p = p();
    // The band is drawn from x 80 to x 160 (10 points a beat).
    let at = |x: f32| grab_at(&p, x, f64::from(x) / 10.0, 80.0, 160.0, &bars);
    assert!(matches!(at(82.0), Grab::Left { end } if end == 16.0));
    assert!(matches!(at(158.0), Grab::Right { start } if start == 8.0));
    assert!(matches!(at(120.0), Grab::Move { from, .. } if (from - 12.0).abs() < 1e-9));
    assert!(matches!(at(30.0), Grab::New { anchor } if anchor == 4.0));
    // A band too narrow to have edges and a middle gives the middle to a press inside it.
    let mut q = p.clone();
    q.cycle_end = 8.5;
    assert!(matches!(
        grab_at(&q, 84.0, 8.4, 80.0, 85.0, &bars),
        Grab::Left { .. } | Grab::Move { .. } | Grab::Right { .. }
    ));
}

#[test]
fn dragging_moves_resizes_or_draws_and_never_makes_an_empty_cycle() {
    let grab = Grab::Move {
        from: 12.0,
        start: 8.0,
        end: 16.0,
    };
    // Moved 5 beats right and snapped to the bar: 8 + 5 = 13 -> 12, so the length stays 8.
    assert_eq!(drag_to(grab, 17.0, &bars), Some((12.0, 20.0)));
    // Never before the start of the song.
    assert_eq!(drag_to(grab, -40.0, &bars), Some((0.0, 8.0)));
    assert_eq!(
        drag_to(Grab::Left { end: 16.0 }, 3.0, &bars),
        Some((4.0, 16.0))
    );
    assert_eq!(
        drag_to(Grab::Right { start: 8.0 }, 30.0, &bars),
        Some((8.0, 32.0))
    );
    // A drag that crosses the other locator swaps them.
    assert_eq!(
        drag_to(Grab::Left { end: 16.0 }, 24.0, &bars),
        Some((16.0, 24.0))
    );
    assert_eq!(
        drag_to(Grab::New { anchor: 8.0 }, 1.0, &bars),
        Some((0.0, 8.0))
    );
    // Nothing: both locators would be at the same place.
    assert_eq!(drag_to(Grab::New { anchor: 8.0 }, 9.0, &bars), None);
    assert_eq!(drag_to(Grab::Right { start: 8.0 }, 8.5, &bars), None);
}

#[test]
fn move_locators_by_cycle_length_goes_forward_and_back_but_not_before_the_start() {
    let mut p = p();
    move_by_length(&mut p, true);
    assert_eq!((p.cycle_start, p.cycle_end), (16.0, 24.0));
    move_by_length(&mut p, false);
    move_by_length(&mut p, false);
    assert_eq!((p.cycle_start, p.cycle_end), (0.0, 8.0));
    assert!(!can_move_back(&p), "at the start");
    move_by_length(&mut p, false);
    assert_eq!((p.cycle_start, p.cycle_end), (0.0, 8.0), "stays");
    p.cycle_end = 0.0;
    assert!(!can_move_back(&p));
    let before = (p.cycle_start, p.cycle_end);
    move_by_length(&mut p, true);
    assert_eq!(
        (p.cycle_start, p.cycle_end),
        before,
        "an empty cycle has no length"
    );
}
