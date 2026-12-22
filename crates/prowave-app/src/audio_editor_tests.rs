use super::*;
use crate::audio_editor_wave::{add_marker, edit_transients, trim};
use crate::editor_pane::Pane;
use crate::scales::Scale;
use crate::ui_test::Harness;
use crate::Bottom;

/// A project at 120 BPM with one audio region playing `wav` from bar 1.
fn project(wav: &std::path::Path) -> (Project, UiState, usize) {
    let mut p = Project::empty();
    p.tempo = 120.0;
    crate::import::import_audio(&mut p, wav, &egui::Context::default()).unwrap();
    let t = p.tracks.len() - 1;
    p.tracks[t].regions[0].start_bar = 1.0;
    p.selected_track = t;
    let mut s = UiState::new();
    s.tracks.select_only(t, 0);
    (p, s, t)
}

fn settle(p: &mut Project, s: &mut UiState) {
    let ctx = egui::Context::default();
    let began = std::time::Instant::now();
    loop {
        flex_edit::poll(&ctx, p, s);
        if !s.flex.busy() {
            break;
        }
        assert!(began.elapsed().as_secs() < 90, "never finished");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn audio(p: &Project, t: usize) -> &crate::model::AudioRegion {
    p.tracks[t].regions[0].audio.as_ref().unwrap()
}

fn clicks(dir: &std::path::Path) -> std::path::PathBuf {
    let wav = dir.join("clicks.wav");
    flex_edit::tests::write_clicks(&wav, &[0.53, 1.02, 1.47, 2.04], 4.0);
    wav
}

#[test]
fn the_menu_entries_dock_and_open_the_editor() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s, t) = project(&clicks(dir.path()));
    crate::menus::apply("Show Audio Editor", &mut p, &mut s);
    assert!(s.bottom == Bottom::Pane(Pane::AudioEditor));
    assert!(crate::menus::checked("Show Audio Editor", &p, &s));
    crate::menus::apply("Audio Editor", &mut p, &mut s);
    assert!(s.editors.audio);
    let mut h = Harness::new(1100.0, 700.0);
    for view in [View::Track, View::FlexTime, View::FlexPitch] {
        set_view(&mut p, &mut s, (t, 0), view);
        for _ in 0..40 {
            h.settle(|ui| {
                editor_pane::dock(ui, &mut p, &mut s, Pane::AudioEditor);
                editor_pane::window(ui.ctx(), &mut p, &mut s, Pane::AudioEditor);
            });
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        settle(&mut p, &mut s);
    }
    // Looking changes no sound.
    assert_eq!(audio(&p, t).file.path, clicks(dir.path()));
    assert!(audio(&p, t).flex.as_ref().unwrap().is_neutral());
}

#[test]
fn trimming_cuts_the_edges_and_leaves_the_sound_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, _, t) = project(&clicks(dir.path()));
    // At 120 BPM a bar is two seconds.
    trim(&mut p, (t, 0), 0.5, 3.0);
    let r = &p.tracks[t].regions[0];
    assert!((r.start_bar - 1.25).abs() < 1e-4, "{}", r.start_bar);
    assert!((r.len_bars - 1.25).abs() < 1e-4, "{}", r.len_bars);
    let a = audio(&p, t);
    let sr = a.file.sample_rate as f64;
    assert_eq!(a.start_frame, (0.5 * sr) as u64);
    assert_eq!(a.len_frames, Some((2.5 * sr) as u64));
    assert!(flex_edit::file_origin(&p, t, 0).abs() < 1e-6);
    // Back to the whole recording.
    trim(&mut p, (t, 0), 0.0, f64::MAX);
    let r = &p.tracks[t].regions[0];
    assert!((r.start_bar - 1.0).abs() < 1e-4 && (r.len_bars - 2.0).abs() < 1e-4);
    assert!(!audio(&p, t).plays_part());
    // Wild values do nothing harmful.
    trim(&mut p, (t, 0), f64::NAN, 1.0);
    trim(&mut p, (t, 0), 9.0, -3.0);
    assert!(audio(&p, t).part().1 > 0);
}

#[test]
fn a_trimmed_region_still_quantizes_onto_the_grid() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s, t) = project(&clicks(dir.path()));
    trim(&mut p, (t, 0), 0.25, 3.0);
    flex_edit::set_mode(&mut p, t, 0, FlexMode::Slicing);
    flex_edit::start(&p, &mut s, t, 0, Command::Quantize { grid: 1.0 });
    settle(&mut p, &mut s);
    let a = audio(&p, t);
    assert!(a.flex.as_ref().unwrap().markers.len() >= 3);
    assert!(a.plays_part(), "the trim stays");
    // The file still starts where the song does, so grid times in it are beats of the song.
    let found = a.file.analyze().unwrap().onsets;
    for want in [0.5, 1.0, 1.5, 2.0] {
        assert!(
            found.iter().any(|x| (x - want).abs() < 0.012),
            "{want}: {found:?}"
        );
    }
}

#[test]
fn transients_and_flex_markers_are_edited_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s, t) = project(&clicks(dir.path()));
    let ctx = egui::Context::default();
    let began = std::time::Instant::now();
    let list = loop {
        let list = crate::audio_editor_wave::transients(&mut s, &ctx, &p, (t, 0));
        if !list.is_empty() {
            break list;
        }
        assert!(began.elapsed().as_secs() < 30);
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert_eq!(list.len(), 4, "{list:?}");
    edit_transients(&mut p, (t, 0), &list, |x| x.push(3.0));
    let edited = audio(&p, t)
        .flex
        .as_ref()
        .unwrap()
        .transients
        .clone()
        .unwrap();
    assert_eq!(edited.len(), 5);
    // A marker with anchors: the transients around it stay where they are.
    let list: Vec<(f64, f64)> = edited.iter().map(|x| (*x, *x)).collect();
    let i = add_marker(&mut p, (t, 0), 1.48, 0.05, &list, true).unwrap();
    let f = audio(&p, t).flex.as_ref().unwrap();
    assert_eq!(f.markers.len(), 3);
    assert_eq!(i, 1);
    assert!(
        (f.markers[1].dst - list[2].1).abs() < 1e-9,
        "took the transient"
    );
    assert!((f.markers[0].dst - list[1].1).abs() < 1e-9);
    assert!((f.markers[2].dst - list[3].1).abs() < 1e-9);
    set_sensitivity(&mut p, (t, 0), 0.9);
    let f = audio(&p, t).flex.as_ref().unwrap();
    assert!(f.transients.is_none() && f.sensitivity == 0.9);
}

#[test]
fn dragging_a_trim_edge_in_the_waveform_trims() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, mut s, t) = project(&clicks(dir.path()));
    let mut h = Harness::new(1000.0, 300.0);
    let draw = |ui: &mut egui::Ui, p: &mut Project, s: &mut UiState| {
        crate::audio_editor_wave::canvas(ui, p, s, t, 0);
    };
    h.settle(|ui| draw(ui, &mut p, &mut s));
    // The left edge is at the left of the canvas; drag it a quarter of the file to the right.
    h.drag(
        &[
            egui::pos2(3.0, 120.0),
            egui::pos2(100.0, 120.0),
            egui::pos2(253.0, 120.0),
        ],
        egui::PointerButton::Primary,
        |ui| draw(ui, &mut p, &mut s),
    );
    let a = audio(&p, t);
    let at = a.start_frame as f64 / a.file.sample_rate as f64;
    assert!((0.7..1.3).contains(&at), "trimmed at {at}");
    assert!(s.audio_editor.drag.is_none() && !s.flex.editor_dragging);
}

/// A sung line: notes with harmonics and a little vibrato, a bit out of tune and out of time.
fn sing(path: &std::path::Path, notes: &[(f64, f64)]) {
    const SR: u32 = 44_100;
    let mut out = vec![0.0f32; SR as usize * 3 * 2];
    for &(at, midi) in notes {
        let mut phase = 0.0f64;
        let length = 0.36;
        for i in 0..(length * f64::from(SR)) as usize {
            let t = i as f64 / f64::from(SR);
            let vibrato = 0.15 * (std::f64::consts::TAU * 5.5 * t).sin();
            let hz = 440.0 * 2f64.powf((midi + vibrato - 69.0) / 12.0);
            phase += std::f64::consts::TAU * hz / f64::from(SR);
            let env = (t / 0.008).min(1.0) * ((length - t) / 0.03).clamp(0.0, 1.0);
            let v =
                (phase.sin() + 0.5 * (2.0 * phase).sin() + 0.25 * (3.0 * phase).sin()) * 0.3 * env;
            let k = ((at * f64::from(SR)) as usize + i) * 2;
            if k + 1 < out.len() {
                out[k] = v as f32;
                out[k + 1] = v as f32;
            }
        }
    }
    prowave_engine::write_wav(path, &out, SR).unwrap();
}

/// The phase's definition of done: import a vocal, correct it to a scale with Flex Pitch,
/// quantize it to a groove with Flex Time.
#[test]
fn a_vocal_is_put_on_a_scale_and_on_a_groove() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("vocal.wav");
    // Sharp and flat around C E D G, each entry late or early.
    sing(
        &wav,
        &[(0.55, 60.4), (1.05, 63.65), (1.53, 62.35), (2.03, 66.4)],
    );
    let (mut p, mut s, t) = project(&wav);
    // The groove: a drum track whose notes on beats 2 and 4 are late.
    let g = p.add_track(crate::model::TrackKind::Instrument);
    let r = p.add_empty_region(g, 1.0).unwrap();
    p.tracks[g].regions[r].notes = [1.0, 2.08, 3.0, 4.08]
        .iter()
        .map(|b| crate::model::Note {
            start: *b,
            len: 0.2,
            pitch: 38,
            vel: 100,
            art: 0,
            chan: 0,
        })
        .collect();
    crate::groove::set_groove_track(&mut p, Some(g));
    s.tracks.select_only(t, 0);

    // Flex Pitch: onto C major.
    set_view(&mut p, &mut s, (t, 0), View::FlexPitch);
    let scale = Command::ScalePitch {
        root: 0,
        scale: Scale::Major,
        amount: 100,
    };
    flex_edit::start(&p, &mut s, t, 0, scale);
    settle(&mut p, &mut s);
    let moved = audio(&p, t).flex.as_ref().unwrap().pitch.len();
    assert_eq!(moved, 4, "every note was out of tune");

    // Flex Time: onto the groove.
    set_view(&mut p, &mut s, (t, 0), View::FlexTime);
    flex_edit::set_mode(&mut p, t, 0, FlexMode::Monophonic);
    flex_edit::start(&p, &mut s, t, 0, Command::QuantizeGroove(None));
    settle(&mut p, &mut s);

    let a = audio(&p, t);
    let found = a.file.analyze().unwrap().onsets;
    // Beats 1, 2.08, 3 and 4.08 at 120 BPM.
    for want in [0.5, 1.04, 1.5, 2.04] {
        assert!(
            found.iter().any(|x| (x - want).abs() < 0.015),
            "on the groove at {want}: {found:?}"
        );
    }
    let stereo = a.file.read_stereo().unwrap();
    let mono: Vec<f32> = stereo.as_chunks::<2>().0.iter().map(|f| f[0]).collect();
    let track = prowave_engine::pitch_track(&mono, a.file.sample_rate);
    for (at, want) in [(0.5, 60.0), (1.04, 64.0), (1.5, 62.0), (2.04, 67.0)] {
        // The median pitch in the middle of the note (100 frames a second).
        let from = ((at + 0.08) * 100.0) as usize;
        let mut pitches: Vec<f32> = track[from..from + 18]
            .iter()
            .flatten()
            .map(|hz| prowave_engine::hz_to_midi(*hz))
            .collect();
        pitches.sort_by(f32::total_cmp);
        let got = pitches[pitches.len() / 2];
        assert!((got - want).abs() < 0.2, "note at {at}: {got}, not {want}");
    }
}
