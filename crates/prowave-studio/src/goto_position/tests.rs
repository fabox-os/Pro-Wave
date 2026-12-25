
use super::*;

#[test]
fn a_position_reads_back_what_the_display_shows() {
    let mut p = Project::empty();
    p.set_signature_from(3, (6, 8));
    for beat in [0.0, 1.0, 5.25, 8.0, 9.5, 12.0 + 1.0 / 960.0, 33.75] {
        let (bar, b, div, tick) = p.bbdt(beat);
        let text = format!("{bar} {b} {div} {tick}");
        let back = parse_position(&p, &text).unwrap();
        assert!((back - beat).abs() < 1e-6, "{text}: {back} != {beat}");
    }
    assert_eq!(parse_position(&p, "2"), Some(4.0));
    assert_eq!(parse_position(&p, "1.3"), Some(2.0));
    for bad in ["", "0", "1 0", "x", "1 1 1 1 1", "-2", "999999999"] {
        assert_eq!(parse_position(&p, bad), None, "{bad}");
    }
}

#[test]
fn a_time_goes_through_the_tempo() {
    let mut p = Project::empty();
    p.tempo = 120.0;
    p.smpte_start = [1, 0, 0, 0];
    assert_eq!(p.timecode_at(0.0), "01:00:00:00.00");
    let at = |t: &str| parse_time(&p, t).unwrap();
    assert!((at("01:00:02") - 4.0).abs() < 1e-6, "2 s is a bar at 120");
    assert_eq!(at("00:59:00"), 0.0, "before the start of the project");
    for beat in [0.0, 7.0, 42.5] {
        let shown = p.timecode_at(beat);
        assert!((at(&shown) - beat).abs() < 2e-3, "{beat}");
    }
    for bad in ["", "25", "0:61", "0:0:0:0:80", "1:a"] {
        assert_eq!(parse_time(&p, bad), None, "{bad}");
    }
}
