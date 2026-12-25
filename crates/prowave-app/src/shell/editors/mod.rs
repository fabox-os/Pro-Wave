//! What the Step Sequencer, the Drummer, Audio Track, Smart Tempo, Flex and Step editors
//! share: the docked pane with its title and close button, the message of an editor with
//! nothing to show, the canvases the pointer works on, and which editor has the keys.

mod frame;
mod pointer;
mod values;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Bounds, Context, CursorStyle, MouseButton, Pixels, Point, Window};
use prowave_studio::editor_pane::Pane;
use prowave_studio::keys::command::Scope;
use prowave_studio::session::Session;
use prowave_studio::Bottom;

pub(in crate::shell) use frame::{empty, message, pane};
pub(in crate::shell) use pointer::{surface, Mouse};
pub(in crate::shell) use values::zoom_taper;

use super::Shell;

/// A canvas of these editors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The Step Sequencer's row names and grid.
    Steps,
    DrummerPad,
    DrummerLanes,
    /// The Audio Track Editor's waveform.
    Wave,
    /// Its Flex Pitch grid.
    Pitch,
    /// The Flex Editor window's grid.
    Flex,
    Tempo,
    /// The Step Editor's lanes.
    Lanes,
}

const PARTS: usize = 8;
/// Where an editor is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// The bottom pane.
    Dock,
    /// The editor's own window.
    Window,
    /// The floating Piano Roll, showing the Step Sequencer or the Drummer Editor for such a
    /// region; it shares the docked one's view.
    Piano,
}

const SURFACES: usize = 3;
/// How often a job that reads a recording is looked at.
const LOOK_AGAIN: Duration = Duration::from_millis(100);
/// How far the pointer goes before a press is no longer a click, in points.
const DRAG_FROM: f32 = 6.0;

/// Where a canvas was last drawn, for tests and screenshots.
#[derive(Clone, Copy, Debug)]
pub struct EditorCanvas {
    pub origin: Point<Pixels>,
    /// Pixels in a point.
    pub point: f32,
    /// Its size in points.
    pub width: f32,
    pub height: f32,
}

impl EditorCanvas {
    /// The window position of a point of the canvas.
    pub fn window(&self, x: f32, y: f32) -> Point<Pixels> {
        self.origin + gpui::point(gpui::px(x * self.point), gpui::px(y * self.point))
    }
}

#[derive(Default)]
pub(in crate::shell) struct Slot {
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Pixels in a point, at the last frame.
    pub point: Rc<Cell<f32>>,
}

/// What a press was on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum On {
    Nothing,
    /// The Step Sequencer's grid.
    Grid,
    /// The name of a pattern row.
    Name(usize),
    /// A note of a pitch grid.
    Note(usize),
    /// A lane of the Step Editor.
    Lane(usize),
}

/// A press on a canvas, until its release.
#[derive(Clone, Copy, Debug)]
pub(in crate::shell) struct Press {
    pub part: Part,
    pub surface: Surface,
    pub button: MouseButton,
    /// Where it was pressed and where the pointer was last, in points of the canvas.
    pub origin: (f32, f32),
    pub last: (f32, f32),
    /// The pointer went far enough for this not to be a click.
    pub moved: bool,
    pub clicks: usize,
    pub on: On,
}

#[derive(Default)]
pub(in crate::shell) struct State {
    slots: [[Slot; PARTS]; SURFACES],
    /// The press under way.
    pub press: Option<Press>,
    /// The pointer is over the docked pane or a window of the Step Sequencer.
    hover: [bool; SURFACES],
    /// The editor last pressed, which takes the keys over its other view.
    active: Option<(Pane, Surface)>,
    /// How far the Audio Track Editor's waveform is scrolled, in points, for each view.
    pub wave_scroll: [f32; SURFACES],
    /// How far the pitch grids are scrolled across and down.
    pub pitch_scroll: [(f32, f32); 3],
    /// How far the Step Editor's lanes are scrolled across and down.
    pub lanes_scroll: (f32, f32),
    /// The pointer's shape over a canvas.
    pub cursor: Option<(Part, Surface, CursorStyle)>,
    /// Where the pointer is over a canvas, for what lights up under it.
    pub over: Option<(Part, Surface, (f32, f32))>,
}

fn place(surface: Surface) -> usize {
    match surface {
        Surface::Dock => 0,
        Surface::Window => 1,
        Surface::Piano => 2,
    }
}

impl State {
    /// The floating Step Sequencer was pressed last and its keys are the ones in use.
    pub(in crate::shell) fn step_window_has_keys(&self, session: &Session) -> bool {
        self.active == Some((Pane::Steps, Surface::Window))
            && session.ui.editors.steps
            && prowave_studio::keys::focus::scope(&session.project, &session.ui)
                == Some(Scope::Steps)
    }

    pub(in crate::shell) fn slot(&self, part: Part, surface: Surface) -> &Slot {
        &self.slots[place(surface)][part as usize]
    }

    /// The canvas of `part` as last drawn.
    pub(in crate::shell) fn canvas(&self, part: Part, surface: Surface) -> Option<EditorCanvas> {
        let slot = self.slot(part, surface);
        let (bounds, point) = (slot.bounds.get(), slot.point.get());
        if bounds.size.width <= Pixels::ZERO || point <= 0.0 {
            return None;
        }
        Some(EditorCanvas {
            origin: bounds.origin,
            point,
            width: f32::from(bounds.size.width) / point,
            height: f32::from(bounds.size.height) / point,
        })
    }
}

impl Shell {
    /// Where the canvas of `part` was last drawn, unless it has not been.
    pub fn editor_canvas(&self, part: Part, surface: Surface) -> Option<EditorCanvas> {
        self.editors.canvas(part, surface)
    }

    /// The pointer on a canvas, handed to the editor it belongs to.
    pub(in crate::shell) fn canvas_mouse(
        &mut self,
        part: Part,
        surface: Surface,
        mouse: Mouse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match part {
            Part::Steps => self.steps_mouse(surface, mouse, window, cx),
            Part::DrummerPad => self.pad_mouse(surface, mouse, window, cx),
            Part::DrummerLanes => {}
            Part::Wave => self.wave_mouse(surface, mouse, window, cx),
            Part::Pitch | Part::Flex => self.pitch_mouse(part, surface, mouse, window, cx),
            Part::Tempo => self.tempo_mouse(surface, mouse, window, cx),
            Part::Lanes => self.lanes_mouse(mouse, window, cx),
        }
    }

    /// Takes note of a press, unless one is under way. Returns whether it did.
    pub(in crate::shell) fn begin_press(&mut self, press: Press) -> bool {
        if self.editors.press.is_some() {
            return false;
        }
        self.editors.press = Some(press);
        true
    }

    /// The press on this canvas, moved to `at`. A press whose button is no longer down was
    /// released where nothing heard it: it is released now.
    pub(in crate::shell) fn move_press(
        &mut self,
        part: Part,
        surface: Surface,
        at: (f32, f32),
        pressed: Option<MouseButton>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Press> {
        let held = self.editors.press?;
        if (held.part, held.surface) != (part, surface) {
            return None;
        }
        if pressed != Some(held.button) {
            let up = Mouse::Up {
                at: held.last,
                button: held.button,
            };
            self.canvas_mouse(part, surface, up, window, cx);
            return None;
        }
        let press = self.editors.press.as_mut()?;
        press.last = at;
        let (dx, dy) = (at.0 - press.origin.0, at.1 - press.origin.1);
        press.moved |= dx * dx + dy * dy > DRAG_FROM * DRAG_FROM;
        Some(*press)
    }

    /// The press on this canvas that `button` ends.
    pub(in crate::shell) fn end_press(
        &mut self,
        part: Part,
        surface: Surface,
        button: MouseButton,
    ) -> Option<Press> {
        self.editors
            .press
            .take_if(|p| (p.part, p.surface, p.button) == (part, surface, button))
    }

    /// Ends a press whose editor went away: what it was dragging is let go.
    fn drop_press(&mut self) -> bool {
        if self.editors.press.take().is_none() {
            return false;
        }
        let s = &mut self.session.ui;
        s.steps.gesture = None;
        s.editors.step_view.gesture = None;
        s.audio_editor.drag = None;
        s.flex.editor_dragging = false;
        s.tracks.tempo_editor.view.drag = None;
        s.crest.put_drag(None);
        self.driver.dragging = false;
        true
    }

    /// The pointer came over the Step Sequencer's pane or window, or left it.
    pub(in crate::shell) fn editor_hover(
        &mut self,
        surface: Surface,
        over: bool,
        cx: &mut Context<Self>,
    ) {
        self.editors.hover[place(surface)] = over;
        self.sync_piano_focus();
        cx.notify();
    }

    /// The pointer is over the docked Step Sequencer or Session Player, which then has the
    /// keys, as in the egui app.
    pub(in crate::shell) fn editor_pane_hovered(&self) -> bool {
        self.editors.hover[0]
            && matches!(
                self.session.ui.bottom,
                Bottom::Pane(Pane::Steps | Pane::Session)
            )
    }

    /// A press in an editor gives it the keys until a press elsewhere takes them.
    pub(in crate::shell) fn editor_pressed(&mut self, pane: Pane, surface: Surface) {
        self.editors.active = Some((pane, surface));
        let scope = match pane {
            Pane::Steps => Scope::Steps,
            Pane::AudioEditor => Scope::AudioEditor,
            _ => return,
        };
        self.session.ui.key_commands.memory.focus = Some(scope);
        self.session.ui.piano.key_focus = false;
        self.sync_piano_focus();
    }

    /// Runs `run` on the session with the floating Step Sequencer's view standing for the
    /// docked one: its window has the keys.
    pub(in crate::shell) fn with_step_keys<R>(&mut self, run: impl FnOnce(&mut Session) -> R) -> R {
        super::steps::swap_window(&mut self.session.ui);
        let out = run(&mut self.session);
        super::steps::swap_window(&mut self.session.ui);
        out
    }

    /// What a tick does for these editors: a gesture whose editor went away is over.
    pub(in crate::shell) fn follow_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(press) = self.editors.press {
            if !self.part_shown(press.part, press.surface) && self.drop_press() {
                self.drag_dropped(window, cx);
            }
        }
        for surface in [Surface::Dock, Surface::Window, Surface::Piano] {
            if !self.part_shown(Part::Steps, surface) {
                self.editors.hover[place(surface)] = false;
            }
        }
        self.follow_drummer_hover();
        self.load_pattern_libraries();
        self.follow_audio();
        self.follow_tempo();
        self.follow_crest();
        self.follow_lanes();
        self.sync_piano_focus();
        self.await_jobs(window, cx);
    }

    /// Whether the editor a canvas belongs to is on screen.
    fn part_shown(&self, part: Part, surface: Surface) -> bool {
        let s = &self.session.ui;
        let docked = |pane| surface == Surface::Dock && s.bottom == Bottom::Pane(pane);
        let windowed = |open: bool| surface == Surface::Window && open;
        match part {
            Part::Steps | Part::DrummerPad | Part::DrummerLanes => {
                docked(Pane::Steps)
                    || docked(Pane::Session)
                    || (surface == Surface::Dock && s.bottom == Bottom::PianoRoll)
                    || (surface == Surface::Piano && s.editors.piano)
                    || windowed(s.editors.steps)
            }
            Part::Wave | Part::Pitch => docked(Pane::AudioEditor) || windowed(s.editors.audio),
            Part::Tempo => docked(Pane::SmartTempo) || windowed(s.tracks.tempo_editor.window),
            Part::Flex => windowed(s.crest.open),
            Part::Lanes => windowed(s.step_lanes.open),
        }
    }

    /// What was started above is taken in by a later tick: the session looked for finished
    /// jobs before they were started.
    fn await_jobs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = &self.session.ui;
        let working = s.flex.busy()
            || !s.tracks.tempo_jobs.is_empty()
            || s.tracks.tempo_editor.multi.job.is_some();
        if working {
            self.schedule(LOOK_AGAIN, window, cx);
        }
    }

    /// The Flex Editor window finds the notes of the region it works on.
    fn follow_crest(&mut self) {
        let (p, s) = (&self.session.project, &mut self.session.ui);
        if s.crest.open {
            if let Some(at) = prowave_studio::crest::target(p, s) {
                prowave_studio::crest::request_notes(p, s, at);
            }
        }
    }

    /// A drummer's pane that went away under the pointer is no longer hovered.
    fn follow_drummer_hover(&mut self) {
        if !matches!(
            self.session.ui.bottom,
            Bottom::Pane(Pane::Steps | Pane::Session)
        ) {
            self.editors.hover[0] = false;
        }
    }
}
