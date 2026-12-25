use super::*;

#[test]
fn picking_a_bus_for_one_aux_leaves_the_others_on_their_buses() {
    let mut p = Project::empty();
    p.tracks.clear();
    p.add_track(TrackKind::Aux);
    p.add_track(TrackKind::Aux);
    p.add_track(TrackKind::Aux);
    assert_eq!([p.aux_bus_of(1), p.aux_bus_of(2)], [2, 3]);
    // The first Aux takes Bus 9: the second and third keep Bus 2 and Bus 3.
    p.set_aux_bus(0, 9);
    assert_eq!(
        [p.aux_bus_of(0), p.aux_bus_of(1), p.aux_bus_of(2)],
        [9, 2, 3]
    );
    // Two Aux strips may listen to the same bus.
    p.set_aux_bus(2, 2);
    assert_eq!([p.aux_bus_of(1), p.aux_bus_of(2)], [2, 2]);
    // Only Aux strips take a bus, and only buses that exist.
    p.set_aux_bus(0, 0);
    p.set_aux_bus(0, 257);
    assert_eq!(p.aux_bus_of(0), 9);
    p.add_track(TrackKind::Audio);
    p.set_aux_bus(3, 5);
    assert_eq!(p.tracks[3].aux_bus, 0);
}

#[test]
fn signature_parts_step_and_stop_at_their_ends() {
    let mut p = Project::demo();
    assert_eq!(p.sig, (4, 4));
    assert!(p.step_signature(SigPart::Numerator, 2));
    assert!(p.step_signature(SigPart::Denominator, 1));
    assert_eq!(p.sig, (6, 8), "the denominator steps through powers of two");
    assert!(p.step_signature(SigPart::Denominator, 3));
    assert_eq!(p.sig, (6, 64));
    assert!(!p.step_signature(SigPart::Denominator, 5), "stops at 64");
    assert!(p.step_signature(SigPart::Denominator, -9));
    assert_eq!(p.sig.1, 1, "and at 1");
    p.step_signature(SigPart::Numerator, 500);
    assert_eq!(p.sig.0, 99);
    p.step_signature(SigPart::Numerator, -500);
    assert_eq!(p.sig.0, 1);
}

#[test]
fn a_changed_signature_moves_bars_and_asks_the_engine_to_follow() {
    let mut p = Project::demo();
    let rev = p.song_rev;
    assert_eq!(p.bar_len(0), 4.0);
    assert!(p.step_signature(SigPart::Numerator, -1));
    assert!(p.step_signature(SigPart::Denominator, 1));
    assert_eq!(p.sig, (3, 8));
    assert_eq!(p.bar_len(0), 1.5);
    assert_eq!(p.song_rev, rev + 2);

    // Nothing changes at an end stop, so there is nothing to resend.
    let mut q = Project::demo();
    let rev = q.song_rev;
    assert!(!q.step_signature(SigPart::Numerator, 0));
    assert_eq!(q.song_rev, rev);
}

/// 4/4 for two bars, 3/4 for two, 6/8 for two, then 7/8: bars 3, 5 and 7 (1-based).
fn mixed_signatures() -> Project {
    let mut p = Project::demo();
    assert!(p.set_signature_from(3, (3, 4)));
    assert!(p.set_signature_from(5, (6, 8)));
    assert!(p.set_signature_from(7, (7, 8)));
    p
}

#[test]
fn bars_have_the_length_of_their_signature() {
    let p = mixed_signatures();
    let lens: Vec<f64> = (0..8).map(|b| p.bar_len(b)).collect();
    assert_eq!(lens, [4.0, 4.0, 3.0, 3.0, 3.0, 3.0, 3.5, 3.5]);
    assert_eq!(p.signature_of_bar(1), (4, 4));
    assert_eq!(p.signature_of_bar(2), (3, 4));
    assert_eq!(p.signature_of_bar(4), (6, 8));
    assert_eq!(p.signature_of_bar(99), (7, 8));
    // Quarter notes at the start of each bar.
    let starts: Vec<f64> = (0..9).map(|b| p.bar_to_beats(b as f64)).collect();
    assert_eq!(starts, [0.0, 4.0, 8.0, 11.0, 14.0, 17.0, 20.0, 23.5, 27.0]);
    // Half way through the 3/4 bar.
    assert_eq!(p.bar_to_beats(2.5), 9.5);
    assert_eq!(p.beats_to_bar(9.5), 2.5);
}

#[test]
fn beats_and_bars_convert_back_and_forth() {
    let p = mixed_signatures();
    for i in 0..400 {
        let beats = i as f64 * 0.37;
        let back = p.bar_to_beats(p.beats_to_bar(beats));
        assert!((back - beats).abs() < 1e-9, "{beats} -> {back}");
    }
    assert_eq!(p.bar_start(12.0), 11.0);
    assert_eq!(p.next_bar_start(12.0), 14.0);
    assert_eq!(p.next_bar_start(14.0), 17.0);
    assert_eq!(p.beat_unit_at(1.0), 1.0, "x/4 beat");
    assert_eq!(p.beat_unit_at(15.0), 0.5, "x/8 beat");
}

#[test]
fn positions_read_in_the_signature_of_their_bar() {
    let mut p = mixed_signatures();
    // 6/8: bar 5 starts at 14; one eighth in is 14.5 -> bar 5, beat 2.
    assert_eq!(p.bbdt(14.5), (5, 2, 1, 1));
    // 3/4: bar 3 starts at 8; beat 3 of that bar is at 10.
    assert_eq!(p.bbdt(10.0), (3, 3, 1, 1));
    p.position_beats = 10.0;
    assert_eq!(p.bar_beat_tick(), (3, 3, 0));
    p.position_beats = 23.5;
    assert_eq!(p.bar_beat_tick(), (8, 1, 0));
}

#[test]
fn regions_sit_on_bars_whatever_the_signatures() {
    let p = mixed_signatures();
    let mut r = p.tracks[0].regions[0].clone();
    r.start_bar = 4.0;
    r.len_bars = 2.0;
    assert_eq!(p.region_start_beats(&r), 11.0);
    assert_eq!(p.region_end_beats(&r), 17.0);
    assert_eq!(p.region_len_beats(&r), 6.0);
}

#[test]
fn signature_changes_are_kept_in_order_and_edited_in_place() {
    let mut p = Project::demo();
    let rev = p.song_rev;
    assert!(p.set_signature_from(9, (5, 4)));
    assert!(p.set_signature_from(3, (3, 4)));
    assert!(
        !p.set_signature_from(3, (3, 4)),
        "the same again changes nothing"
    );
    assert!(
        p.set_signature_from(3, (3, 8)),
        "edits the change on that bar"
    );
    let bars: Vec<u32> = p.sig_changes.iter().map(|c| c.bar).collect();
    assert_eq!(bars, [3, 9]);
    assert_eq!(
        p.sig_changes[0],
        SigChange {
            bar: 3,
            num: 3,
            den: 8
        }
    );
    assert!(p.song_rev > rev, "the engine is asked to follow");
    // Bar 1 is the song's own signature.
    assert!(p.set_signature_from(1, (6, 8)));
    assert_eq!(p.sig, (6, 8));
    assert_eq!(p.sig_changes.len(), 2);
    // Bad values are fixed; a change can be removed, bar 1's cannot.
    assert!(p.set_signature_from(20, (0, 5)));
    assert_eq!(p.signature_of_bar(25), (1, 4));
    assert!(p.remove_signature_at(20));
    assert!(!p.remove_signature_at(20));
    assert!(!p.remove_signature_at(1));
}

#[test]
fn stepping_edits_the_signature_in_force_at_a_bar() {
    let mut p = Project::demo();
    p.set_signature_from(5, (3, 4));
    // Bar 7 (0-based 6) is in the 3/4 block: that block changes, not the first.
    assert!(p.step_signature_at(6, SigPart::Numerator, 1));
    assert_eq!(p.sig, (4, 4));
    assert_eq!(
        p.sig_changes[0],
        SigChange {
            bar: 5,
            num: 4,
            den: 4
        }
    );
    // Bar 2 is in the first block.
    assert!(p.step_signature_at(1, SigPart::Denominator, 1));
    assert_eq!(p.sig, (4, 8));
    assert_eq!(p.sig_changes.len(), 1);
}

#[test]
fn bars_in_a_range_are_listed_with_their_signature() {
    let p = mixed_signatures();
    let bars = p.bars_in(9.0, 15.0);
    let got: Vec<(u32, f64, u8)> = bars.iter().map(|b| (b.bar0, b.start, b.num)).collect();
    // Bar 3 holds beat 9 (it starts at 8); bar 5 starts at 14 and is the last one at 15.
    assert_eq!(got, [(2, 8.0, 3), (3, 11.0, 3), (4, 14.0, 6)]);
    assert_eq!(bars[2].unit, 0.5);
}

/// An audio track with regions at the given (start bar, length in bars), 1-based, each
/// with a file-less audio marker so they count as audio regions.
fn audio_regions(spans: &[(f32, f32)]) -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    let mut t = Track::new("Audio 1", TrackKind::Audio);
    for &(start_bar, len_bars) in spans {
        t.regions.push(Region {
            name: "r".into(),
            start_bar,
            len_bars,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            aria: None,
            auto: Default::default(),
            audio: Some(test_audio()),
            params: RegionParams::default(),
            extra: Default::default(),
        });
    }
    p.tracks.push(t);
    p
}

fn test_audio() -> AudioRegion {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../prowave-engine/tests/fixtures");
    AudioRegion::whole(
        prowave_engine::AudioFile::open(dir.join("tone.caf")).unwrap(),
        Default::default(),
    )
}

#[test]
fn overlapping_regions_crossfade_over_the_overlap_when_asked() {
    // Region 0 plays bars 1-3, region 1 bars 3-5: one bar (4 quarter notes) overlaps.
    let mut p = audio_regions(&[(1.0, 3.0), (3.0, 3.0)]);
    assert_eq!(
        p.effective_fades(0, 0),
        (0.0, 0.0),
        "no crossfade unless asked"
    );
    assert_eq!(p.effective_fades(0, 1), (0.0, 0.0));
    p.tracks[0].regions[1].params.crossfade = true;
    assert_eq!(
        p.effective_fades(0, 0),
        (0.0, 4.0),
        "the earlier one fades out"
    );
    assert_eq!(
        p.effective_fades(0, 1),
        (4.0, 0.0),
        "the later one fades in"
    );
    // The engine gets the same.
    let edit = p.clip_edit_of(0, 1);
    assert_eq!((edit.fade_in_beats, edit.fade_out_beats), (4.0, 0.0));
    // A fade the region already had stays when it is longer.
    p.tracks[0].regions[1].params.fade_in = 10.0;
    p.tracks[0].regions[0].params.fade_out = 12.0;
    assert_eq!(p.effective_fades(0, 0).1, 12.0);
    assert_eq!(p.effective_fades(0, 1).0, 10.0);
}

#[test]
fn crossfades_follow_the_signatures() {
    let mut p = audio_regions(&[(1.0, 3.0), (3.0, 3.0)]);
    p.set_signature_from(3, (3, 4));
    p.tracks[0].regions[1].params.crossfade = true;
    // The overlap is bar 3, which is 3 quarter notes now.
    assert_eq!(p.effective_fades(0, 1).0, 3.0);
}

#[test]
fn regions_that_do_not_overlap_or_are_muted_do_not_crossfade() {
    let mut p = audio_regions(&[(1.0, 2.0), (3.0, 2.0)]);
    p.tracks[0].regions[1].params.crossfade = true;
    assert_eq!(p.effective_fades(0, 1), (0.0, 0.0), "they only touch");
    let mut p = audio_regions(&[(1.0, 3.0), (3.0, 3.0)]);
    p.tracks[0].regions[1].params.crossfade = true;
    p.tracks[0].regions[0].params.mute = true;
    assert_eq!(
        p.effective_fades(0, 1),
        (0.0, 0.0),
        "a muted region is not heard"
    );
    // A region wholly inside another one does not cut it short with a fade out.
    let mut p = audio_regions(&[(1.0, 6.0), (3.0, 1.0)]);
    p.tracks[0].regions[1].params.crossfade = true;
    assert_eq!(p.effective_fades(0, 0).1, 0.0);
}

/// Instrument tracks 0 and 1, a VCA at 2 and an instrument at 3; 0 and 1 follow the VCA.
fn with_vca() -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    for n in 0..2 {
        p.tracks
            .push(Track::new(format!("Inst {n}"), TrackKind::Instrument));
    }
    p.tracks.push(Track::new("VCA 1", TrackKind::Vca));
    p.tracks.push(Track::new("Inst 3", TrackKind::Instrument));
    assert!(p.assign_vca(0, Some(2)));
    assert!(p.assign_vca(1, Some(2)));
    p
}

#[test]
fn a_vca_moves_the_level_of_its_tracks() {
    let mut p = with_vca();
    p.tracks[0].volume_db = -3.0;
    p.tracks[2].volume_db = -6.0;
    assert_eq!(p.track_mix_of(0), (-9.0, false, false), "track + VCA");
    assert_eq!(p.track_mix_of(1), (-6.0, false, false));
    assert_eq!(p.track_mix_of(3), (0.0, false, false), "not assigned");
    assert_eq!(
        p.track_mix_of(2),
        (0.0, false, false),
        "the VCA itself makes no sound"
    );
    assert!(p.vca_of(0).is_some() && p.vca_of(3).is_none());
}

#[test]
fn a_vcas_mute_and_solo_reach_its_tracks() {
    let mut p = with_vca();
    p.tracks[2].mute = true;
    assert!(p.is_muted(0) && p.is_muted(1) && !p.is_muted(3));
    assert!(p.track_mix_of(0).1);
    assert!(
        !p.track_mix_of(2).1,
        "the VCA track is not muted in the engine"
    );
    p.tracks[2].mute = false;
    p.tracks[2].solo = true;
    assert!(p.is_soloed(0) && p.is_soloed(1) && !p.is_soloed(3));
    assert!(p.any_solo(), "the others fall silent");
    assert!(
        !p.track_mix_of(2).2,
        "the VCA itself is not soloed in the engine"
    );
    // A VCA with nobody assigned solos nothing.
    let mut q = Project::empty();
    q.tracks.clear();
    q.tracks.push(Track::new("VCA 1", TrackKind::Vca));
    q.tracks.push(Track::new("Inst", TrackKind::Instrument));
    q.tracks[0].solo = true;
    assert!(!q.any_solo());
}

#[test]
fn only_a_non_vca_track_can_be_assigned_to_a_vca_track() {
    let mut p = with_vca();
    assert!(!p.assign_vca(2, Some(2)), "a VCA cannot follow a VCA");
    assert!(!p.assign_vca(3, Some(1)), "the target must be a VCA");
    assert!(!p.assign_vca(3, Some(9)), "and it must exist");
    assert!(!p.assign_vca(0, Some(2)), "already assigned");
    assert!(p.assign_vca(0, None));
    assert_eq!(p.tracks[0].vca, None);
}

#[test]
fn assignments_follow_the_tracks_when_tracks_come_and_go() {
    let mut p = with_vca();
    // A track is deleted before the VCA: the VCA moves up one place, and so do the links.
    assert!(p.delete_track(0));
    assert_eq!(p.tracks[1].kind, TrackKind::Vca);
    assert_eq!(p.tracks[0].vca, Some(1));
    // A folder is created in front: everything shifts down.
    p.create_track_stack(&[0], false);
    assert_eq!(
        p.tracks[1].vca,
        Some(2),
        "{:?}",
        p.tracks.iter().map(|t| t.vca).collect::<Vec<_>>()
    );
    // Deleting the VCA frees its tracks.
    let vca = p
        .tracks
        .iter()
        .position(|t| t.kind == TrackKind::Vca)
        .unwrap();
    assert!(p.delete_track(vca));
    assert!(p.tracks.iter().all(|t| t.vca.is_none()));
}

#[test]
fn new_tracks_have_the_defaults_of_their_kind() {
    let inst = Track::new("Inst 1", TrackKind::Instrument);
    assert_eq!((inst.instrument, inst.regions.len()), (None, 0));
    for kind in [TrackKind::Aux, TrackKind::Folder] {
        let t = Track::new("x", kind);
        assert!(t.instrument.is_none() && !kind.has_regions());
        assert_eq!(
            (t.indent, t.folded, t.volume_db, t.height),
            (0, false, 0.0, 1.0)
        );
    }
    assert!(TrackKind::Audio.has_regions() && TrackKind::Drummer.has_regions());
}

#[test]
fn deleting_tracks_keeps_the_selection_valid_and_never_empties_the_project() {
    let mut p = Project::demo();
    let n = p.tracks.len();
    p.selected_track = n - 1;
    let rev = p.song_rev;
    assert!(p.delete_track(1));
    assert_eq!(p.tracks.len(), n - 1);
    assert_eq!(p.selected_track, n - 2, "the selection follows its track");
    assert_ne!(p.song_rev, rev);
    assert!(!p.delete_track(99));

    // A folder goes, the tracks inside it stay.
    let stacked = p.tracks[0].name.clone();
    p.create_track_stack(&[0], false);
    assert!(p.delete_track(0));
    assert_eq!(
        (p.tracks[0].name.as_str(), p.tracks[0].indent),
        (stacked.as_str(), 0)
    );

    while p.tracks.len() > 1 {
        assert!(p.delete_track(0));
    }
    assert!(!p.delete_track(0), "the last track stays");
    assert_eq!(p.selected_track, 0);
}

#[test]
fn nesting_is_repaired_to_what_the_folders_allow() {
    let mut p = Project::demo();
    let (inst, folder) = (TrackKind::Instrument, TrackKind::Folder);
    let at = |k, indent| {
        let mut t = Track::new("t", k);
        t.indent = indent;
        t
    };
    p.tracks = vec![
        at(inst, 5), // first track: nothing above it
        at(folder, 0),
        at(inst, 9), // right under a folder: at most one level
        at(folder, 1),
        at(inst, 2), // nested folder: two levels is fine
        at(inst, 7), // after a plain track: no deeper than it
    ];
    p.normalize_nesting();
    let got: Vec<u8> = p.tracks.iter().map(|t| t.indent).collect();
    assert_eq!(got, [0, 0, 1, 1, 2, 2]);
}
#[test]
fn added_tracks_are_named_per_kind_selected_and_announced() {
    let mut p = Project::demo();
    let (n, rev) = (p.tracks.len(), p.song_rev);
    let aux = p.add_track(TrackKind::Aux);
    assert_eq!((aux, p.selected_track, p.tracks.len()), (n, n, n + 1));
    assert_eq!(p.tracks[aux].name, "Aux 1");
    assert_eq!(p.tracks[aux].kind, TrackKind::Aux);
    assert!(p.tracks[aux].regions.is_empty());
    assert_ne!(p.song_rev, rev, "the engine is told the track list changed");

    p.add_track(TrackKind::Aux);
    assert_eq!(p.tracks.last().unwrap().name, "Aux 2");
    p.add_track(TrackKind::Instrument);
    assert_eq!(
        p.tracks.last().unwrap().name,
        "Inst 4",
        "the demo has 3 instruments"
    );
}

#[test]
fn channel_names_count_within_their_class() {
    let mut p = Project::demo();
    let a1 = p.add_track(TrackKind::Aux);
    let a2 = p.add_track(TrackKind::Aux);
    let audio = p
        .tracks
        .iter()
        .position(|t| t.kind == TrackKind::Audio)
        .unwrap();
    assert_eq!(p.channel_name(a1), "Aux 1");
    assert_eq!(p.channel_name(a2), "Aux 2");
    assert_eq!(p.channel_name(audio), "Audio 1");
    assert_eq!(p.channel_name(0), "Inst 1");
}

/// Tracks "a b c d e": b and c in a folder (a), d outside, e in a nested folder inside d.
fn stack_fixture() -> Project {
    let mut p = Project::demo();
    let k = |name: &str, kind, indent| {
        let mut t = Track::new(name, kind);
        t.indent = indent;
        t
    };
    let (inst, folder) = (TrackKind::Instrument, TrackKind::Folder);
    p.tracks = vec![
        k("F", folder, 0),
        k("b", inst, 1),
        k("c", inst, 1),
        k("d", inst, 0),
        k("G", folder, 0),
        k("e", inst, 1),
    ];
    p
}

#[test]
fn folders_own_the_deeper_tracks_after_them() {
    let p = stack_fixture();
    assert_eq!(p.folder_end(0), 3);
    assert_eq!(p.folder_end(4), 6);
    assert_eq!(p.folder_end(3), 4, "a plain track is its own range");
}

#[test]
fn folding_hides_exactly_the_tracks_inside() {
    let mut p = stack_fixture();
    let hidden = |p: &Project| {
        (0..p.tracks.len())
            .filter(|i| p.hidden_by_fold(*i))
            .collect::<Vec<_>>()
    };
    assert!(hidden(&p).is_empty());
    p.tracks[0].folded = true;
    assert_eq!(hidden(&p), [1, 2], "the folder itself and the others stay");
    p.tracks[4].folded = true;
    assert_eq!(hidden(&p), [1, 2, 5]);
    // A folded outer folder hides an open inner one's tracks as well.
    let mut p = stack_fixture();
    p.tracks[0].folded = false;
    p.create_track_stack(&[0], false);
    p.tracks[0].folded = true;
    assert_eq!((1..4).filter(|i| p.hidden_by_fold(*i)).count(), 3);
}

#[test]
fn a_track_stack_wraps_the_track_and_can_be_released_again() {
    let mut p = stack_fixture();
    let (rev, names) = (p.song_rev, |p: &Project| {
        p.tracks
            .iter()
            .map(|t| (t.name.clone(), t.indent))
            .collect::<Vec<_>>()
    });
    let before = names(&p);

    // Wrap the plain track "d" (index 3).
    let at = p.create_track_stack(&[3], false);
    assert_eq!(
        (at, p.selected_track, p.tracks[3].kind),
        (Some(3), 3, TrackKind::Folder)
    );
    assert_eq!(p.tracks[3].name, "Folder 3");
    assert_eq!((p.tracks[4].name.as_str(), p.tracks[4].indent), ("d", 1));
    assert_ne!(p.song_rev, rev);

    assert!(p.release_track_stack(3));
    assert_eq!(names(&p), before, "release undoes create");
    assert!(!p.release_track_stack(3), "d is not a folder");

    // Wrapping a folder takes everything inside it one level deeper.
    p.create_track_stack(&[0], false);
    let nested: Vec<u8> = p.tracks[..4].iter().map(|t| t.indent).collect();
    assert_eq!(nested, [0, 1, 2, 2]);
    assert_eq!(p.folder_end(0), 4);
}

#[test]
fn a_folders_mute_and_solo_reach_every_track_inside_it() {
    let mut p = stack_fixture();
    p.set_folder_flags(0, Some(true), None);
    let muted: Vec<bool> = p.tracks.iter().map(|t| t.mute).collect();
    assert_eq!(muted, [true, true, true, false, false, false]);
    p.set_folder_flags(0, None, Some(true));
    assert!(p.tracks[..3].iter().all(|t| t.solo && t.mute));
    assert!(!p.tracks[3].solo, "tracks outside the folder are untouched");
    p.set_folder_flags(0, Some(false), Some(false));
    assert!(p.tracks.iter().all(|t| !t.mute && !t.solo));
}

#[test]
fn an_invalid_denominator_steps_from_quarter_notes() {
    let mut p = Project::demo();
    p.sig = (4, 3);
    assert!(p.step_signature(SigPart::Denominator, 1));
    assert_eq!(p.sig.1, 8);
}

#[test]
fn tempo_changes_hold_until_the_next_one() {
    let mut p = Project::empty();
    p.tempo = 120.0;
    p.add_tempo_change(16.0, 90.0);
    p.add_tempo_change(8.0, 100.0);
    assert_eq!(p.tempo_at(0.0), 120.0);
    assert_eq!(p.tempo_at(8.0), 100.0);
    assert_eq!(p.tempo_at(15.9), 100.0);
    assert_eq!(p.tempo_at(400.0), 90.0);
    // Adding at the same beat replaces; at the start sets the start tempo.
    p.add_tempo_change(8.0, 110.0);
    assert_eq!(p.tempo_changes.len(), 2);
    p.add_tempo_change(0.0, 60.0);
    assert_eq!((p.tempo, p.tempo_changes.len()), (60.0, 2));
    // Dragging the LCD tempo edits the change in effect at the playhead.
    p.set_tempo_at(20.0, 95.0);
    assert_eq!(p.tempo_changes[1].bpm, 95.0);
    p.set_tempo_at(3.0, 70.0);
    assert_eq!(p.tempo, 70.0);
}

#[test]
fn the_engine_tempo_map_follows_the_tempo_track() {
    let mut p = Project::empty();
    p.tempo = 120.0;
    p.add_tempo_change(8.0, 60.0);
    let map = p.tempo_map();
    // 8 beats at 120 = 4 s, then 4 beats at 60 = 4 s.
    assert!((map.seconds_at(8.0) - 4.0).abs() < 1e-9);
    assert!((map.seconds_at(12.0) - 8.0).abs() < 1e-9);
    assert_eq!(map.tempo_at(10.0), 60.0);
}

#[test]
fn an_empty_midi_region_is_editable_and_audio_tracks_refuse_one() {
    let mut p = Project::empty();
    let ri = p.add_empty_region(0, 3.0).expect("a MIDI region");
    let region = &p.tracks[0].regions[ri];
    assert!(region.generated.is_none(), "it is a plain MIDI region");
    assert!(region.notes.is_empty());
    assert_eq!(region.start_bar, 3.0);
    p.tracks[0].kind = TrackKind::Audio;
    assert!(p.add_empty_region(0, 4.0).is_none());
}

fn a_drummer_region_makes_notes_and_follows_its_length_and_the_bars_under_it() {
    let mut p = Project::empty();
    let ti = p.add_track(TrackKind::Drummer);
    let ri = p.add_generated_region(ti, true, 3.0).unwrap();
    let r = &p.tracks[ti].regions[ri];
    assert!(r.generated.is_some() && !r.notes.is_empty());
    assert!(r.notes.iter().all(|n| n.start < 16.0), "four bars of 4/4");
    assert_eq!((r.start_bar, r.len_bars), (3.0, 4.0));
    let rev = p.song_rev;
    assert!(!p.refresh_generated(), "nothing has changed");
    assert_eq!(p.song_rev, rev);

    // Lengthened to eight bars: more notes, and the engine is told.
    let four = p.tracks[ti].regions[ri].notes.len();
    p.tracks[ti].regions[ri].len_bars = 8.0;
    assert!(p.refresh_generated());
    assert!(p.song_rev > rev);
    let notes = &p.tracks[ti].regions[ri].notes;
    assert!(notes.len() > four && notes.iter().all(|n| n.start < 32.0));
    // Moved: the bars under it are the same, so the notes are left alone.
    p.tracks[ti].regions[ri].start_bar = 10.0;
    assert!(!p.refresh_generated());
    // A signature change under it makes the bars shorter: 3/4 from bar 12.
    p.set_signature_from(12, (3, 4));
    let lens: Vec<f64> = p
        .region_bars(&p.tracks[ti].regions[ri])
        .iter()
        .map(|b| b.beats)
        .collect();
    assert_eq!(lens, [4.0, 4.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0]);
    assert!(p.refresh_generated());
    let notes = &p.tracks[ti].regions[ri].notes;
    assert!(notes.iter().all(|n| n.start < 26.0), "26 beats long now");
    // A region cut short in the middle of a bar ends with a short bar.
    p.tracks[ti].regions[ri].len_bars = 2.5;
    let region = &p.tracks[ti].regions[ri];
    let total: f64 = p.region_bars(region).iter().map(|b| b.beats).sum();
    assert!((total - p.region_len_beats(region)).abs() < 1e-9);
    // Made an ordinary region, it keeps its notes and is left alone from then on.
    p.refresh_generated();
    let kept = p.tracks[ti].regions[ri].notes.clone();
    p.convert_to_midi_region(ti, ri);
    assert!(p.tracks[ti].regions[ri].generated.is_none());
    p.tracks[ti].regions[ri].len_bars = 6.0;
    assert!(!p.refresh_generated());
    assert_eq!(p.tracks[ti].regions[ri].notes, kept);
}

#[test]
fn a_pattern_region_starts_with_the_rows_of_its_instrument() {
    let mut p = Project::empty();
    let drums = p.add_track(TrackKind::Drummer);
    let r = p.add_generated_region(drums, false, 1.0).unwrap();
    let notes = &p.tracks[drums].regions[r].notes;
    assert!(notes.iter().any(|n| n.pitch == 36) && notes.iter().any(|n| n.pitch == 38));
    let synth = p.add_track(TrackKind::Instrument);
    let r = p.add_generated_region(synth, false, 1.0).unwrap();
    assert!(
        p.tracks[synth].regions[r].notes.is_empty(),
        "an empty grid to draw in"
    );
    // Audio, Aux and VCA tracks hold no such regions.
    for kind in [
        TrackKind::Audio,
        TrackKind::Aux,
        TrackKind::Vca,
        TrackKind::Folder,
    ] {
        let t = p.add_track(kind);
        assert!(p.add_generated_region(t, true, 1.0).is_none(), "{kind:?}");
    }
}

#[test]
fn a_library_drum_kit_gets_a_drum_pattern_and_a_synth_patch_a_melodic_one() {
    let mut p = Project::empty();
    let kit = p.add_track(TrackKind::Instrument);
    p.tracks[kit].category = Some("Drum Kit");
    let r = p
        .add_generated_region(kit, false, 1.0)
        .expect("a MIDI track");
    let got = p.tracks[kit].regions[r]
        .generated
        .as_ref()
        .map(|g| g.source.clone());
    assert_eq!(got, Some(Generator::Pattern(PatternParams::drums())));

    let synth = p.add_track(TrackKind::Instrument);
    p.tracks[synth].category = Some("Synthesizer");
    let r = p
        .add_generated_region(synth, false, 1.0)
        .expect("a MIDI track");
    let got = p.tracks[synth].regions[r]
        .generated
        .as_ref()
        .map(|g| g.source.clone());
    assert_eq!(got, Some(Generator::Pattern(PatternParams::melodic())));
}

#[test]
fn the_pencil_draws_an_empty_midi_region_on_a_midi_track_only() {
    let mut p = Project::empty();
    let synth = p.add_track(TrackKind::Instrument);
    let rev = p.song_rev;
    let r = p
        .add_midi_region(synth, 3.0, 2.0)
        .expect("a MIDI track takes a region");
    let region = &p.tracks[synth].regions[r];
    assert!(region.notes.is_empty() && region.generated.is_none() && region.audio.is_none());
    assert_eq!((region.start_bar, region.len_bars), (3.0, 2.0));
    assert_eq!(region.name, p.tracks[synth].name);
    assert_ne!(p.song_rev, rev, "the engine is told about the new region");

    // Audio and bus tracks take no MIDI region, and an empty region is no region.
    let audio = p.add_track(TrackKind::Audio);
    assert!(p.add_midi_region(audio, 1.0, 1.0).is_none());
    let aux = p.add_track(TrackKind::Aux);
    assert!(p.add_midi_region(aux, 1.0, 1.0).is_none());
    assert!(p.add_midi_region(synth, 1.0, 0.0).is_none());
}

#[test]
fn a_tempo_curve_moves_in_a_straight_line_to_the_next_change() {
    let mut p = Project::empty();
    p.tempo = 100.0;
    p.add_tempo_change(16.0, 140.0);
    p.add_tempo_change(32.0, 80.0);
    p.set_tempo_ramp(0, true);
    assert_eq!(p.tempo_at(0.0), 100.0);
    assert_eq!(p.tempo_at(8.0), 120.0);
    assert_eq!(p.tempo_at(15.99).round(), 140.0);
    assert_eq!(p.tempo_at(16.0), 140.0, "the second segment holds");
    assert_eq!(p.tempo_at(40.0), 80.0);
    // The engine integrates the same curve: 16 beats from 100 to 140 BPM.
    let map = p.tempo_map();
    let secs = 60.0 * 16.0 / 40.0 * (140.0f64 / 100.0).ln();
    assert!((map.seconds_at(16.0) - secs).abs() < 1e-9);
    assert!((map.tempo_at(8.0) - 120.0).abs() < 1e-4);
    // The last change has nothing to ramp to.
    let last = p.tempo_changes.len();
    p.set_tempo_ramp(last, true);
    assert!(!p.tempo_changes[last - 1].ramp);
    // Dragging the tempo on a curve moves the curve's start by as much as the display.
    p.set_tempo_at(8.0, 130.0);
    assert_eq!(p.tempo, 110.0);
    assert_eq!(p.tempo_at(8.0), 125.0);
}

#[test]
fn the_smpte_display_follows_the_tempo_map_rate_and_start() {
    use prowave_engine::SmpteRate;
    let mut p = Project::empty();
    p.tempo = 120.0;
    p.position_beats = 0.0;
    assert_eq!(p.timecode(), "01:00:00:00.00", "the default start");
    p.position_beats = 2.0;
    assert_eq!(p.timecode(), "01:00:01:00.00");
    // A slower tempo after beat 4 stretches the seconds: 4 beats at 120 = 2 s, then 2
    // beats at 60 = 2 s.
    p.add_tempo_change(4.0, 60.0);
    p.position_beats = 6.0;
    assert_eq!(p.timecode(), "01:00:04:00.00");
    // A half frame (40 ms at 25 fps is a frame; 20 ms is half of one = subframe 40).
    p.position_beats = 0.04;
    assert_eq!(p.timecode(), "01:00:00:00.40");
    // Another start and rate.
    p.smpte_start = [0, 0, 0, 0];
    p.smpte_rate = SmpteRate::Fps30;
    p.position_beats = 2.0;
    assert_eq!(p.timecode(), "00:00:01:00.00");
    p.smpte_rate = SmpteRate::Fps29_97Drop;
    p.smpte_start = [0, 1, 0, 2];
    assert_eq!(p.smpte_offset_frames(), 1800);
    p.position_beats = 0.0;
    assert_eq!(p.timecode(), "00:01:00;02.00", "drop frame has a semicolon");
    // A tempo curve: 100 -> 200 BPM over 16 beats takes 60 * 16 / 100 * ln 2 seconds.
    let mut c = Project::empty();
    c.smpte_start = [0, 0, 0, 0];
    c.smpte_rate = SmpteRate::Fps24;
    c.tempo = 100.0;
    c.add_tempo_change(16.0, 200.0);
    c.set_tempo_ramp(0, true);
    c.position_beats = 16.0;
    let secs = 60.0 * 16.0 / 100.0 * 2f64.ln();
    let frames = (secs * 24.0).floor() as u32;
    let expect = format!("00:00:{:02}:{:02}", frames / 24, frames % 24);
    assert!(
        c.timecode().starts_with(&expect),
        "{} vs {expect}",
        c.timecode()
    );
}

#[test]
fn a_tempo_change_inside_a_curve_keeps_the_curve_going() {
    let mut p = Project::empty();
    p.tempo = 60.0;
    p.add_tempo_change(32.0, 120.0);
    p.set_tempo_ramp(0, true);
    let i = p.add_tempo_change(16.0, 90.0);
    assert!(p.tempo_ramp && p.tempo_changes[i].ramp);
    assert_eq!(p.tempo_at(8.0), 75.0);
    assert_eq!(p.tempo_at(24.0), 105.0);
    // Deleting the end of the curve leaves a point with nothing to ramp to.
    p.tempo_changes.pop();
    p.tidy_tempo();
    assert!(!p.tempo_changes[0].ramp);
    assert_eq!(p.tempo_at(100.0), 90.0);
    p.tempo_changes.clear();
    p.tidy_tempo();
    assert!(!p.tempo_ramp);
}

#[test]
fn markers_are_named_kept_in_order_and_navigable() {
    let mut p = Project::empty();
    assert_eq!(p.add_marker(16.0), 0);
    assert_eq!(p.add_marker(4.0), 0, "sorted by position");
    assert_eq!(p.add_marker(16.0), 1, "one marker per position");
    let names: Vec<&str> = p.markers.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Marker 2", "Marker 1"]);
    assert_ne!(p.markers[0].color, p.markers[1].color);
    assert_eq!(p.marker_at(2.0), None);
    assert_eq!(p.marker_at(4.0), Some(0));
    assert_eq!(p.marker_at(30.0), Some(1));
    assert_eq!(p.next_marker(4.0), Some(16.0));
    assert_eq!(p.next_marker(16.0), None);
    assert_eq!(p.previous_marker(16.0), Some(4.0));
    assert_eq!(p.previous_marker(4.0), None);
    // A deleted name is reused.
    p.markers.remove(1);
    p.add_marker(32.0);
    assert_eq!(p.markers[1].name, "Marker 1");
}

#[test]
fn tidy_markers_sorts_and_drops_bad_or_doubled_ones() {
    let mut p = Project::empty();
    for b in [8.0, -1.0, f64::NAN, 2.0, 8.0] {
        p.markers.push(Marker {
            beat: b,
            name: format!("{b}"),
            color: MARKER_COLORS[0],
        });
    }
    p.tidy_markers();
    let beats: Vec<f64> = p.markers.iter().map(|m| m.beat).collect();
    assert_eq!(beats, [2.0, 8.0]);
}

#[test]
fn normalize_brings_the_peak_to_full_scale() {
    let g = RegionParams::normalize_gain(0.5).unwrap();
    assert!((g - 6.0206).abs() < 1e-3, "half scale needs +6 dB, got {g}");
    assert_eq!(RegionParams::normalize_gain(1.0), Some(0.0));
    assert_eq!(RegionParams::normalize_gain(0.0), None, "silence");
    assert_eq!(RegionParams::normalize_gain(f32::NAN), None);
    assert_eq!(
        RegionParams::normalize_gain(1e-5),
        Some(MAX_REGION_GAIN),
        "never past +24 dB"
    );
    let edit = RegionParams {
        gain_db: -2.0,
        fade_in: 1.5,
        reverse: true,
        ..RegionParams::default()
    }
    .clip_edit();
    assert_eq!(
        (edit.gain_db, edit.fade_in_beats, edit.reverse),
        (-2.0, 1.5, true)
    );
}

#[test]
fn a_frame_in_which_nothing_changed_does_not_look_at_the_bars_again() {
    let mut p = Project::empty();
    let ti = p.add_track(TrackKind::Drummer);
    let ri = p.add_generated_region(ti, true, 1.0).unwrap();
    assert!(!p.refresh_generated());
    let g = p.tracks[ti].regions[ri].generated.as_ref().unwrap();
    let r = &p.tracks[ti].regions[ri];
    assert_eq!(
        g.seen,
        (r.start_bar.to_bits(), r.len_bars.to_bits(), p.song_rev)
    );
    // Break the stored key on purpose: while the fingerprint matches, it is not looked at...
    p.tracks[ti].regions[ri]
        .generated
        .as_mut()
        .unwrap()
        .made_for ^= 1;
    assert!(!p.refresh_generated(), "same bars, same song: no look");
    // ...and a change of the region or the song brings the comparison (and the new notes).
    p.tracks[ti].regions[ri].len_bars = 6.0;
    assert!(p.refresh_generated());
    p.tracks[ti].regions[ri]
        .generated
        .as_mut()
        .unwrap()
        .made_for ^= 1;
    p.song_rev += 1;
    assert!(p.refresh_generated());
}
