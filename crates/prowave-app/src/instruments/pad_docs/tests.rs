use crate::waker::Waker;
use std::path::Path;

use prowave_engine::drum_machine::PADS;
use prowave_project::InsertDoc;

use super::*;
use crate::model::{Insert, TrackKind};

fn sliced_kit(path: &Path) -> DrumsUse {
    let mut kit = DrumsUse::new();
    kit.pads[1].set_sound(1, path);
    if let Some(s) = kit.pads[1].sampler.as_mut() {
        if let SamplerSource::Quick(q) = &mut s.source {
            q.mode = QuickMode::Slice;
            q.slices = vec![100, 200];
        }
        s.settings.lfos[0].rate_hz = 7.0;
        s.settings.matrix[0].amount = 0.5;
        s.params[dial::LEVEL] = -6.0;
    }
    kit
}

#[test]
fn the_pads_and_their_quick_samplers_come_back() {
    let mut kit = sliced_kit(Path::new("/k/x.wav"));
    kit.pads[0].settings.tune = -3.0;
    kit.pads[0].settings.filter = Some(FilterMode::HighPass);
    kit.pads[PADS - 1].settings = PadKind::Cowbell.settings();
    let doc = drums_doc(&kit);
    assert_eq!(doc.pads.len(), PADS);
    assert_eq!(drums_of(&doc), kit);
    // Fewer pads, unknown drums and settings out of range.
    let mut short = DrumsDoc {
        pads: doc.pads[..2].to_vec(),
    };
    short.pads[0].kind = "Theremin".into();
    short.pads[1].tune = f32::NAN;
    let got = drums_of(&short);
    assert_eq!(got.pads[0], DrumsUse::new().pads[0]);
    assert!(got.pads[1].settings.tune.is_finite());
    assert_eq!(got.pads[2..], DrumsUse::new().pads[2..]);
}

/// A second of silence at 48 kHz.
fn silence() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("loop.wav");
    prowave_engine::write_wav(&path, &vec![0.0; 96_000], 48_000).expect("write");
    (dir, path)
}

#[test]
fn a_sample_pad_of_an_older_file_becomes_a_quick_sampler_that_plays_the_same_part() {
    let (_dir, path) = silence();
    let pad = PadDoc {
        kind: "Sample".into(),
        sample: Some(path.to_string_lossy().into_owned()),
        start: 0.25,
        end: 0.75,
        reverse: true,
        gate: true,
        looped: true,
        loop_start: 0.5,
        attack_ms: 20.0,
        release_ms: 500.0,
        tone: 0.5,
        ..PadDoc::default()
    };
    let kit = drums_of(&DrumsDoc {
        pads: vec![pad.clone()],
    });
    let q = kit.pads[0].quick().expect("a Quick Sampler");
    assert_eq!(q.mode, QuickMode::Classic);
    assert_eq!((q.start, q.end), (12_000, 36_000));
    assert_eq!((q.looped, q.loop_start, q.loop_end), (true, 24_000, 0));
    assert_eq!((q.reverse, q.root), (true, key_of(0)));
    let used = kit.pads[0].sampler.as_ref().expect("its sampler");
    assert_eq!(used.params[dial::ATTACK], 20.0);
    assert_eq!(used.params[dial::RELEASE], 500.0);
    assert!(used.settings.filter.on, "Tone was a low-pass");
    assert_eq!(used.settings.filter.cutoff_hz, 2_000.0);
    // A One Shot with a short Length plays that much of its part; a file that is gone keeps
    // the whole.
    let short = PadDoc {
        gate: false,
        looped: false,
        decay: 0.5,
        reverse: false,
        ..pad.clone()
    };
    let gone = PadDoc {
        sample: Some("/nowhere/x.wav".into()),
        ..pad
    };
    let kit = drums_of(&DrumsDoc {
        pads: vec![short, gone],
    });
    let q = kit.pads[0].quick().expect("a Quick Sampler");
    assert_eq!(
        (q.mode, q.start, q.end),
        (QuickMode::OneShot, 12_000, 24_000)
    );
    let q = kit.pads[1].quick().expect("a Quick Sampler");
    assert_eq!((q.start, q.end), (0, 0));
}

fn drum_project() -> (Project, usize) {
    let mut p = Project::empty();
    p.tracks[0].kind = TrackKind::Audio;
    let i = p.add_track(TrackKind::Instrument);
    p.tracks[i].drums = Some(DrumsUse::new());
    p.sync_pad_tracks();
    (p, i)
}

#[test]
fn the_pads_tracks_and_their_strips_are_saved_with_the_project() {
    let (mut p, i) = drum_project();
    let kick = p.pad_track(i, 0).expect("kick");
    p.tracks[kick].volume_db = -4.0;
    p.tracks[kick].inserts = vec![Insert::new(prowave_engine::FxKind::Gate)];
    p.tracks[i].folded = false;
    let (doc, _) = crate::project_io::to_doc(&p);
    let waker = Waker::default();
    let (q, warnings) = crate::project_io::from_doc(&doc, Path::new(""), &waker);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(q.tracks.len(), p.tracks.len());
    assert!(crate::drum_tracks::is_drum_stack(&q.tracks[i]) && !q.tracks[i].folded);
    assert_eq!(q.tracks[i].aux_bus, p.tracks[i].aux_bus);
    assert_eq!(q.drum_channels(i), p.drum_channels(i));
    let t = &q.tracks[kick];
    assert_eq!((t.pad, t.volume_db, t.inserts.len()), (Some(0), -4.0, 1));
}

#[test]
fn an_older_project_gets_its_pads_tracks_with_their_strips() {
    let (p, i) = drum_project();
    let (mut doc, _) = crate::project_io::to_doc(&p);
    // As a file from before pads had tracks: one track, the strips with the kit.
    doc.tracks.truncate(i + 1);
    let t = &mut doc.tracks[i];
    (t.summing_stack, t.aux_bus, t.folded) = (false, 0, false);
    let kick = &mut t.drums.as_mut().expect("a kit").pads[0];
    (kick.level_db, kick.pan, kick.mute) = (-5.0, 0.5, true);
    kick.inserts = vec![InsertDoc {
        kind: "Gate".into(),
        ..InsertDoc::default()
    }];
    kick.sends = vec![PadSendDoc { bus: 9, level: 0.3 }];
    let waker = Waker::default();
    let (q, _) = crate::project_io::from_doc(&doc, Path::new(""), &waker);
    let kick = q.pad_track(i, 0).expect("kick's track");
    let t = &q.tracks[kick];
    assert_eq!((t.volume_db, t.pan, t.mute), (-5.0, 0.5, true));
    assert_eq!(
        t.sends.first().map(|s| (s.bus, s.level)),
        Some((Some(9), 0.3))
    );
    assert!(
        q.tracks
            .iter()
            .any(|t| t.kind == TrackKind::Aux && t.aux_bus == 9),
        "the bus it sends to is played"
    );
    let snare = q.pad_track(i, 2).expect("snare's track");
    assert_eq!(q.tracks[snare].volume_db, 0.0);
}

#[test]
fn a_patch_of_a_drum_machine_keeps_its_pads_strips() {
    let (mut p, i) = drum_project();
    let kick = p.pad_track(i, 0).expect("kick");
    p.tracks[kick].volume_db = -7.0;
    let dir = tempfile::tempdir().expect("dir");
    let path = crate::library::user::save_track(dir.path(), "Kit", &p, i).expect("save");
    let strips = crate::library::user::pad_strips(&path).expect("a drum patch");
    assert_eq!(strips.pads[0].level_db, -7.0);
    p.tracks[kick].volume_db = 0.0;
    strips_from(&mut p, i, &strips);
    assert_eq!(p.tracks[kick].volume_db, -7.0);
}
