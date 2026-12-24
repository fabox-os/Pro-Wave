//! The Tracks area with what stands over and on its lanes: every global track with something
//! on it, and track automation.

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::chords::Chord;
use prowave_document::model::{AutoMode, AutoPoint, AutoTarget, Project};
use prowave_studio::automation_lanes::LaneKind;
use prowave_studio::global_tracks;
use prowave_studio::session::Session;
use prowave_studio::tracks_area::TrackTool;

use crate::shell::Shell;

/// The Tracks area's song with sections, a tempo that moves, two changes of signature and a
/// progression of chords.
fn project() -> Project {
    let mut p = super::tracks::project();
    for (bar, name) in [(0, "Intro"), (8, "Verse"), (16, "Chorus")] {
        p.add_section(Some(bar), name);
    }
    p.add_tempo_change(p.bar_to_beats(4.0), 132.0);
    p.add_tempo_change(p.bar_to_beats(10.0), 96.0);
    p.set_tempo_ramp(1, true);
    p.add_tempo_change(p.bar_to_beats(14.0), 120.0);
    p.set_signature_from(9, (3, 4));
    p.set_signature_from(13, (4, 4));
    for (bar, name) in [(0.0, "Cmaj7"), (2.0, "Am"), (4.0, "F/A"), (6.0, "G7")] {
        let beat = p.bar_to_beats(bar);
        if let Some(i) = p.add_chord(beat) {
            let len = p.chords[i].len;
            if let Some(chord) = Chord::parse(name, beat, len) {
                p.chords[i] = chord;
            }
        }
    }
    p
}

/// [`project`] with every global track shown.
pub(super) fn global() -> Session {
    let mut session = super::tracks::session();
    session.project = project();
    session.ui.tracks.selected = None;
    session.ui.tracks.row_h = 44.0;
    global_tracks::set_shown(&mut session.ui, [true; 6]);
    session.ui.arrangement.selected = Some(1);
    session.ui.chords.selected = Some(2);
    session
}

pub(super) fn build_global(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Shell::new(global(), cx)).into()
}

pub(super) fn build_chord(_: &mut Window, cx: &mut App) -> AnyView {
    let mut session = global();
    session.ui.chords.edit(&session.project, 2);
    cx.new(|cx| Shell::new(session, cx)).into()
}

pub(super) fn build_signature(_: &mut Window, cx: &mut App) -> AnyView {
    let mut session = global();
    session.ui.tracks.global.signature_edit = Some(9);
    cx.new(|cx| Shell::new(session, cx)).into()
}

/// A lane of `count` points over `beats`, swinging between the ends of its range.
fn swings(count: usize, beats: f64, low: f32, high: f32, seed: usize) -> Vec<AutoPoint> {
    (0..count)
        .map(|i| {
            let step = (i * 7 + seed * 3) % 11;
            let value = low + (high - low) * step as f32 / 10.0;
            AutoPoint::new(beats * i as f64 / count as f64, value)
        })
        .collect()
}

/// Track automation on the first tracks: volume and pan, a bent stretch, and a chosen one.
pub(super) fn automation() -> Session {
    let mut session = super::tracks::session();
    let p = &mut session.project;
    for t in 0..p.tracks.len() {
        let auto = &mut p.tracks[t].auto;
        match t % 3 {
            0 => auto.volume = swings(9, 36.0, -24.0, 3.0, t),
            1 => {
                auto.pan = swings(7, 36.0, -0.8, 0.8, t);
                auto.shown = AutoTarget::Pan;
            }
            _ => {}
        }
        auto.mode = AutoMode::Read;
    }
    if let Some(point) = p.tracks[0].auto.volume.get_mut(2) {
        point.curve = 0.7;
    }
    session.ui.tracks.selected = None;
    session.ui.auto_lanes.shown = Some(LaneKind::Track);
    session.ui.tracks.tool = TrackTool::AutomationSelect;
    session
        .ui
        .auto_lanes
        .selection
        .set_range(Some(((1, None), 6.0, 18.0)));
    session
}

pub(super) fn build_automation(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Shell::new(automation(), cx)).into()
}

/// What the lanes are measured with: the heavy Tracks song with `count` points on every
/// track's volume.
pub(super) fn automation_heavy(count: usize) -> Session {
    let mut session = super::tracks::heavy();
    let p = &mut session.project;
    let beats = p.bar_to_beats(48.0);
    for (t, track) in p.tracks.iter_mut().enumerate() {
        track.auto.volume = swings(count, beats, -30.0, 3.0, t);
        track.auto.mode = AutoMode::Read;
    }
    session.ui.auto_lanes.shown = Some(LaneKind::Track);
    session
}

pub(super) fn build_automation_heavy(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Shell::new(automation_heavy(500), cx)).into()
}

pub(super) fn build_editor(_: &mut Window, cx: &mut App) -> AnyView {
    let mut session = automation();
    let auto = &mut session.project.tracks[0].auto;
    if let Some(point) = auto.volume.get_mut(5) {
        point.handles = Some(prowave_studio::automation_bezier::from_bend(point));
    }
    session.ui.mixer.auto_editor.track = Some(0);
    cx.new(|cx| Shell::new(session, cx)).into()
}

/// The heavy Tracks song with every global track shown and a change on each of them.
pub(super) fn global_heavy(count: usize) -> Session {
    let mut session = automation_heavy(count);
    let p = &mut session.project;
    for bar in 0..48 {
        let beat = p.bar_to_beats(f64::from(bar));
        p.add_tempo_change(beat, 90.0 + (bar % 5) as f32 * 12.0);
        p.add_chord(beat);
        if bar % 4 == 0 {
            p.add_marker(beat);
            p.add_section(Some(bar as u32), "Verse");
        }
    }
    global_tracks::set_shown(&mut session.ui, [true; 6]);
    session
}
