use super::*;
use crate::instruments::quick::QuickMode;
use crate::sampler_load::SamplerSource;
use prowave_engine::drum_machine::DrumMachine;
use prowave_engine::drum_machine::PadKind;
use prowave_engine::sampler::defaults;

fn wav(frames: usize) -> Vec<u8> {
    let data = frames as u32 * 4;
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&(36 + data).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&3u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&48_000u32.to_le_bytes());
    v.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
    v.extend_from_slice(&4u16.to_le_bytes());
    v.extend_from_slice(&32u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data.to_le_bytes());
    for i in 0..frames {
        v.extend_from_slice(&(if i < 300 { 0.7f32 } else { 0.2 }).to_le_bytes());
    }
    v
}

fn frames_of(machine: &mut DrumMachine, n: usize) -> Vec<f32> {
    (0..n).map(|_| machine.render().0).collect()
}

#[test]
fn the_starting_kit_is_the_general_midi_layout_named_after_its_drums() {
    let kit = DrumsUse::new();
    assert_eq!(kit.pads.len(), 48);
    assert_eq!(kit.pad_name(0), "Kick");
    assert_eq!(kit.pad_name(6), "Closed Hi-Hat");
    assert_eq!(kit.pad_name(10), "Open Hi-Hat");
    assert_eq!(kit.pad_name(99), "");
    assert!(kit.sample_pads().is_empty());
    assert_eq!(DrumsUse::default(), kit);
}

#[test]
fn a_sample_pad_is_a_quick_sampler_named_after_its_file_and_it_plays() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("snap.wav");
    std::fs::write(&file, wav(9_600)).expect("write");
    let mut kit = DrumsUse::new();
    kit.pads[1].set_sound(1, &file);
    assert_eq!(kit.pads[1].settings.kind, PadKind::Sample);
    let q = kit.pads[1].quick().expect("a Quick Sampler");
    assert_eq!((q.mode, q.root, q.slice_key), (QuickMode::OneShot, 37, 37));
    assert_eq!(kit.pad_name(1), "snap.wav");
    assert_eq!(kit.sample_pads(), vec![(1, file.clone())]);
    // A sample pad with no file keeps the name of its kind and is not listed.
    kit.pads[2].settings = PadKind::Sample.settings();
    assert_eq!(kit.pad_name(2), "Sample");
    assert_eq!(kit.sample_pads().len(), 1);
    let mut machine = build_machine(&kit, 48_000.0);
    machine.note_on(37, 127);
    let x = frames_of(&mut machine, 4_800);
    assert!(x.iter().any(|v| v.abs() > 0.1), "the sample pad sounds");
    machine.note_on(38, 127);
    assert_eq!(
        machine.active_voices(),
        1,
        "a sample pad with no file is silent"
    );
    assert!(error(&file).is_none());
    assert!(check_sample(&file).is_ok());
    // Another sound keeps how the pad plays; the trim starts again.
    if let Some(SamplerSource::Quick(q)) = kit.pads[1].sampler.as_mut().map(|s| &mut s.source) {
        (q.mode, q.start, q.reverse) = (QuickMode::Classic, 100, true);
    }
    kit.pads[1].set_sound(1, &file);
    let q = kit.pads[1].quick().expect("a Quick Sampler");
    assert_eq!((q.mode, q.start, q.reverse), (QuickMode::Classic, 0, false));
}

#[test]
fn a_sliced_pad_plays_its_first_slice_and_its_keys_the_others() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("loop.wav");
    std::fs::write(&file, wav(9_600)).expect("write");
    let mut kit = DrumsUse::new();
    kit.pads[4].set_sound(4, &file);
    let sampler = kit.pads[4].sampler.as_mut().expect("a sampler");
    if let SamplerSource::Quick(q) = &mut sampler.source {
        q.mode = QuickMode::Slice;
        q.slices = vec![4_800];
        // Moved: the pad still plays the first slice.
        q.slice_key = 60;
    }
    let mut machine = build_machine(&kit, 48_000.0);
    machine.note_on(40, 127);
    let first = frames_of(&mut machine, 100)[50];
    machine.all_notes_off();
    frames_of(&mut machine, 4_800);
    machine.pad_note_on(4, 61, 127);
    let second = frames_of(&mut machine, 100)[50];
    assert!(first > second * 2.0 && second > 0.0, "{first} {second}");
}

#[test]
fn a_machine_is_built_again_only_for_what_cannot_move_while_it_plays() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("snap.wav");
    std::fs::write(&file, wav(9_600)).expect("write");
    let mut kit = DrumsUse::new();
    kit.pads[1].set_sound(1, &file);
    let mut moved = kit.clone();
    moved.pads[0].settings.tune = 3.0;
    if let Some(s) = moved.pads[1].sampler.as_mut() {
        s.params = defaults();
        s.params[0] = -6.0;
        s.settings.lfos[0].rate_hz = 7.0;
    }
    assert!(kit.same_machine(&moved), "dials and settings move live");
    let mut trimmed = kit.clone();
    if let Some(SamplerSource::Quick(q)) = trimmed.pads[1].sampler.as_mut().map(|s| &mut s.source) {
        q.start = 10;
    }
    assert!(!kit.same_machine(&trimmed));
    let mut drum = kit.clone();
    drum.pads[0].settings.kind = PadKind::Clap;
    assert!(!kit.same_machine(&drum));
}

#[test]
fn a_missing_or_a_broken_sample_is_reported_and_the_pad_is_silent() {
    let dir = tempfile::tempdir().expect("temp dir");
    let gone = dir.path().join("gone.wav");
    let junk = dir.path().join("junk.wav");
    std::fs::write(&junk, b"nope").expect("write");
    let mut kit = DrumsUse::new();
    for (i, p) in [&gone, &junk].into_iter().enumerate() {
        kit.pads[i].set_sound(i, p);
    }
    let mut machine = build_machine(&kit, 48_000.0);
    for key in [36u8, 37] {
        machine.note_on(key, 127);
    }
    assert_eq!(machine.active_voices(), 0);
    for p in [&gone, &junk] {
        assert!(error(p).is_some(), "{}", p.display());
    }
    assert!(check_sample(&gone).is_err());
}
