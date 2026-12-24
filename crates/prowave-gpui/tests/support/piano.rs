//! A Piano Roll in a test window, and the pointer on its grid, keys and lane.

use gpui::{
    point, px, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
};
use prowave_document::model::{Note, Project};
use prowave_gpui::shell::{PianoLayout, PianoSurface, Shell};
use prowave_studio::session::Session;
use prowave_studio::Bottom;

use super::{change, lanes, open_session, read};

/// An instrument track with one region of two bars, the egui tests' note in it: C3 (60) for
/// two beats from the start.
pub fn project() -> Project {
    let mut p = lanes::project(&[&[(0.0, 2.0)]]);
    p.tracks[0].regions[0].notes.push(Note {
        len: 2.0,
        pitch: 60,
        vel: 80,
        ..Note::default()
    });
    p
}

/// The shell on `p` with the Piano Roll of its first region in the bottom pane.
pub fn open_piano(cx: &mut TestAppContext, p: Project) -> (Entity<Shell>, &mut VisualTestContext) {
    let mut session = Session::new(p, "test");
    session.ui.control_on = false;
    // The tests of the other areas are without the Library a new session opens.
    session.ui.show_library = false;
    session.ui.tracks.selected = Some((0, 0));
    session.ui.bottom = Bottom::PianoRoll;
    let (shell, cx) = open_session(cx, session, true);
    // The roll is centred and fitted once it has been drawn.
    change(&shell, cx, |_| {});
    (shell, cx)
}

pub fn layout(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> PianoLayout {
    layout_of(shell, cx, PianoSurface::Dock)
}

pub fn layout_of(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    surface: PianoSurface,
) -> PianoLayout {
    shell
        .read_with(cx, |shell, cx| shell.piano_layout(surface, cx))
        .expect("the roll is drawn")
}

/// The window position of `beat` on the row of `pitch`.
pub fn at(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    beat: f32,
    pitch: i32,
) -> Point<Pixels> {
    layout(shell, cx).at(beat, pitch)
}

/// The window position of `beat` in the lane, `down` points from its top.
pub fn lane_at(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    beat: f32,
    down: f32,
) -> Point<Pixels> {
    let l = layout(shell, cx);
    l.window(l.geo.x_of(beat), l.areas.lane.y + down)
}

/// The notes of the first region.
pub fn notes(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<Note> {
    read(shell, cx, |s| s.project.tracks[0].regions[0].notes.clone())
}

/// Presses `button` at the first point, goes through the others and lets go at the last.
pub fn drag(cx: &mut VisualTestContext, path: &[Point<Pixels>], button: MouseButton) {
    let from = path[0];
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, button, Modifiers::none());
    let mut last = from;
    for &to in &path[1..] {
        // Halfway first: a drag is many moves.
        let half = point((last.x + to.x) / 2.0, (last.y + to.y) / 2.0);
        cx.simulate_mouse_move(half, button, Modifiers::none());
        cx.simulate_mouse_move(to, button, Modifiers::none());
        last = to;
    }
    cx.simulate_mouse_up(last, button, Modifiers::none());
}

/// Somewhere outside the editor, in the control bar.
pub fn elsewhere() -> Point<Pixels> {
    point(px(5.0), px(40.0))
}
