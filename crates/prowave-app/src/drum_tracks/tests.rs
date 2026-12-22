use super::*;

/// An Instrument track with the starting kit, after an audio track.
fn drum_project() -> (Project, usize) {
    let mut p = Project::empty();
    p.tracks[0].kind = TrackKind::Audio;
    let i = p.add_track(TrackKind::Instrument);
    p.tracks[i].drums = Some(DrumsUse::new());
    assert!(p.sync_pad_tracks());
    (p, i)
}

fn sounding(kit: &DrumsUse) -> Vec<usize> {
    (0..PADS).filter(|&p| has_sound(kit, p)).collect()
}

fn pads_of(p: &Project, parent: usize) -> Vec<usize> {
    p.pad_tracks(parent).map(|(_, pad)| pad).collect()
}

fn set_kind(p: &mut Project, parent: usize, pad: usize, kind: PadKind) {
    let mut kit = p.tracks[parent].drums.clone().expect("a kit");
    kit.pads[pad].settings = kind.settings();
    p.set_drums(parent, kit);
}

#[test]
fn a_drum_machine_becomes_a_closed_stack_with_a_track_per_pad_in_pad_order() {
    let (mut p, i) = drum_project();
    let kit = p.tracks[i].drums.clone().expect("a kit");
    assert!(is_drum_stack(&p.tracks[i]) && p.tracks[i].folded);
    let bus = p.tracks[i].aux_bus;
    assert!(bus > 0);
    assert_eq!(p.aux_bus_of(i), bus, "the bus is taken");
    assert_eq!(pads_of(&p, i), sounding(&kit));
    for (t, pad) in p.pad_tracks(i) {
        let t = &p.tracks[t];
        assert_eq!(
            (t.name.clone(), t.output, t.indent),
            (kit.pad_label(pad), bus, 1)
        );
    }
    let channels = p.drum_channels(i);
    assert_eq!(usize::from(channels[0]), i + 1);
    assert_eq!(
        channels.iter().filter(|&&c| c != NO_CHANNEL).count(),
        sounding(&kit).len()
    );
    assert_eq!(p.drum_channels(0), [NO_CHANNEL; PADS]);
    let rev = p.song_rev;
    assert!(!p.sync_pad_tracks(), "nothing more to do");
    assert_eq!(p.song_rev, rev);
}

#[test]
fn pads_that_gain_or_lose_a_sound_gain_or_lose_their_track() {
    let (mut p, i) = drum_project();
    let kit = p.tracks[i].drums.clone().expect("a kit");
    let used = sounding(&kit);
    let first = used[1];
    let after = p.tracks.len();
    // A track after the stack stays after it.
    let other = p.add_track(TrackKind::Audio);
    assert_eq!(other, after);
    p.tracks[other].name = "Voice".into();
    set_kind(&mut p, i, first, PadKind::Empty);
    assert!(p.sync_pad_tracks());
    assert_eq!(p.pad_track(i, first), None);
    set_kind(&mut p, i, first, PadKind::Clap);
    assert!(p.sync_pad_tracks());
    assert_eq!(pads_of(&p, i), used, "back in its place");
    let t = p.pad_track(i, first).expect("a track");
    assert_eq!(p.tracks[t].name, crate::i18n::tr("Clap"));
    assert_eq!(p.tracks.last().map(|t| t.name.as_str()), Some("Voice"));
    // A track the user named keeps its name when the sound changes.
    p.tracks[t].name = "My hit".into();
    set_kind(&mut p, i, first, PadKind::Cowbell);
    assert_eq!(p.tracks[t].name, "My hit");
    // A pad's track with regions is kept when the pad is emptied.
    assert!(p.add_midi_region(t, 1.0, 1.0).is_some());
    set_kind(&mut p, i, first, PadKind::Empty);
    p.sync_pad_tracks();
    assert_eq!(p.pad_track(i, first), Some(t));
}

#[test]
fn a_muted_or_soloed_stack_reaches_its_pads_and_a_soloed_pad_its_stack() {
    let (mut p, i) = drum_project();
    let pad = p.pad_track(i, 0).expect("kick");
    let snare = p.pad_track(i, 2).expect("snare");
    p.tracks[i].mute = true;
    assert!(p.track_mix_of(pad).1);
    p.tracks[i].mute = false;
    p.tracks[pad].solo = true;
    assert!(p.track_mix_of(i).2, "heard through the stack's strip");
    assert!(!p.track_mix_of(snare).2);
    p.tracks[pad].solo = false;
    p.tracks[i].solo = true;
    assert!(p.track_mix_of(snare).2);
}

#[test]
fn deleting_a_pads_track_empties_the_pad_and_deleting_the_stack_takes_its_pads() {
    let (mut p, i) = drum_project();
    let snare = p.pad_track(i, 2).expect("snare");
    assert!(p.delete_track(snare));
    let kit = p.tracks[i].drums.as_ref().expect("a kit");
    assert_eq!(kit.pads[2].settings.kind, PadKind::Empty);
    assert!(!p.sync_pad_tracks(), "nothing to add or take away");
    // A pad's track with regions stays, as an ordinary track.
    let kick = p.pad_track(i, 0).expect("kick");
    assert!(p.add_midi_region(kick, 1.0, 1.0).is_some());
    p.tracks[kick].name = "Kick beat".into();
    assert!(p.delete_track(i));
    let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    let t = &p.tracks[1];
    assert_eq!(
        (t.name.as_str(), t.pad, t.indent, t.output),
        ("Kick beat", None, 0, 0)
    );
    assert!(!p.sync_pad_tracks());
}

#[test]
fn a_copy_of_a_drum_machine_has_pads_and_a_bus_of_its_own() {
    let (mut p, i) = drum_project();
    let kick = p.pad_track(i, 0).expect("kick");
    p.tracks[kick].volume_db = -6.0;
    assert!(p.add_midi_region(kick, 1.0, 1.0).is_some());
    let count = p.tracks.len();
    assert!(p.duplicate_drum_stack(i, false));
    let copy = p.selected_track;
    assert_eq!(copy, p.folder_end(i));
    assert_eq!(p.tracks.len(), count + (count - i));
    assert_ne!(p.tracks[copy].aux_bus, p.tracks[i].aux_bus);
    let new = p.pad_track(copy, 0).expect("kick");
    assert_eq!(p.tracks[new].output, p.tracks[copy].aux_bus);
    assert_eq!(p.tracks[new].volume_db, -6.0);
    assert!(p.tracks[new].regions.is_empty());
    assert!(!p.sync_pad_tracks());
    assert!(!p.duplicate_drum_stack(0, true), "not a drum machine");
}

#[test]
fn a_track_that_loses_its_drum_machine_gives_up_the_stack() {
    let (mut p, i) = drum_project();
    let kick = p.pad_track(i, 0).expect("kick");
    assert!(p.add_midi_region(kick, 1.0, 1.0).is_some());
    p.tracks[i].drums = None;
    assert!(p.sync_pad_tracks());
    assert_eq!(p.tracks.len(), 3);
    let t = &p.tracks[i];
    assert!(!t.summing_stack && t.aux_bus == 0);
    assert_eq!(
        (p.tracks[2].pad, p.tracks[2].indent, p.tracks[2].output),
        (None, 0, 0)
    );
}

#[test]
fn a_pads_track_given_an_instrument_plays_that_and_leaves_the_pad_empty() {
    let (mut p, i) = drum_project();
    let kick = p.pad_track(i, 0).expect("kick");
    assert_eq!(
        crate::instrument_slot::current(&p.tracks[kick]),
        crate::instrument_slot::Instrument::Pad
    );
    crate::instrument_slot::pick(
        &mut p.tracks[kick],
        crate::instrument_slot::Instrument::ElectricPiano,
    );
    assert!(p.sync_pad_tracks());
    assert_eq!(p.tracks[kick].pad, None);
    assert!(p.tracks[kick].epiano.is_some());
    let kit = p.tracks[i].drums.as_ref().expect("a kit");
    assert_eq!(kit.pads[0].settings.kind, PadKind::Empty);
    assert_eq!(p.pad_track(i, 0), None);
}

#[test]
fn a_pads_track_dragged_out_goes_back_into_its_stack() {
    let (mut p, i) = drum_project();
    let kick = p.pad_track(i, 0).expect("kick");
    let count = p.tracks.len();
    let mut t = p.tracks.remove(kick);
    t.indent = 0;
    p.tracks.insert(0, t);
    assert!(p.sync_pad_tracks());
    assert_eq!(p.tracks.len(), count);
    assert!(is_drum_stack(&p.tracks[i]));
    assert!(p.pad_track(i, 0).is_some());
}
