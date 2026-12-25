use super::*;

/// Four instrument tracks named a, b, c, d.
fn four() -> Project {
    let mut p = Project::empty();
    p.tracks = ["a", "b", "c", "d"]
        .iter()
        .map(|n| Track::new(*n, TrackKind::Instrument))
        .collect();
    p
}

fn names(p: &Project) -> Vec<(String, u8)> {
    p.tracks
        .iter()
        .map(|t| (t.name.clone(), t.indent))
        .collect()
}

#[test]
fn a_folder_stack_gathers_the_picked_tracks_under_a_parent() {
    let mut p = four();
    assert_eq!(p.create_track_stack(&[0, 2], false), Some(0));
    assert_eq!(
        names(&p),
        [
            ("Folder 1".to_string(), 0),
            ("a".to_string(), 1),
            ("c".to_string(), 1),
            ("b".to_string(), 0),
            ("d".to_string(), 0),
        ],
        "the picked tracks move in under the parent, the others keep their order"
    );
    assert_eq!(p.tracks[0].kind, TrackKind::Folder);
    assert!(!p.tracks[0].summing_stack && p.tracks[0].aux_bus == 0);
    assert_eq!((p.selected_track, p.tracks[0].color), (0, STACK_COLOR));
    assert_eq!(p.folder_end(0), 3);
}

#[test]
fn a_folder_stack_needs_a_track_and_numbers_its_parents() {
    let mut p = four();
    assert_eq!(p.create_track_stack(&[], false), None);
    assert_eq!(p.create_track_stack(&[9], true), None, "no such track");
    assert_eq!(p.tracks.len(), 4, "nothing changed");
    p.create_track_stack(&[1], false);
    p.create_track_stack(&[3], false);
    assert_eq!(
        p.tracks[3].name, "Folder 2",
        "after the first stack, c is at 3"
    );
}

#[test]
fn picking_a_track_inside_another_pick_moves_it_with_that_one() {
    let mut p = four();
    p.create_track_stack(&[0, 2], false);
    // The stack and its child are both picked: one block, so the stack goes under a new parent.
    let at = p.create_track_stack(&[0, 1], false);
    assert_eq!(at, Some(0));
    assert_eq!(p.tracks[1].kind, TrackKind::Folder);
    assert_eq!(p.tracks[1].indent, 1, "the old stack is one level deeper");
    assert_eq!(
        p.tracks
            .iter()
            .filter(|t| t.name == "a")
            .map(|t| t.indent)
            .collect::<Vec<_>>(),
        [2]
    );
}

#[test]
fn folding_a_folder_stack_hides_its_children_only() {
    let mut p = four();
    p.create_track_stack(&[0, 2], false);
    let hidden = |p: &Project| {
        (0..p.tracks.len())
            .filter(|&i| p.hidden_by_fold(i))
            .collect::<Vec<_>>()
    };
    assert!(hidden(&p).is_empty());
    p.tracks[0].folded = true;
    assert_eq!(
        hidden(&p),
        [1, 2],
        "a and c are hidden; the parent and b, d stay"
    );
}

#[test]
fn the_level_of_a_folder_stack_scales_its_children_only() {
    let mut p = four();
    p.create_track_stack(&[0, 2], false);
    p.tracks[0].volume_db = -6.0;
    assert_eq!(p.track_mix_of(1).0, -6.0, "a is inside the folder");
    assert_eq!(p.track_mix_of(2).0, -6.0, "c is inside the folder");
    assert_eq!(p.track_mix_of(3).0, 0.0, "b is outside it");
    p.tracks[1].volume_db = -3.0;
    assert_eq!(
        p.track_mix_of(1).0,
        -9.0,
        "the track's own fader adds to the folder's"
    );
}

#[test]
fn a_summing_stack_is_an_aux_strip_that_its_children_send_to() {
    let mut p = four();
    let at = p.create_track_stack(&[1, 2], true).expect("a bus is free");
    assert_eq!(at, 1);
    let parent = &p.tracks[1];
    assert_eq!(
        (parent.kind, parent.name.as_str()),
        (TrackKind::Aux, "Sub 1")
    );
    assert!(parent.summing_stack && parent.is_stack_parent());
    let bus = prowave_engine::MAX_BUSES as u16;
    assert_eq!(parent.aux_bus, bus, "the highest free bus");
    assert_eq!(p.aux_bus_of(1), bus, "the Aux strip listens to it");
    assert_eq!((p.tracks[2].indent, p.tracks[3].indent), (1, 1));
    assert_eq!((p.tracks[2].output, p.tracks[3].output), (bus, bus));
    assert_eq!(
        p.tracks[0].output, 0,
        "a track outside the stack keeps Stereo Out"
    );
    assert_eq!(p.tracks[4].output, 0);
}

#[test]
fn the_summing_bus_skips_buses_in_use() {
    let mut p = four();
    let top = prowave_engine::MAX_BUSES as u16;
    assert_eq!(p.free_bus(), Some(top));
    // A send to the top bus takes it.
    p.tracks[3].sends.push(SendSlot {
        bus: Some(top),
        level: 0.5,
        pre: false,
        tap: Default::default(),
    });
    assert_eq!(p.free_bus(), Some(top - 1));
    // An output to the next one takes that too.
    p.tracks[0].output = top - 1;
    assert_eq!(p.free_bus(), Some(top - 2));
    // An Aux strip that listens to a bus takes it.
    let aux = p.add_track(TrackKind::Aux);
    p.tracks[aux].aux_bus = top - 2;
    assert_eq!(p.free_bus(), Some(top - 3));
}

#[test]
fn releasing_a_summing_stack_sends_its_children_back_to_stereo_out() {
    let mut p = four();
    let before = names(&p);
    p.create_track_stack(&[1, 2], true);
    assert!(p.release_track_stack(1));
    assert_eq!(names(&p), before, "release undoes the grouping");
    assert_eq!(p.tracks[1].output, 0);
    assert_eq!(p.tracks[2].output, 0, "the children are back on Stereo Out");
    assert!(p.tracks.iter().all(|t| !t.summing_stack));
}

#[test]
fn deleting_a_summing_parent_deletes_only_the_parent() {
    let mut p = four();
    p.create_track_stack(&[1, 2], true);
    assert!(p.delete_track(1));
    assert_eq!(
        names(&p),
        [
            ("a".to_string(), 0),
            ("b".to_string(), 0),
            ("c".to_string(), 0),
            ("d".to_string(), 0)
        ]
    );
    assert!(
        p.tracks.iter().all(|t| t.output == 0),
        "the children play to Stereo Out"
    );
}

#[test]
fn a_folder_stack_wrapping_the_selection_keeps_its_children_playing_the_same() {
    let mut p = four();
    p.create_track_stack(&[0], false);
    // Wrapping the stack and what it holds: the old stack goes one level deeper.
    p.create_track_stack(&[0, 1, 2], false);
    assert_eq!(p.tracks[0].indent, 0);
    assert_eq!(p.tracks[1].indent, 1);
    assert_eq!(
        p.tracks[2].indent, 2,
        "the track under the old stack is two levels down"
    );
}
