use super::{make_audible, pair_name};
use crate::i18n::trf;
use crate::model::{Project, TrackKind};

#[test]
fn an_output_sent_to_a_bus_gets_its_aux_strip_once() {
    let mut p = Project::demo();
    let i = p.add_track(TrackKind::Instrument);
    let before = p.tracks[i].hosted_outputs.clone();
    p.tracks[i].hosted_outputs = vec![0, 41];
    let tracks = p.tracks.len();
    make_audible(&mut p, i, &before);
    assert_eq!(p.tracks.len(), tracks + 1);
    assert_eq!(p.selected_track, i);
    let aux = p.tracks.len() - 1;
    assert_eq!(
        (p.tracks[aux].kind, p.aux_bus_of(aux)),
        (TrackKind::Aux, 41)
    );
    let same = p.tracks[i].hosted_outputs.clone();
    make_audible(&mut p, i, &same);
    assert_eq!(p.tracks.len(), tracks + 1);
    assert_eq!(pair_name(1), trf("Output {}", &[&"5-6"]));
}
