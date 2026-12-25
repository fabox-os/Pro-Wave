use super::*;
use crate::ViewState;

#[test]
fn apply_changes_the_selected_notes_or_all_and_tells_the_engine() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    let before: Vec<u8> = p.tracks[0].regions[0]
        .notes
        .iter()
        .map(|n| n.pitch)
        .collect();
    let rev = p.song_rev;
    s.transform.open_with(Some(Preset::Transpose));
    // Two notes selected: only they move.
    s.piano.selected = vec![0, 2];
    apply_to(&mut p, &mut s, 0, 0);
    let after: Vec<u8> = p.tracks[0].regions[0]
        .notes
        .iter()
        .map(|n| n.pitch)
        .collect();
    for (i, (a, b)) in before.iter().zip(&after).enumerate() {
        let moved = matches!(i, 0 | 2);
        assert_eq!(*b, if moved { (*a + 12).min(127) } else { *a }, "note {i}");
    }
    assert!(p.song_rev > rev);
    assert!(
        s.status.as_deref().is_some_and(|t| t.starts_with('2')),
        "{:?}",
        s.status
    );
    // None selected: all of them.
    s.piano.selected.clear();
    apply_to(&mut p, &mut s, 0, 0);
    assert!(s.status.as_deref().is_some_and(|t| !t.starts_with('0')));
    // A transform that changes nothing leaves the song alone.
    s.transform.t = Transform::default();
    let rev = p.song_rev;
    apply_to(&mut p, &mut s, 0, 0);
    assert_eq!(p.song_rev, rev);
}

#[test]
fn stretching_notes_lengthens_the_region() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    let bars = p.tracks[0].regions[0].len_bars;
    s.transform.open_with(Some(Preset::HalfSpeed));
    apply_to(&mut p, &mut s, 0, 0);
    let r = &p.tracks[0].regions[0];
    let end = r
        .notes
        .iter()
        .map(|n| n.start + n.len)
        .fold(0.0f32, f32::max);
    assert!(r.len_bars > bars && f64::from(end) <= p.region_len_beats(r) + 1e-3);
}

#[test]
fn preset_names_exist() {
    for p in Preset::ALL {
        assert!(!preset_name(p).is_empty());
    }
}
