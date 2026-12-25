use super::*;
use crate::model::Note;
use crate::ViewState;

fn song() -> Project {
    let mut p = Project::empty();
    let mut region = Region {
        name: "r".into(),
        start_bar: 2.0,
        len_bars: 1.0,
        notes: vec![Note {
            start: 0.0,
            len: 1.0,
            pitch: 60,
            vel: 100,
            ..Default::default()
        }],
        controls: Vec::new(),
        folder: None,
        audio: None,
        params: Default::default(),
        auto: Default::default(),
        generated: None,
        aria: None,
        extra: Default::default(),
    };
    p.tracks[0].regions = vec![region.clone()];
    p.tracks[0].name = "Keys".into();
    p.tracks[0].volume_db = -6.0;
    p.tracks[0].pan = 0.5;
    let t = p.add_track(TrackKind::Instrument);
    region.start_bar = 1.0;
    p.tracks[t].regions = vec![region];
    p.selected_track = 0;
    p
}

#[test]
fn a_track_changed_meanwhile_is_left_alone() {
    let (mut p, s) = (song(), ViewState::new());
    let plan = Plan {
        options: options_for(&p, &[0]),
        tracks: vec![Planned {
            index: 0,
            name: "Keys".into(),
            regions: Vec::new(),
            start_beat: 0.0,
        }],
    };
    assert_eq!(selected(&p, &s), [0]);
    let files = [PathBuf::from("/nowhere.wav")];
    assert!(place(&mut p, &plan, &files, &Waker::default()).is_err());
    assert_eq!(p.tracks.len(), 2);
}
