use super::mapping::Mapping;
use super::*;
use crate::model::{Track, TrackKind};
use crate::waker::Waker;
use crate::ViewState;
use prowave_engine::sampler::Sampler;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn sine(dir: &str, name: &str, hz: f32) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("prowave-{dir}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    let path = dir.join(name);
    let samples: Vec<f32> = (0..48_000)
        .flat_map(|i| {
            let v = (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin() * 0.5;
            [v, v]
        })
        .collect();
    prowave_engine::write_wav(&path, &samples, 48_000).expect("write");
    (dir, path)
}

fn keys() -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    p.tracks.push(Track::new("Keys", TrackKind::Instrument));
    p.selected_track = 0;
    p
}

fn pitch(sampler: &SamplerUse, key: u8) -> f32 {
    let zones =
        crate::sampler_load::build_edited(&sampler.source, sampler.edit.as_deref()).expect("zones");
    let mut engine = Sampler::new(zones, 48_000.0, sampler.params);
    engine.set_settings(sampler.settings);
    engine.note_on(key, 100);
    let out: Vec<f32> = (0..24_000).map(|_| engine.render().0).collect();
    let rises = out.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    rises as f32 * 2.0
}

#[test]
fn a_loaded_instrument_plays_from_midi_and_comes_back_from_its_patch() {
    // The file name says it sits on A3 (440 Hz with C3 as middle C).
    let (dir, wav) = sine("patch-play", "Tone_A3.wav", 440.0);
    let mut mapping = Mapping::default();
    mapping.add_files(std::slice::from_ref(&wav), 0);
    assert_eq!(mapping.zones[0].root_key, 69);
    let mut sampler = SamplerUse::new(SamplerSource::Custom("Tone".into()));
    sampler.edit = Some(Arc::new(mapping));
    assert!((pitch(&sampler, 69) - 440.0).abs() <= 4.0);
    assert!((pitch(&sampler, 81) - 880.0).abs() <= 4.0);
    let file = dir.join("tone.pwsampler");
    patch::save(&file, &sampler).expect("save");
    let (mut p, mut s) = (keys(), ViewState::new());
    assert!(drop_file(&mut p, &mut s, &file), "a patch is taken");
    let loaded = p.tracks[0].sampler.clone().expect("loaded");
    assert_eq!(loaded, sampler);
    assert_eq!(s.instruments.sampler, Some(0), "its window opens");
    assert!((pitch(&loaded, 57) - 220.0).abs() <= 4.0);
    // And the project keeps it.
    let (doc, _) = crate::project_io::to_doc(&p);
    let (q, _) = crate::project_io::from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[0].sampler, p.tracks[0].sampler);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_midi_region_plays_the_loaded_sampler_through_the_engine() {
    let (dir, wav) = sine("region-play", "Tone_A3.wav", 440.0);
    let mut mapping = Mapping::default();
    mapping.add_files(std::slice::from_ref(&wav), 0);
    let mut sampler = SamplerUse::new(SamplerSource::Custom("Tone".into()));
    sampler.edit = Some(Arc::new(mapping));
    let mut p = keys();
    set_sampler(&mut p, 0, sampler);
    let note = crate::model::Note {
        start: 0.0,
        len: 1.0,
        pitch: 81,
        vel: 100,
        ..Default::default()
    };
    p.tracks[0].regions = vec![crate::model::Region {
        name: "Notes".into(),
        start_bar: 1.0,
        len_bars: 1.0,
        notes: vec![note],
        controls: Vec::new(),
        folder: None,
        audio: None,
        params: Default::default(),
        auto: Default::default(),
        generated: None,
        aria: None,
        extra: Default::default(),
    }];
    let (rendered, cancel) = Default::default();
    // One beat at 120 BPM: half a second.
    let mix = crate::bounce::offline_mix(p, 0.0, 1.0, 48_000, &rendered, &cancel)
        .expect("render")
        .expect("not cancelled");
    let left: Vec<f32> = mix.iter().step_by(2).copied().collect();
    let rises = left
        .windows(2)
        .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
        .count();
    assert!(
        (rises as f32 * 2.0 - 880.0).abs() <= 8.0,
        "an octave above the sample: {rises} rises"
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn dropped_files_go_to_the_open_instrument() {
    let (dir, wav) = sine("drops", "Hit.wav", 100.0);
    let (mut p, mut s) = (keys(), ViewState::new());
    assert!(
        !drop_file(&mut p, &mut s, &wav),
        "no window: imported as usual"
    );
    // The Drum Machine's selected pad takes a dropped sound.
    p.tracks[0].drums = Some(crate::drum_kit::DrumsUse::new());
    s.show_drum_machine = Some(0);
    s.drum_pad = 20;
    assert!(drop_file(&mut p, &mut s, &wav));
    let pad = p.tracks[0].drums.as_ref().map(|k| k.pads[20].clone());
    assert_eq!(pad.as_ref().and_then(|p| p.sample()), Some(wav.as_path()));
    assert!(!drop_file(&mut p, &mut s, Path::new("/x/song.mid")));
    s.show_drum_machine = None;
    // The Sampler takes instruments.
    open_sampler(&mut p, &mut s, 0);
    assert!(drop_file(&mut p, &mut s, Path::new("/x/piano.SFZ")));
    let source = p.tracks[0].sampler.as_ref().map(|x| x.source.clone());
    assert_eq!(source, Some(SamplerSource::Sfz("/x/piano.SFZ".into())));
    std::fs::remove_dir_all(dir).ok();
}
