use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use prowave_engine::sample_file::{read_sample, SampleData};
use prowave_engine::{Capture, SyntheticInput};

use super::*;
use crate::ui_test::Harness;

fn kit_project() -> (Project, UiState) {
    let mut p = Project::empty();
    let mut kit = DrumsUse::new();
    kit.pads[2].settings.level_db = -3.0;
    kit.pads[2].settings.pan = 0.5;
    p.tracks[0].drums = Some(kit);
    (p, UiState::new())
}

fn pads(p: &Project) -> &DrumsUse {
    p.tracks[0].drums.as_ref().expect("a drum machine")
}

/// A second of sound with three hits, at 48 kHz.
fn hits() -> Vec<[f32; 2]> {
    let mut frames = vec![[0.0f32; 2]; 48_000];
    for at in [2_000usize, 16_000, 32_000] {
        for i in 0..4_000 {
            let v = 0.8 * (-(i as f32) / 800.0).exp() * ((i as f32) * 1.3).sin();
            frames[at + i] = [v, v];
        }
    }
    frames
}

fn write(name: &str, frames: &[[f32; 2]]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(name);
    let flat: Vec<f32> = frames.iter().flatten().copied().collect();
    prowave_engine::write_wav(&path, &flat, 48_000).expect("write");
    (dir, path)
}

#[test]
fn moved_handles_change_only_their_fractions() {
    let mut st = PadKind::Sample.settings();
    (st.start, st.end, st.gate, st.looped, st.loop_start) = (0.25, 1.0, true, true, 0.5);
    let q = as_quick(Path::new("a.wav"), &st, 1_000, 40);
    assert_eq!((q.start, q.end, q.loop_start, q.loop_end), (250, 0, 500, 0));
    assert_eq!((q.mode, q.root, q.looped), (QuickMode::Classic, 40, true));
    let mut moved = q.clone();
    (moved.end, moved.loop_end) = (900, 800);
    apply(&q, &moved, &mut st, 1_000);
    assert_eq!(
        (st.start, st.end, st.loop_start, st.loop_end),
        (0.25, 0.9, 0.5, 0.8)
    );
    st.gate = false;
    assert_eq!(
        as_quick(Path::new("a"), &st, 1_000, 40).mode,
        QuickMode::OneShot
    );
}

#[test]
fn a_loaded_pad_keeps_its_strip_and_its_window_draws_without_changing_the_kit() {
    let (_dir, path) = write("hits.wav", &hits());
    let (mut p, mut s) = kit_project();
    open(&mut s, 0, 2);
    load(&mut p, &mut s, 0, 2, &path);
    let pad = &pads(&p).pads[2];
    assert_eq!(pad.settings.kind, PadKind::Sample);
    assert_eq!((pad.settings.level_db, pad.settings.pan), (-3.0, 0.5));
    assert_eq!(pad.sample.as_deref(), Some(path.as_path()));
    // A file that is no sound leaves the pad as it was.
    load(&mut p, &mut s, 0, 2, Path::new("/nowhere/x.wav"));
    assert!(s.instruments.error.take().is_some());
    assert_eq!(pads(&p).pads[2].sample.as_deref(), Some(path.as_path()));

    let before = pads(&p).clone();
    let mut h = Harness::new(1200.0, 900.0);
    for _ in 0..50 {
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(s.instruments.pad_quick, Some((0, 2)));
    assert_eq!(pads(&p), &before, "drawing changes nothing");
    // Without a Drum Machine there is no window.
    p.tracks[0].drums = None;
    h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
    assert_eq!(s.instruments.pad_quick, None);
}

#[test]
fn slices_go_onto_this_pad_and_the_next_ones_and_play() {
    let (_dir, path) = write("loop.wav", &hits());
    let (mut p, mut s) = kit_project();
    load(&mut p, &mut s, 0, 1, &path);
    let Some(kit) = p.tracks[0].drums.as_mut() else {
        panic!("a drum machine");
    };
    kit.pads[1].settings.tune = 2.0;
    slice_to_pads(kit, 1, &[0, 16_000, 32_000], 48_000, 48_000);
    let part = |i: usize| (kit.pads[i].settings.start, kit.pads[i].settings.end);
    assert_eq!(part(1), (0.0, 1.0 / 3.0));
    assert_eq!(part(2), (1.0 / 3.0, 2.0 / 3.0));
    assert_eq!(part(3), (2.0 / 3.0, 1.0));
    assert!((1..4).all(|i| kit.pads[i].sample.as_ref() == Some(&path)));
    assert!((1..4).all(|i| kit.pads[i].settings.tune == 2.0 && !kit.pads[i].settings.gate));
    assert_eq!(kit.pads[2].settings.level_db, -3.0, "its own strip");
    assert_eq!(kit.pads[4].sample, None);
    let mut machine = crate::drum_kit::build_machine(kit, 48_000.0);
    machine.note_on(39, 127);
    let out: Vec<f32> = (0..24_000).map(|_| machine.render().0).collect();
    assert!(out.iter().any(|v| v.abs() > 0.1), "the third slice sounds");
    // The last pads take what fits.
    let last = PADS - 1;
    kit.pads[last] = kit.pads[1].clone();
    slice_to_pads(kit, last, &[0, 100], 48_000, 48_000);
    assert_eq!(kit.pads[last].settings.end, (100.0f64 / 48_000.0) as f32);
}

/// An input that is no device: what the test pushes is what the program hears.
fn synthetic(s: &mut UiState) -> Rc<RefCell<Option<SyntheticInput>>> {
    let input = Rc::new(RefCell::new(None));
    let out = input.clone();
    s.instruments.open_input = Some(Box::new(move |_| {
        let (capture, feed) = Capture::synthetic(2, 48_000);
        *out.borrow_mut() = Some(feed);
        Ok(capture)
    }));
    input
}

fn feed(input: &RefCell<Option<SyntheticInput>>, frames: &[[f32; 2]]) {
    let mut slot = input.borrow_mut();
    let Some(input) = slot.as_mut() else {
        panic!("the input was opened");
    };
    for block in frames.chunks(512) {
        input.push(&block.concat());
    }
}

fn read(path: &Path) -> Arc<SampleData> {
    Arc::new(read_sample(path).expect("a sound file"))
}

#[test]
fn what_is_recorded_from_the_input_plays_on_the_pad_and_is_saved_with_the_project() {
    let (mut p, mut s) = kit_project();
    let input = synthetic(&mut s);
    open(&mut s, 0, 5);
    s.instruments.pad_quick_view.recording = quick_window::begin_recording(&mut s);
    assert_eq!(s.instruments.error, None);
    assert!(s.instruments.pad_quick_view.recording.is_some());
    let take = hits();
    feed(&input, &take);
    finish_recording(&mut p, &mut s, 0, 5);
    assert_eq!(s.instruments.error, None);
    let pad = &pads(&p).pads[5];
    let path = pad.sample.clone().expect("recorded onto the pad");
    assert_eq!(pad.settings.kind, PadKind::Sample);
    assert_eq!(read(&path).frames, take, "every frame, as it came");
    // Saving takes the file into the project.
    let (doc, media) = crate::project_io::to_doc(&p);
    let saved = doc.tracks[0].drums.as_ref().expect("saved").pads[5]
        .sample
        .clone()
        .expect("its sample");
    assert!(saved.starts_with("media/assets/"), "{saved}");
    assert!(media.iter().any(|m| m.zip_path == saved));
}

#[test]
fn the_quick_sampler_records_from_the_input_too() {
    let (mut p, mut s) = (Project::empty(), UiState::new());
    let input = synthetic(&mut s);
    let mut recording = quick_window::begin_recording(&mut s).expect("starts");
    let take = hits();
    feed(&input, &take);
    assert!(recording.level() > 0.3, "the meter moves");
    let path = recording.stop().expect("a file");
    quick_window::load(&mut p, &mut s, 0, &path);
    let sampler = p.tracks[0].sampler.clone().expect("a Quick Sampler");
    let crate::sampler_load::SamplerSource::Quick(q) = &sampler.source else {
        panic!("a Quick Sampler");
    };
    assert_eq!(read(&q.path).frames, take);
    let (doc, media) = crate::project_io::to_doc(&p);
    let saved = &doc.tracks[0].sampler.as_ref().expect("saved").path;
    assert!(media.iter().any(|m| &m.zip_path == saved), "{saved}");
    // A device that cannot be opened is reported.
    s.instruments.open_input = Some(Box::new(|_| {
        Err(prowave_engine::CaptureError::NoInputDevice)
    }));
    assert!(quick_window::begin_recording(&mut s).is_none());
    assert!(s.instruments.error.is_some());
}

/// A file as a file manager's drop hands it over.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[test]
fn a_file_dropped_from_outside_goes_into_the_open_quick_sampler() {
    let (_dir, path) = write("drop.wav", &hits());
    let drop = |p: &mut Project, s: &mut UiState| {
        let mut rest = Vec::new();
        let input = egui::RawInput {
            dropped_files: vec![Arc::new(Dropped(path.clone()))],
            ..egui::RawInput::default()
        };
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(input, |ui| {
            rest = crate::instruments::take_drops(ui.ctx(), p, s);
        });
        out.textures_delta.clear();
        rest
    };
    // Onto a pad's window.
    let (mut p, mut s) = kit_project();
    open(&mut s, 0, 7);
    assert!(drop(&mut p, &mut s).is_empty(), "taken");
    assert_eq!(pads(&p).pads[7].sample.as_deref(), Some(path.as_path()));
    // Onto a track's Quick Sampler window.
    let (mut p, mut s) = (Project::empty(), UiState::new());
    s.instruments.quick = Some(0);
    assert!(drop(&mut p, &mut s).is_empty());
    assert!(p.tracks[0].sampler.is_some());
    // With no window open it is left to the import.
    let (mut p, mut s) = (Project::empty(), UiState::new());
    assert_eq!(drop(&mut p, &mut s), std::slice::from_ref(&path));
}
