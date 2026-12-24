//! The canvases of the Step Sequencer, the audio editors and the Step Editor in a test
//! window, and the pointer on them.

use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use prowave_document::model::Project;
use prowave_gpui::shell::{EditorCanvas, EditorPart, EditorSurface, Shell};
use prowave_studio::session::Session;

use super::{change, open_session};

/// A session on `p` with the control bar's side panes shut.
pub fn session(p: Project) -> Session {
    let mut session = Session::new(p, "test");
    session.ui.control_on = false;
    session.ui.show_library = false;
    session
}

/// The shell on `session`, drawn twice: an editor is fitted once it has been drawn.
pub fn open_editors(
    cx: &mut TestAppContext,
    session: Session,
) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = open_session(cx, session, true);
    change(&shell, cx, |_| {});
    (shell, cx)
}

pub fn canvas_of(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    part: EditorPart,
    surface: EditorSurface,
) -> EditorCanvas {
    shell
        .read_with(cx, |shell, _| shell.editor_canvas(part, surface))
        .expect("the editor is drawn")
}

/// The window position of the point (`x`, `y`) of the docked canvas of `part`.
pub fn on(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    part: EditorPart,
    x: f32,
    y: f32,
) -> Point<Pixels> {
    canvas_of(shell, cx, part, EditorSurface::Dock).window(x, y)
}

pub fn press(cx: &mut VisualTestContext, at: Point<Pixels>, button: MouseButton) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, button, Modifiers::none());
    cx.simulate_mouse_up(at, button, Modifiers::none());
}

pub fn left(cx: &mut VisualTestContext, at: Point<Pixels>) {
    press(cx, at, MouseButton::Left);
}

pub fn right(cx: &mut VisualTestContext, at: Point<Pixels>) {
    press(cx, at, MouseButton::Right);
}
