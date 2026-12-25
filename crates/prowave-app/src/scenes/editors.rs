//! The Step Sequencer, the Drummer, Audio Track, Smart Tempo and Step editors: their pictures,
//! and the heavy songs the `frames` example measures them with.

use std::sync::{Arc, OnceLock};

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::model::{Control, Generator, Note, Project, Region, TrackKind};
use prowave_document::pattern::{PatternParams, PatternRow};
use prowave_engine::{AudioFile, DetectedNote};
use prowave_studio::audio_editor::View;
use prowave_studio::editor_pane::Pane;
use prowave_studio::flex_edit;
use prowave_studio::session::Session;
use prowave_studio::smart_tempo_beats::Beats;
use prowave_studio::Bottom;

use super::session::over;
use super::FaceSong;
use crate::shell::Shell;

/// A name and a heavy song for each editor.
pub(super) const HEAVY: [FaceSong; 7] = [
    (
        "Step Sequencer: 16 rows of 64 steps, half with value lanes",
        || steps(16, 64, true),
    ),
    ("Drummer Editor", drummer),
    ("Audio Track Editor: a 10-minute recording", || {
        audio(600.0, 0.0)
    }),
    ("the same zoomed in to 400 points a second", || {
        audio(600.0, 400.0)
    }),
    ("Flex Pitch: 5 000 notes in 10 minutes", || {
        pitch(600.0, 5_000, 40.0)
    }),
    ("Smart Tempo: 1 200 beats in 10 minutes", || tempo(600.0)),
    ("Step Editor: 40 lanes over 256 bars", || {
        lanes(40, 256.0, true)
    }),
];

/// A Pattern region of `rows` rows of `steps` steps in the docked Step Sequencer. With
/// `full` most steps are on and every other row shows its value lanes.
fn steps(rows: usize, steps: usize, full: bool) -> Session {
    let mut p = Project::empty();
    p.tracks.clear();
    let t = p.add_track(TrackKind::Instrument);
    p.tracks[t].name = "Drum Machine".into();
    p.tracks[t].instrument = Some("Drum Machine");
    let r = p.add_generated_region(t, false, 0.0).unwrap_or(0);
    let mut pat = PatternParams::drums();
    pat.steps = steps;
    if full {
        pat.rows = (0..rows).map(|i| PatternRow::new(36 + i as u8)).collect();
        for (i, row) in pat.rows.iter_mut().enumerate() {
            row.opts.subrows = i % 2 == 0;
        }
    }
    for (i, row) in pat.rows.iter_mut().enumerate() {
        row.steps = (0..steps)
            .map(|k| match (full, (k + i * 3) % (2 + i % 5)) {
                (true, m) if m < 2 => 40 + ((k * 13 + i * 7) % 88) as u8,
                (false, 0) => 60 + ((k * 13 + i * 7) % 68) as u8,
                _ => 0,
            })
            .collect();
        row.chance = vec![100; steps];
        row.tie = vec![false; steps];
        row.repeat = vec![1; steps];
    }
    if let Some(g) = p.tracks[t].regions[r].generated.as_mut() {
        g.source = Generator::Pattern(pat);
    }
    p.regenerate(t, r);
    p.selected_track = t;
    let mut s = over(p);
    s.ui.tracks.selected = Some((t, r));
    s.ui.bottom = Bottom::Pane(Pane::Steps);
    s
}

fn drummer() -> Session {
    let mut p = Project::empty();
    p.tracks.clear();
    let t = p.add_track(TrackKind::Drummer);
    let r = p.add_generated_region(t, true, 0.0).unwrap_or(0);
    p.selected_track = t;
    let mut s = over(p);
    s.ui.tracks.selected = Some((t, r));
    s.ui.bottom = Bottom::Pane(Pane::Session);
    s
}

/// A project with one made-up recording of `secs` on an audio track; no file is behind it.
fn recorded(secs: f64) -> Project {
    const RATE: u32 = 48_000;
    let mut p = Project::empty();
    p.tracks.clear();
    let t = p.add_track(TrackKind::Audio);
    p.tracks[t].name = "Vocal".into();
    // Four strokes a second, each dying away, the phrases swelling and falling.
    let peaks: Vec<(f32, f32)> = (0..(secs * 400.0) as usize)
        .map(|i| {
            let time = i as f32 / 400.0;
            let stroke = 1.0 - (time * 4.0).fract() * 0.85;
            let phrase = 0.45 + 0.5 * (time * 0.7).sin().abs();
            let grain = ((i as u32).wrapping_mul(2_654_435_761) >> 24) as f32 / 255.0;
            let a = stroke * phrase * (0.55 + 0.45 * grain);
            (-a, a * 0.9)
        })
        .collect();
    let file = AudioFile {
        path: "vocal.wav".into(),
        sample_rate: RATE,
        frames: (secs * f64::from(RATE)) as u64,
        channels: 1,
    };
    let overview = Arc::new(OnceLock::from(peaks));
    let sound = prowave_document::model::AudioRegion::whole(file, overview);
    let bars = (secs / 2.0) as f32;
    p.tracks[t]
        .regions
        .push(Region::from_audio("Vocal", 0.0, bars, sound));
    p.selected_track = t;
    p
}

fn audio_session(p: Project) -> Session {
    let mut s = over(p);
    s.ui.tracks.selected = Some((0, 0));
    s.ui.bottom = Bottom::Pane(Pane::AudioEditor);
    s
}

fn audio(secs: f64, zoom: f32) -> Session {
    let mut s = audio_session(recorded(secs));
    s.ui.audio_editor.zoom = zoom;
    s
}

/// Flex Pitch over `count` notes already heard in a recording of `secs`.
fn pitch(secs: f64, count: usize, zoom: f32) -> Session {
    let mut p = recorded(secs);
    flex_edit::set_mode(&mut p, 0, 0, prowave_engine::FlexMode::Monophonic);
    let mut s = audio_session(p);
    s.ui.audio_editor.view = View::FlexPitch;
    s.ui.audio_editor.zoom = zoom;
    let step = secs / count as f64;
    let tune = [60.2, 62.0, 63.9, 65.0, 67.3, 64.0, 62.1, 59.8, 57.0, 60.0];
    let notes: Vec<DetectedNote> = (0..count)
        .map(|i| DetectedNote {
            start: i as f64 * step,
            end: (i as f64 + 0.8) * step,
            pitch: tune[(i * 7 + i / 16) % tune.len()],
            level: 0.7,
        })
        .collect();
    let path =
        flex_edit::audio_of(&s.project, 0, 0).map(|a| flex_edit::recording_path(a).to_path_buf());
    if let Some(path) = path {
        s.ui.crest.set_notes(0, 0, path, Ok(notes));
    }
    s.ui.audio_editor.selected_note = Some(2);
    s
}

/// The docked Smart Tempo editor on a recording of `secs` with two beats a second.
fn tempo(secs: f64) -> Session {
    let mut s = audio_session(recorded(secs));
    s.ui.bottom = Bottom::Pane(Pane::SmartTempo);
    let beats: Vec<f64> = (0..(secs * 2.0) as usize)
        .map(|i| i as f64 * 0.5 + 0.012 * ((i as f64) * 0.9).sin())
        .collect();
    let e = &mut s.ui.tracks.tempo_editor;
    e.target = Some((0, 0, "vocal.wav".into()));
    e.found = Beats::new(beats);
    e.confidence = 0.96;
    s
}

/// The Step Editor's window on a region of `bars` bars with `count` lanes.
fn lanes(count: usize, bars: f32, full: bool) -> Session {
    let mut p = Project::empty();
    p.tracks.clear();
    let t = p.add_track(TrackKind::Instrument);
    let r = p.add_midi_region(t, 0.0, bars).unwrap_or(0);
    let beats = bars * 4.0;
    let pitches = count.saturating_sub(2).clamp(1, 60) as u8;
    let spread = if full { 0.25 } else { 0.75 };
    let region = &mut p.tracks[t].regions[r];
    region.notes = (0..(beats / spread) as usize)
        .map(|i| Note {
            start: i as f32 * spread,
            len: 0.2,
            pitch: 48 + (i * 7 % usize::from(pitches)) as u8,
            vel: 30 + (i * 11 % 97) as u8,
            ..Note::default()
        })
        .collect();
    region.controls = (0..(beats / spread) as usize)
        .flat_map(|i| {
            [1u8, 11].map(|num| Control {
                start: i as f32 * spread,
                num,
                val: ((i * 5 + usize::from(num) * 9) % 128) as u16,
                chan: 0,
            })
        })
        .collect();
    p.selected_track = t;
    let mut s = over(p);
    s.ui.tracks.selected = Some((t, r));
    s.ui.step_lanes.open = true;
    s
}

fn shell(session: Session, height: f32, window: &mut Window, cx: &mut App) -> AnyView {
    let shell = cx.new(|cx| Shell::new(session, cx));
    shell.update(cx, |shell, cx| {
        shell.focus(window, cx);
        shell.set_editor_height(height, cx);
        shell.change(|_| {}, window, cx);
    });
    shell.into()
}

pub(super) fn step_sequencer(window: &mut Window, cx: &mut App) -> AnyView {
    shell(steps(0, 16, false), 400.0, window, cx)
}

pub(super) fn step_sequencer_heavy(window: &mut Window, cx: &mut App) -> AnyView {
    shell(steps(16, 64, true), 440.0, window, cx)
}

/// Window > Step Sequencer, with its Pattern Browser.
pub(super) fn step_window(window: &mut Window, cx: &mut App) -> AnyView {
    let mut s = steps(0, 16, false);
    s.ui.bottom = Bottom::Mixer;
    s.ui.editors.steps = true;
    s.ui.editors.step_view.browser = true;
    shell(s, 300.0, window, cx)
}

pub(super) fn drummer_editor(window: &mut Window, cx: &mut App) -> AnyView {
    shell(drummer(), 400.0, window, cx)
}

pub(super) fn audio_track(window: &mut Window, cx: &mut App) -> AnyView {
    shell(audio(8.0, 0.0), 400.0, window, cx)
}

pub(super) fn flex_time(window: &mut Window, cx: &mut App) -> AnyView {
    let mut p = recorded(8.0);
    flex_edit::set_mode(&mut p, 0, 0, prowave_engine::FlexMode::Rhythmic);
    if let Some(f) = p.tracks[0].regions[0]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    {
        f.markers = flex_edit::markers_from([(1.0, 1.0), (2.5, 2.5), (4.0, 4.0)]);
    }
    let mut s = audio_session(p);
    s.ui.audio_editor.view = View::FlexTime;
    shell(s, 400.0, window, cx)
}

pub(super) fn flex_pitch(window: &mut Window, cx: &mut App) -> AnyView {
    shell(pitch(8.0, 16, 0.0), 440.0, window, cx)
}

/// View > Show Flex Editor.
pub(super) fn flex_window(window: &mut Window, cx: &mut App) -> AnyView {
    let mut s = pitch(8.0, 16, 0.0);
    s.ui.bottom = Bottom::Mixer;
    s.ui.audio_editor.view = View::Track;
    s.ui.crest.open = true;
    shell(s, 300.0, window, cx)
}

pub(super) fn smart_tempo(window: &mut Window, cx: &mut App) -> AnyView {
    shell(tempo(8.0), 400.0, window, cx)
}

pub(super) fn step_editor(window: &mut Window, cx: &mut App) -> AnyView {
    let mut s = lanes(5, 2.0, false);
    s.ui.bottom = Bottom::Mixer;
    shell(s, 300.0, window, cx)
}
