//! Tests of the MIDI Transform window.
use super::*;
use crate::ui_test::Harness;

#[test]
fn the_window_draws_for_every_operation_and_applies() {
    let mut p = Project::demo();
    let mut s = UiState::new();
    s.tracks.selected = Some((0, 0));
    s.transform.open_with(None);
    let mut h = Harness::new(700.0, 900.0);
    let before: Vec<_> = p.tracks[0].regions[0]
        .notes
        .iter()
        .map(|n| n.pitch)
        .collect();
    for preset in Preset::ALL {
        s.transform.open_with(Some(preset));
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
    }
    for t in [
        Transform {
            pitch_op: PitchOp::Set(60),
            velocity_op: VelocityOp::Scale(50),
            length_op: LengthOp::Set(1.0),
            position_op: PositionOp::Shift(0.5),
            channel_op: ChannelOp::Set(3),
            ..Transform::default()
        },
        Transform {
            pitch_op: PitchOp::Add(-3),
            velocity_op: VelocityOp::Randomize(9),
            length_op: LengthOp::Scale(70),
            position_op: PositionOp::Randomize(0.1),
            ..Transform::default()
        },
        Transform {
            pitch_op: PitchOp::Flip,
            velocity_op: VelocityOp::Limit(20, 90),
            length_op: LengthOp::AtLeast(0.5),
            position_op: PositionOp::Reverse,
            ..Transform::default()
        },
        Transform {
            pitch_op: PitchOp::Randomize(3),
            velocity_op: VelocityOp::Ramp(30, 110),
            length_op: LengthOp::AtMost(0.5),
            position_op: PositionOp::Scale(150),
            ..Transform::default()
        },
        Transform {
            velocity_op: VelocityOp::Add(-5),
            length_op: LengthOp::Legato,
            position_op: PositionOp::Quantize {
                grid: 0.5,
                strength: 80,
            },
            ..Transform::default()
        },
    ] {
        s.transform.t = t;
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
    }
    assert!(s.transform.open);
    assert_eq!(
        before,
        p.tracks[0].regions[0]
            .notes
            .iter()
            .map(|n| n.pitch)
            .collect::<Vec<_>>(),
        "drawing the window changes nothing"
    );
    // A generated region is not transformed.
    let t = p.add_track(crate::model::TrackKind::Drummer);
    let r = p.add_generated_region(t, true, 1.0).unwrap();
    s.tracks.selected = Some((t, r));
    h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
    s.transform.open = false;
    h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
}

#[test]
fn apply_changes_the_selected_notes_or_all_and_tells_the_engine() {
    let mut p = Project::demo();
    let mut s = UiState::new();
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
    let mut s = UiState::new();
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
