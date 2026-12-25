use super::*;
use crate::drum_kit::DrumsUse;
use crate::model::Insert;
use prowave_engine::FxKind;

fn project() -> Project {
    let mut p = Project::empty();
    p.tracks[0].kind = TrackKind::Instrument;
    p.tracks[0].drums = Some(DrumsUse::new());
    p.sync_pad_tracks();
    p.tracks[1].inserts = vec![Insert::new(FxKind::Gate), Insert::new(FxKind::Delay)];
    p
}

#[test]
fn a_closed_stack_shows_the_main_strip_and_an_open_one_the_pads_too() {
    let mut p = project();
    let v = MixerView::default();
    let shown = |p: &Project| {
        strip_keys(p, &v)
            .into_iter()
            .filter(|k| matches!(k, StripKey::Track(_)))
            .count()
    };
    let all = p.tracks.len();
    let pads = p.pad_tracks(0).count();
    assert!(pads > 30, "{pads}");
    assert_eq!(shown(&p), all - pads);
    p.tracks[0].folded = false;
    assert_eq!(shown(&p), all);
}
