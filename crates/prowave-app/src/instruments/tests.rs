//! The instrument windows together: playing a loaded Sampler from MIDI notes after saving it
//! as a patch, the windows drawing without changing anything, and dropped files.

use crate::egui_edge::ContextWaker;
use crate::waker::Waker;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use prowave_engine::sampler::Sampler;

use super::mapping::Mapping;
use super::*;
use crate::model::{Track, TrackKind};
use crate::piano_roll::Audition;

/// A folder of its own for one test, with a sine wave of `hz` in `name`.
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

/// Plays `key` for half a second and returns the pitch heard, from the rising crossings.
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
    let (mut p, mut s) = (keys(), UiState::new());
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

/// The whole path a song takes: the track's Sampler is loaded by the engine's loader, a MIDI
/// region plays it, and the offline render is what is heard.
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

/// Frames until the waveform of `path` is read.
fn wait_for_wave(s: &mut UiState, h: &mut crate::ui_test::Harness, path: &Path) {
    for _ in 0..500 {
        if s.instruments.waves.get(&h.ctx.waker(), path).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the waveform never came");
}

#[test]
fn every_window_and_tab_draws_and_looking_changes_nothing() {
    let (dir, wav) = sine("windows", "Loop_C3.wav", 200.0);
    let (mut p, mut s) = (keys(), UiState::new());
    let mut h = crate::ui_test::Harness::new(1100.0, 900.0);
    let mut frames = |p: &mut Project, s: &mut UiState| {
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), p, s));
        }
    };
    open_sampler(&mut p, &mut s, 0);
    drop_file(&mut p, &mut s, &wav);
    let mut before = p.tracks[0].sampler.clone();
    assert_eq!(
        before
            .as_ref()
            .and_then(|b| b.edit.as_ref())
            .map(|m| m.zones.len()),
        Some(1),
        "a dropped sound is a zone"
    );
    use sampler_window::Tab;
    for tab in [Tab::Mapping, Tab::Sound, Tab::Modulation] {
        s.instruments.editor.tab = tab;
        s.instruments.editor.zone = Some(0);
        frames(&mut p, &mut s);
        assert_eq!(p.tracks[0].sampler, before, "{tab:?}");
    }
    assert_eq!(s.instruments.sampler, Some(0));
    s.instruments.sampler = None;

    // Quick Sampler: a dropped file replaces the sound; each mode draws.
    open_quick(&mut p, &mut s, 0);
    assert!(drop_file(&mut p, &mut s, &wav));
    for mode in quick::QuickMode::ALL {
        if let Some(SamplerSource::Quick(q)) = p.tracks[0].sampler.as_mut().map(|x| &mut x.source) {
            q.mode = mode;
            q.looped = true;
            q.slices = vec![12_000, 24_000];
            assert_eq!(q.path, wav);
        } else {
            panic!("a Quick Sampler");
        }
        before = p.tracks[0].sampler.clone();
        let mut h2 = crate::ui_test::Harness::new(1100.0, 900.0);
        h2.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        wait_for_wave(&mut s, &mut h2, &wav);
        h2.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        assert_eq!(p.tracks[0].sampler, before, "{mode:?}");
    }
    s.instruments.quick = None;

    // Drum Kit Designer.
    open_kit(&mut p, &mut s, 0);
    assert!(p.tracks[0].sampler.is_none() && p.tracks[0].acoustic.is_some());
    let kit = p.tracks[0].acoustic;
    frames(&mut p, &mut s);
    assert_eq!(p.tracks[0].acoustic, kit);
    assert!(s.audition.is_empty(), "nothing is played by looking");
    // A track that loses its instrument closes the window.
    p.tracks[0].acoustic = None;
    frames(&mut p, &mut s);
    assert_eq!(s.instruments.kit, None);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn dropped_files_go_to_the_open_instrument() {
    let (dir, wav) = sine("drops", "Hit.wav", 100.0);
    let (mut p, mut s) = (keys(), UiState::new());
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

#[test]
fn pressing_a_piece_of_the_kit_picks_and_plays_it() {
    let (mut p, mut s) = (keys(), UiState::new());
    open_kit(&mut p, &mut s, 0);
    let mut h = crate::ui_test::Harness::new(900.0, 800.0);
    h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
    let mut heard = std::collections::BTreeSet::new();
    for y in (40..420).step_by(24) {
        for x in (20..560).step_by(24) {
            let at = egui::pos2(x as f32, y as f32);
            h.press(at, egui::PointerButton::Primary, |ui| {
                show(ui.ctx(), &mut p, &mut s)
            });
            h.release(at, egui::PointerButton::Primary, |ui| {
                show(ui.ctx(), &mut p, &mut s)
            });
            for a in s.audition.drain(..) {
                if let Audition::On { pitch, .. } = a {
                    heard.insert(pitch);
                }
            }
        }
    }
    assert_eq!(s.instruments.held, None, "every press was let go");
    assert!(heard.len() >= 6, "{heard:?}");
}
