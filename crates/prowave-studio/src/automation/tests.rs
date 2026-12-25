use super::*;
use crate::model::AutoPoint;
use crate::model::Project;
use crate::model::{AutoMode, AutoTarget};
use prowave_engine::FxKind;

fn project() -> Project {
    let mut p = Project::empty();
    p.tracks[0].auto.mode = AutoMode::Touch;
    p
}

#[test]
fn a_send_lane_moves_the_send_knob_like_the_other_controls() {
    let mut p = project();
    let target = AutoTarget::Send { slot: 0 };
    p.tracks[0].sends = vec![crate::model::SendSlot {
        bus: Some(3),
        level: 0.2,
        pre: false,
        tap: Default::default(),
    }];
    assert_eq!(current(&p.tracks[0], target), 0.2);
    moved(&mut p.tracks[0], target, 0.7);
    assert_eq!(p.tracks[0].sends[0].level, 0.7);
    assert_eq!(value_text(&p.tracks[0], target, 0.7), "70 %");
    assert_eq!(lane_label(&p.tracks[0], target), "Send 1");
    p.tracks[0].auto.mode = AutoMode::Read;
    p.tracks[0].auto.set_point(target, 0.0, 0.9);
    assert_eq!(shown_value(&p.tracks[0], target, 1.0), 0.9);
    assert!(!editable(&p.tracks[0], target), "the lane plays it");
    // A send slot that was taken away has no lane name.
    p.tracks[0].sends.clear();
    assert_eq!(lane_label(&p.tracks[0], target), "?");
}

#[test]
fn touch_writes_while_held_and_returns_to_the_lane() {
    let mut p = project();
    p.tracks[0].auto.set_point(AutoTarget::Volume, 0.0, -6.0);
    p.tracks[0].auto.set_point(AutoTarget::Volume, 100.0, -6.0);
    p.playing = true;
    p.position_beats = 8.0;
    // Nothing held: the strip plays the lane and tick writes nothing.
    tick(&mut p);
    assert_eq!(p.tracks[0].auto.volume.len(), 2);
    assert_eq!(shown_value(&p.tracks[0], AutoTarget::Volume, 8.0), -6.0);
    // The fader is touched and pulled down while playing.
    moved(&mut p.tracks[0], AutoTarget::Volume, -20.0);
    assert_eq!(p.tracks[0].auto.held, Some(AutoTarget::Volume));
    for k in 0..8 {
        p.position_beats = 8.0 + k as f64 * 0.25;
        tick(&mut p);
    }
    released(&mut p.tracks[0], AutoTarget::Volume, p.position_beats, true);
    assert_eq!(p.tracks[0].auto.held, None);
    let written: Vec<_> = p.tracks[0]
        .auto
        .volume
        .iter()
        .filter(|pt| (8.0..=10.0).contains(&pt.beat))
        .collect();
    assert!(written.len() >= 8 && written.iter().all(|pt| pt.value == -20.0));
    // Before and after the written stretch the old lane remains.
    assert_eq!(p.tracks[0].auto.volume[0], AutoPoint::new(0.0, -6.0));
    assert_eq!(
        p.tracks[0].auto.volume.last().copied(),
        Some(AutoPoint::new(100.0, -6.0))
    );
    // The lane plays again once the control is let go: it climbs back to the old value.
    assert_eq!(shown_value(&p.tracks[0], AutoTarget::Volume, 100.0), -6.0);
    assert!(shown_value(&p.tracks[0], AutoTarget::Volume, 50.0) < -6.0);
}

#[test]
fn write_overwrites_the_passed_stretch_and_latch_stops_with_playback() {
    let mut p = project();
    p.tracks[0].auto.mode = AutoMode::Write;
    p.tracks[0].auto.set_point(AutoTarget::Volume, 4.5, 0.0);
    p.tracks[0].volume_db = -12.0;
    p.playing = true;
    for k in 0..12 {
        p.position_beats = 4.0 + k as f64 * 0.25;
        tick(&mut p);
    }
    // The old point at 4.5 lies inside the written stretch and is gone.
    assert!(p.tracks[0].auto.volume.iter().all(|pt| pt.value == -12.0));
    assert!(p.tracks[0].auto.volume.len() >= 6);
    // Write mode is not played back, so the fader shows its own value.
    assert_eq!(shown_value(&p.tracks[0], AutoTarget::Volume, 5.0), -12.0);
    // Latch: held after a touch, still writing after the release, cleared by stop.
    set_mode(&mut p.tracks[0], AutoMode::Latch, 6.0);
    moved(&mut p.tracks[0], AutoTarget::Pan, 0.5);
    released(&mut p.tracks[0], AutoTarget::Pan, 6.0, true);
    assert_eq!(p.tracks[0].auto.held, Some(AutoTarget::Pan));
    p.position_beats = 6.0;
    tick(&mut p);
    assert!(!p.tracks[0].auto.pan.is_empty());
    p.playing = false;
    tick(&mut p);
    assert_eq!(p.tracks[0].auto.held, None);
}

#[test]
fn leaving_read_keeps_the_value_and_read_locks_the_control() {
    let mut p = project();
    let t = &mut p.tracks[0];
    t.auto.mode = AutoMode::Read;
    assert!(editable(t, AutoTarget::Volume), "no lane yet: free");
    t.auto.set_point(AutoTarget::Volume, 0.0, -9.0);
    assert!(!editable(t, AutoTarget::Volume));
    assert!(editable(t, AutoTarget::Pan));
    set_mode(t, AutoMode::Off, 3.0);
    assert_eq!(t.volume_db, -9.0);
    assert!(editable(t, AutoTarget::Volume));
    assert_eq!(shown_value(t, AutoTarget::Volume, 3.0), -9.0);
}

#[test]
fn points_stay_sorted_in_range_and_bounded() {
    let mut a = crate::model::Automation::default();
    a.set_point(AutoTarget::Volume, 4.0, 3.0);
    a.set_point(AutoTarget::Volume, 2.0, -500.0);
    a.set_point(AutoTarget::Volume, 4.0, -3.0);
    a.set_point(AutoTarget::Volume, f64::NAN, 0.0);
    a.set_point(AutoTarget::Pan, 1.0, 7.0);
    assert_eq!(
        a.volume,
        [AutoPoint::new(2.0, -60.0), AutoPoint::new(4.0, -3.0)]
    );
    assert_eq!(a.pan, [AutoPoint::new(1.0, 1.0)]);
    let t = Project::empty().tracks.remove(0);
    assert_eq!(value_text(&t, AutoTarget::Pan, 0.0), "C");
    assert_eq!(value_text(&t, AutoTarget::Pan, -0.5), "L 32");
    assert_eq!(value_text(&t, AutoTarget::Volume, -3.25), "-3.2 dB");
    for target in [AutoTarget::Volume, AutoTarget::Pan] {
        let (lo, hi) = crate::model::Automation::range(target);
        assert!((value_of(target, frac_of(target, lo)) - lo).abs() < 0.5);
        assert!((value_of(target, frac_of(target, hi)) - hi).abs() < 0.5);
    }
}

#[test]
fn effect_parameters_are_written_played_and_follow_their_effects() {
    let mut p = project();
    let t = &mut p.tracks[0];
    t.inserts = vec![
        crate::model::Insert::new(FxKind::Compressor),
        crate::model::Insert::new(FxKind::ChannelEq),
    ];
    let thr = AutoTarget::Fx { slot: 0, param: 0 };
    // Touch the Threshold slider while playing: its value is written as a position.
    p.playing = true;
    p.position_beats = 2.0;
    moved(&mut p.tracks[0], thr, -30.0);
    assert_eq!(p.tracks[0].auto.held, Some(thr));
    assert_eq!(p.tracks[0].inserts[0].params[0], -30.0);
    tick(&mut p);
    released(&mut p.tracks[0], thr, 2.5, true);
    let lane = p.tracks[0].auto.lane(thr).to_vec();
    assert!(!lane.is_empty());
    // -30 dB in -60..0 is half way.
    assert!((lane[0].value - 0.5).abs() < 1e-5, "{}", lane[0].value);
    assert_eq!(p.tracks[0].auto.fx.len(), 1);
    // Played back: the slider shows the lane's value in dB.
    p.tracks[0].auto.mode = AutoMode::Read;
    let v = shown_value(&p.tracks[0], thr, 3.0);
    assert!((natural(&p.tracks[0], thr, v) + 30.0).abs() < 1e-3);
    assert_eq!(value_text(&p.tracks[0], thr, v), "-30.0 dB");
    assert_eq!(lane_label(&p.tracks[0], thr), "Compressor · Threshold");
    assert!(!editable(&p.tracks[0], thr));
    // Leaving Read keeps the value the lane had.
    p.tracks[0].inserts[0].params[0] = -10.0;
    set_mode(&mut p.tracks[0], AutoMode::Off, 3.0);
    assert!((p.tracks[0].inserts[0].params[0] + 30.0).abs() < 1e-3);
    // Effects that move or go take their lanes with them.
    p.tracks[0]
        .auto
        .set_point(AutoTarget::Fx { slot: 1, param: 1 }, 1.0, 0.8);
    p.tracks[0].auto.insert_swapped(0, 1);
    assert!(!p.tracks[0]
        .auto
        .lane(AutoTarget::Fx { slot: 1, param: 0 })
        .is_empty());
    assert!(!p.tracks[0]
        .auto
        .lane(AutoTarget::Fx { slot: 0, param: 1 })
        .is_empty());
    p.tracks[0].auto.insert_removed(0);
    assert_eq!(p.tracks[0].auto.fx.len(), 1);
    assert_eq!(p.tracks[0].auto.fx[0].slot, 0, "the later effect moved up");
    p.tracks[0].auto.insert_replaced(0);
    assert!(p.tracks[0].auto.fx.is_empty());
    // A lane of an effect that is not there has no name and does not break anything.
    let gone = AutoTarget::Fx { slot: 9, param: 0 };
    assert_eq!(lane_label(&p.tracks[0], gone), "?");
    moved(&mut p.tracks[0], gone, 1.0);
    assert_eq!(current(&p.tracks[0], gone), 0.0);
}
