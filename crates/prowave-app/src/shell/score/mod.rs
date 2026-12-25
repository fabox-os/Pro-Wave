//! The Score Editor: the notation of a MIDI region on a grand staff, in the Piano Roll's pane
//! (its Score tab), docked on its own (View > Show Score Editor) or in a window of its own
//! (Window > Score Editor). What it shows and what the pointer does are `prowave-studio`'s;
//! this draws it and hands it the pointer and the keys.

mod editor;
mod menus;
mod paint;
mod pointer;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Bounds, Context, Pixels, Point, Window};
use prowave_document::model::Project;
use prowave_studio::editor_pane::Pane;
use prowave_studio::keys::command::Scope;
use prowave_studio::keys::dispatch::Press;
use prowave_studio::keys::{Key, Modifiers};
use prowave_studio::piano_roll::content::{self, Shown};
use prowave_studio::score::pointer::{self as studio, NoteAt, Targets};
use prowave_studio::score::ScoreView;
use prowave_studio::session::Session;
use prowave_studio::{score_pane, Bottom, ViewState};

pub(in crate::shell) use editor::{editor, pane};
pub(in crate::shell) use menus::Menu;

use super::piano::Surface;
use super::Shell;

/// Where a Score was last drawn, for tests and screenshots: the window point of its canvas's
/// top left, the pixels in a point and what the pointer can hit there, in points from it.
#[derive(Clone, Debug)]
pub struct ScoreLayout {
    pub origin: Point<Pixels>,
    pub point: f32,
    pub targets: Targets,
}

impl ScoreLayout {
    /// The window position of a point of the canvas.
    pub fn window(&self, x: f32, y: f32) -> Point<Pixels> {
        self.origin + gpui::point(gpui::px(x * self.point), gpui::px(y * self.point))
    }

    /// The window position of the first head of a note in view.
    pub fn head(&self, at: NoteAt) -> Option<Point<Pixels>> {
        let head = self
            .targets
            .heads
            .iter()
            .find(|h| (h.region, h.note) == at)?;
        Some(self.window(head.at.0, head.at.1))
    }

    /// The window position of the handle of the duration bar of `selected`.
    pub fn handle(&self, p: &Project, selected: Option<NoteAt>) -> Option<Point<Pixels>> {
        let (_, handle) = self.targets.duration_bar(p, selected)?.areas();
        Some(self.window(handle.x + handle.w / 2.0, handle.y + handle.h / 2.0))
    }

    /// The window position of `beat` (from the region's start) on the line or space `step`
    /// of the staff that holds it, on the first system in view that does.
    pub fn staff(&self, region: (usize, usize), beat: f32, step: i32) -> Option<Point<Pixels>> {
        use prowave_studio::score::{pitch_in_key, staff_of};
        let px = self.targets.beat_px;
        let row = self.targets.rows.iter().find(|r| {
            let x = r.x0 + beat * px;
            r.region == region && beat < r.to && x >= r.rect.x && x < r.rect.right()
        })?;
        let staff = staff_of(pitch_in_key(step, 0));
        Some(self.window(row.x0 + beat * px, row.lay.y(staff, step)))
    }
}

/// What one Score keeps between frames, besides the session's view state.
#[derive(Default)]
pub(in crate::shell) struct View {
    /// The part of the window the score was last drawn in.
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Pixels in a point, at the last frame.
    pub point: Rc<Cell<f32>>,
    /// What the pointer can hit in the last frame.
    targets: Targets,
    /// The pointer is over this editor.
    hover: bool,
}

#[derive(Default)]
pub(in crate::shell) struct State {
    dock: View,
    window: View,
    /// The score last pressed.
    active: Option<Surface>,
    /// The press under way.
    gesture: Option<pointer::Gesture>,
    /// The pointer is over the handle of a duration bar.
    handle: Option<Surface>,
}

impl State {
    pub(in crate::shell) fn view(&self, surface: Surface) -> &View {
        match surface {
            Surface::Dock => &self.dock,
            Surface::Window => &self.window,
        }
    }

    fn view_mut(&mut self, surface: Surface) -> &mut View {
        match surface {
            Surface::Dock => &mut self.dock,
            Surface::Window => &mut self.window,
        }
    }
}

/// The region the score of `surface` shows, or why it shows none; `None` when it is not up.
pub(super) fn shown(
    p: &Project,
    s: &ViewState,
    surface: Surface,
) -> Option<Result<(usize, usize), &'static str>> {
    match surface {
        Surface::Window => s.editors.score.then(|| score_pane::region(p, s)),
        Surface::Dock => match s.bottom {
            Bottom::Pane(Pane::Score) => Some(score_pane::region(p, s)),
            Bottom::PianoRoll => match content::shown(p, s) {
                Shown::Score(t, r) => Some(Ok((t, r))),
                _ => None,
            },
            _ => None,
        },
    }
}

/// Puts the floating window's view in the docked one's place, or takes it out again: the
/// studio works on `ViewState::score`. The selected note is one for both.
fn swap_window(s: &mut ViewState) {
    std::mem::swap(&mut s.score, &mut s.editors.score_view);
    std::mem::swap(&mut s.score.selected, &mut s.editors.score_view.selected);
}

/// Runs `run` with the view of the score `surface` as `ViewState::score`.
pub(super) fn on_surface<R>(
    s: &mut ViewState,
    surface: Surface,
    run: impl FnOnce(&mut ViewState) -> R,
) -> R {
    if surface == Surface::Window {
        swap_window(s);
    }
    let out = run(s);
    if surface == Surface::Window {
        swap_window(s);
    }
    out
}

/// The view of the score of `surface`, to read.
pub(super) fn view_of(s: &ViewState, surface: Surface) -> &ScoreView {
    match surface {
        Surface::Dock => &s.score,
        Surface::Window => &s.editors.score_view,
    }
}

impl Shell {
    /// Where the score of `surface` was last drawn, unless it has not been.
    pub fn score_layout(&self, surface: Surface) -> Option<ScoreLayout> {
        let view = self.score.view(surface);
        let bounds = view.bounds.get();
        let point = view.point.get();
        if bounds.size.width <= Pixels::ZERO {
            return None;
        }
        Some(ScoreLayout {
            origin: bounds.origin,
            point,
            targets: view.targets.clone(),
        })
    }

    fn score_hover(&mut self, surface: Surface, over: bool, cx: &mut Context<Self>) {
        self.score.view_mut(surface).hover = over;
        self.sync_piano_focus();
        cx.notify();
    }

    /// The pointer is over the docked Score pane, which then has the keys, as in the egui app.
    pub(super) fn score_pane_hovered(&self) -> bool {
        self.score.dock.hover && self.session.ui.bottom == Bottom::Pane(Pane::Score)
    }

    /// A press in a score gives it the keys until a press elsewhere takes them.
    fn score_pressed(&mut self, surface: Surface) {
        self.score.active = Some(surface);
        let s = &mut self.session.ui;
        let in_piano = surface == Surface::Dock && s.bottom == Bottom::PianoRoll;
        // In the Piano Roll's pane the press is the pane's own.
        if !in_piano {
            s.key_commands.memory.focus = Some(Scope::Score);
            s.piano.key_focus = false;
            self.sync_piano_focus();
        }
    }

    /// Runs `run` on the session while the view of the floating Score or Step Sequencer
    /// stands for the docked one, when that window has the keys: the key commands act on the
    /// editor in use.
    pub(super) fn with_window_keys<R>(&mut self, run: impl FnOnce(&mut Session) -> R) -> R {
        if self.editors.step_window_has_keys(&self.session) {
            self.with_step_keys(run)
        } else {
            self.with_score_keys(run)
        }
    }

    /// [`Shell::with_window_keys`] for the Score.
    fn with_score_keys<R>(&mut self, run: impl FnOnce(&mut Session) -> R) -> R {
        let window = self.score.active == Some(Surface::Window)
            && self.session.ui.editors.score
            && prowave_studio::keys::focus::scope(&self.session.project, &self.session.ui)
                == Some(Scope::Score);
        if window {
            swap_window(&mut self.session.ui);
        }
        let out = run(&mut self.session);
        if window {
            swap_window(&mut self.session.ui);
        }
        out
    }

    /// Delete or Backspace with the pointer over a score deletes the selected note it shows,
    /// before any other command of the key. Returns whether it did.
    pub(super) fn score_key(
        &mut self,
        press: Press,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !matches!(press.key, Key::Delete | Key::Backspace) || press.modifiers != Modifiers::NONE
        {
            return false;
        }
        let over = |at: &Surface| self.score.view(*at).hover;
        let Some(surface) = [Surface::Window, Surface::Dock].into_iter().find(over) else {
            return false;
        };
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let Some(Ok((t, r))) = shown(p, s, surface) else {
            return false;
        };
        let regions: Vec<_> = prowave_studio::score::lanes(p, t, r)
            .iter()
            .map(|l| (l.ti, l.ri))
            .collect();
        if studio::selected_in(p, s, &regions).is_none() {
            return false;
        }
        studio::delete_selected(p, s);
        self.acted(window, cx);
        true
    }

    /// Lets go of the note a click added once its time is over. Returns when to look again.
    pub(in crate::shell) fn sound_score(&mut self, now: f64) -> Option<f64> {
        studio::release_heard(&mut self.session.ui, now).then_some(0.05)
    }

    /// What a tick does for the scores: a gesture whose editor went away under it is over.
    pub(in crate::shell) fn follow_score(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for surface in [Surface::Dock, Surface::Window] {
            let up = matches!(
                shown(&self.session.project, &self.session.ui, surface),
                Some(Ok(_))
            );
            if up {
                continue;
            }
            self.score.view_mut(surface).hover = false;
            if self.drop_score_gesture(surface) {
                self.drag_dropped(window, cx);
            }
        }
        self.sync_piano_focus();
    }
}
