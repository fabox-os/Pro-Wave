use super::*;
use crate::model::Project;

#[test]
fn demo_tracks_get_the_expected_icons() {
    let p = Project::demo();
    let kinds: Vec<IconKind> = p.tracks.iter().map(icon_kind).collect();
    assert_eq!(
        kinds,
        vec![
            IconKind::WoodKeys,
            IconKind::Piano,
            IconKind::Synth,
            IconKind::DrummerTile,
            IconKind::Bass,
            IconKind::Mic
        ]
    );
}

#[test]
fn aux_and_folder_tracks_have_their_own_icons() {
    use crate::model::{Track, TrackKind};
    // Not the note tile, whatever the name or patch category says.
    let mut aux = Track::new("Piano Reverb", TrackKind::Aux);
    aux.category = Some("Piano");
    assert_eq!(track_icon(&aux), IconKind::Aux);
    assert_eq!(
        track_icon(&Track::new("Drums", TrackKind::Folder)),
        IconKind::Folder
    );
}

#[test]
fn instrument_tracks_without_a_patch_show_the_note_tile() {
    let mut p = Project::demo();
    // No Library patch loaded: the generic tile, even with an instrument-like name.
    assert_eq!(track_icon(&p.tracks[0]), IconKind::Note);
    assert_eq!(track_icon(&p.tracks[1]), IconKind::Note);
    // Drummer and audio tracks keep their own icons.
    assert_eq!(track_icon(&p.tracks[3]), IconKind::DrummerTile);
    assert_eq!(track_icon(&p.tracks[5]), IconKind::Mic);
    // Loading a patch shows its instrument.
    p.tracks[1].category = Some("Piano");
    assert_eq!(track_icon(&p.tracks[1]), IconKind::Piano);
}
