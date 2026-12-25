use super::*;
use crate::drum_kit::DrumsUse;
use crate::instruments::dropped::drop_file;
use crate::instruments::quick_window::{self, Host};
use crate::model::TrackKind;
use crate::ViewState;
use prowave_engine::drum_machine::PadKind;
use prowave_engine::sample_file::{read_sample, SampleData};
use prowave_engine::{Capture, SyntheticInput};
use std::cell::RefCell;
use std::path::Path;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

fn kit_project() -> (Project, ViewState) {
    let mut p = Project::empty();
    p.tracks[0].kind = TrackKind::Instrument;
    p.tracks[0].drums = Some(DrumsUse::new());
    p.sync_pad_tracks();
    (p, ViewState::new())
}

fn pads(p: &Project) -> &DrumsUse {
    p.tracks[0].drums.as_ref().expect("a drum machine")
}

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

fn synthetic(s: &mut ViewState) -> Rc<RefCell<Option<SyntheticInput>>> {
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
    quick_window::finish_recording(&mut p, &mut s, Host::Pad { track: 0, pad: 5 });
    assert_eq!(s.instruments.error, None);
    let pad = &pads(&p).pads[5];
    let path = pad.sample().expect("recorded onto the pad").to_path_buf();
    assert_eq!(pad.settings.kind, PadKind::Sample);
    assert_eq!(read(&path).frames, take, "every frame, as it came");
    // Saving takes the file into the project.
    let (doc, media) = crate::project_io::to_doc(&p);
    let saved = doc.tracks[0].drums.as_ref().expect("saved").pads[5]
        .sampler
        .as_ref()
        .expect("its sampler")
        .path
        .clone();
    assert!(saved.starts_with("media/assets/"), "{saved}");
    assert!(media.iter().any(|m| m.zip_path == saved));
}

#[test]
fn the_quick_sampler_records_from_the_input_too() {
    let (mut p, mut s) = (Project::empty(), ViewState::new());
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

fn write(name: &str, frames: &[[f32; 2]]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(name);
    let flat: Vec<f32> = frames.iter().flatten().copied().collect();
    prowave_engine::write_wav(&path, &flat, 48_000).expect("write");
    (dir, path)
}

#[test]
fn a_loaded_pad_keeps_its_strip_without_changing_the_kit() {
    let (_dir, path) = write("hits.wav", &hits());
    let (mut p, mut s) = kit_project();
    let strip = p.pad_track(0, 2).expect("the snare's track");
    (p.tracks[strip].volume_db, p.tracks[strip].pan) = (-3.0, 0.5);
    open(&mut s, 0, 2);
    load(&mut p, &mut s, 0, 2, &path);
    let pad = &pads(&p).pads[2];
    assert_eq!(pad.settings.kind, PadKind::Sample);
    assert_eq!(pad.sample(), Some(path.as_path()));
    let t = &p.tracks[strip];
    assert_eq!((t.volume_db, t.pan), (-3.0, 0.5));
    assert_eq!(t.name, "hits.wav", "the track is named after the sound");
    // A file that is no sound leaves the pad as it was.
    load(&mut p, &mut s, 0, 2, Path::new("/nowhere/x.wav"));
    assert!(s.instruments.error.take().is_some());
    assert_eq!(pads(&p).pads[2].sample(), Some(path.as_path()));
}

#[test]
fn a_file_dropped_from_outside_goes_into_the_open_quick_sampler() {
    let (_dir, path) = write("drop.wav", &hits());
    // Onto a pad's window.
    let (mut p, mut s) = kit_project();
    open(&mut s, 0, 7);
    assert!(drop_file(&mut p, &mut s, &path), "taken");
    assert_eq!(pads(&p).pads[7].sample(), Some(path.as_path()));
    // Onto a track's Quick Sampler window.
    let (mut p, mut s) = (Project::empty(), ViewState::new());
    s.instruments.quick = Some(0);
    assert!(drop_file(&mut p, &mut s, &path));
    assert!(p.tracks[0].sampler.is_some());
    // With no window open it is left to the import.
    let (mut p, mut s) = (Project::empty(), ViewState::new());
    assert!(!drop_file(&mut p, &mut s, &path));
}
