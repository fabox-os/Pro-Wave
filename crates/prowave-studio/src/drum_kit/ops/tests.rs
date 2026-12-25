use super::*;
use crate::piano_roll::Audition;
use crate::ViewState;

fn kit_project() -> (Project, ViewState) {
    let mut p = Project::empty();
    let t = p.add_track(crate::model::TrackKind::Instrument);
    p.set_drums(t, DrumsUse::new());
    p.selected_track = t;
    (p, ViewState::new())
}

fn pad(p: &mut Project, s: &mut ViewState) -> PadUse {
    let t = target(p, s).unwrap();
    p.tracks[t].drums.as_ref().unwrap().pads[s.drum_pad].clone()
}

#[test]
fn pads_are_stepped_grouped_muted_cleared_and_resampled() {
    let (mut p, mut s) = kit_project();
    select_step(&mut p, &mut s, false);
    assert_eq!(s.drum_pad, PADS - 1);
    select_step(&mut p, &mut s, true);
    assert_eq!(s.drum_pad, 0);
    exclusive_group(&mut p, &mut s, 3);
    assert_eq!(pad(&mut p, &mut s).settings.choke, 3);
    toggle(&mut p, &mut s, false);
    let kit = target(&mut p, &mut s).unwrap();
    let t = p.pad_track(kit, 0).unwrap();
    assert!(p.tracks[t].mute);
    resample(&mut p, &mut s);
    let sampled = pad(&mut p, &mut s);
    let path = sampled.sample().expect("the pad has a sample now");
    let audio = prowave_engine::AudioFile::open(path).unwrap();
    assert!(audio.frames > 1_000, "the kick was recorded");
    clear(&mut p, &mut s);
    assert_eq!(pad(&mut p, &mut s).settings.kind, PadKind::Empty);
}

#[test]
fn preview_plays_and_lets_go() {
    let (mut p, mut s) = kit_project();
    preview(&mut p, &mut s);
    assert!(matches!(
        s.audition.last(),
        Some(Audition::On { pitch: 36, .. })
    ));
    assert!(end_preview(&mut s, 0.0), "still sounding");
    stop_preview(&mut s);
    assert!(matches!(
        s.audition.last(),
        Some(Audition::Off { pitch: 36 })
    ));
}
