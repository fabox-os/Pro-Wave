use std::path::Path;

use super::*;
use crate::drum_kit::{build_machine, pad_sampler};

/// A second with three hits of falling level, at 48 kHz.
fn three_hits(path: &Path) {
    let mut samples = vec![0.0f32; 96_000];
    for (n, at) in [2_000usize, 16_000, 32_000].into_iter().enumerate() {
        for i in 0..4_000 {
            let v = (0.8 - 0.3 * n as f32) * (-(i as f32) / 800.0).exp() * (i as f32 * 1.3).sin();
            samples[2 * (at + i)] = v;
            samples[2 * (at + i) + 1] = v;
        }
    }
    prowave_engine::write_wav(path, &samples, 48_000).expect("write");
}

fn sliced(pad: usize, path: &Path) -> SamplerUse {
    let mut sampler = pad_sampler(pad, path.to_path_buf());
    if let SamplerSource::Quick(q) = &mut sampler.source {
        q.mode = QuickMode::Slice;
        q.slices = vec![16_000, 32_000];
    }
    sampler.settings.filter.on = true;
    sampler.settings.filter.cutoff_hz = 12_000.0;
    sampler
}

fn part(kit: &DrumsUse, pad: usize) -> (u32, u32) {
    let q = kit.pads[pad].quick().expect("a Quick Sampler");
    (q.start, q.end)
}

#[test]
fn slices_go_onto_this_pad_and_the_next_ones_and_play() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("loop.wav");
    three_hits(&path);
    let mut kit = DrumsUse::new();
    kit.pads[1].settings.tune = 2.0;
    spread(&mut kit, 1, &sliced(1, &path), 48_000);
    assert_eq!(part(&kit, 1), (0, 16_000));
    assert_eq!(part(&kit, 2), (16_000, 32_000));
    assert_eq!(part(&kit, 3), (32_000, 0), "the end of the file is 0");
    for (pad, made) in kit.pads.iter().enumerate().take(4).skip(1) {
        let q = made.quick().expect("a Quick Sampler");
        assert_eq!((q.mode, q.root), (QuickMode::OneShot, key_of(pad)));
        assert!(q.slices.is_empty());
        let sampler = made.sampler.as_ref().expect("its sampler");
        assert!(sampler.settings.filter.on, "with the filter");
    }
    assert_eq!(kit.pads[4].sample(), None);
    let mut machine = build_machine(&kit, 48_000.0);
    machine.note_on(key_of(3), 127);
    let out: Vec<f32> = (0..4_000).map(|_| machine.render().0).collect();
    assert!(out.iter().any(|v| v.abs() > 0.05), "the third slice sounds");
    // The last pad takes what fits.
    let last = PADS - 1;
    spread(&mut kit, last, &sliced(last, &path), 48_000);
    assert_eq!(part(&kit, last), (0, 16_000));
}

#[test]
fn a_tracks_slices_go_onto_the_pads_of_a_new_drum_machine() {
    let mut p = Project::empty();
    let mut s = UiState::new();
    let tracks = p.tracks.len();
    let sampler = sliced(0, Path::new("/a.wav"));
    to_pads(&mut p, &mut s, Host::Track(0), &sampler, 48_000);
    assert_eq!(p.tracks.len(), tracks + 1);
    let new = s.show_drum_machine.expect("its window opens");
    let kit = p.tracks[new].drums.as_ref().expect("a drum machine");
    assert_eq!(part(kit, 0), (0, 16_000));
    assert_eq!(part(kit, 2), (32_000, 0));
    assert_eq!(kit.pads[3].settings.kind, PadKind::Empty);
    // Three pads with a sound, three subtracks.
    p.sync_pad_tracks();
    assert_eq!(p.pad_tracks(new).count(), 3);
}
