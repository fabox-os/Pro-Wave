//! The Piano Roll: docked over the demo song, with a controller lane, with 5 000 notes, and in
//! a window of its own.

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::model::{Control, Note, Project, TrackKind};
use prowave_studio::piano_lane::LaneParam;
use prowave_studio::session::Session;
use prowave_studio::Bottom;

use super::session::over;
use crate::shell::Shell;

/// The demo song with the Piano Roll on the first region that has notes, some of them chosen.
pub(super) fn demo() -> Session {
    let project = Project::demo();
    let at = project
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind != TrackKind::Audio)
        .find_map(|(t, track)| {
            let r = track.regions.iter().position(|r| r.notes.len() > 4)?;
            Some((t, r))
        });
    let mut session = over(project);
    if let Some((t, r)) = at {
        session.project.selected_track = t;
        session.ui.tracks.selected = Some((t, r));
        session.ui.piano.selected = vec![1, 2, 3];
        session.ui.piano.selected_for = Some((t, r));
    }
    session.ui.bottom = Bottom::PianoRoll;
    session
}

/// One region of `count` notes over 64 bars.
pub fn heavy_song(count: usize) -> Session {
    song_of(count, 64.0, 48)
}

/// One region of `count` notes over `bars` bars, `rows` pitches from C2 up.
pub fn song_of(count: usize, bars: f32, rows: usize) -> Session {
    let mut project = Project::empty();
    project.tracks.clear();
    let t = project.add_track(TrackKind::Instrument);
    let r = project.add_midi_region(t, 0.0, bars).unwrap_or(0);
    let beats = bars * 4.0;
    let region = &mut project.tracks[t].regions[r];
    region.notes = (0..count)
        .map(|i| Note {
            start: beats * i as f32 / count.max(1) as f32,
            len: 0.5,
            pitch: 48 + (i * 7 % rows.max(1)) as u8,
            vel: 30 + (i * 13 % 97) as u8,
            ..Note::default()
        })
        .collect();
    project.selected_track = t;
    let mut session = over(project);
    session.ui.tracks.selected = Some((t, r));
    session.ui.bottom = Bottom::PianoRoll;
    session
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

pub(super) fn docked(window: &mut Window, cx: &mut App) -> AnyView {
    shell(demo(), 440.0, window, cx)
}

/// Pitch bend in the lane under the notes, and the Time Handles over the chosen ones.
pub(super) fn controllers(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = demo();
    let ui = &mut session.ui;
    ui.piano.lane.param = LaneParam::Control(11);
    ui.piano.extras.show_handles = true;
    if let Some((t, r)) = ui.tracks.selected {
        let region = &mut session.project.tracks[t].regions[r];
        region.controls = (0..48)
            .map(|i| Control {
                start: i as f32 / 8.0,
                num: 11,
                chan: 0,
                val: (20 + (i * 9) % 100) as u16,
            })
            .collect();
    }
    shell(session, 440.0, window, cx)
}

pub(super) fn heavy(window: &mut Window, cx: &mut App) -> AnyView {
    shell(heavy_song(5_000), 440.0, window, cx)
}

pub(super) fn floating(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = demo();
    session.ui.bottom = Bottom::Mixer;
    session.ui.editors.piano = true;
    shell(session, 300.0, window, cx)
}

pub(super) fn step_input(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = demo();
    session.ui.key_commands.memory.step_input.open = true;
    shell(session, 440.0, window, cx)
}
