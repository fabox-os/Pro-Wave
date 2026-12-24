//! The Piano Roll: its tabs, bar, inspector and the roll (keys, ruler, grid and lane), docked
//! in the bottom pane or in a window of its own. The editing is `prowave-studio`'s; this draws
//! it and hands it the pointer and the keys.
//!
//! The roll is a view of its own, drawn again only when what it shows changes, so that the
//! playhead moving over it costs no notes (see `roll`).

mod bar;
mod inspector;
mod keys;
mod menus;
mod motion;
mod paint;
mod pointer;
mod roll;
mod step;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    div, App, AppContext, Bounds, Context, Div, Entity, InteractiveElement, ParentElement, Pixels,
    Point, Stateful, StatefulInteractiveElement, Styled,
};
use prowave_studio::piano_extras::FxNote;
use prowave_studio::piano_roll::content::{self, Shown};
use prowave_studio::piano_roll::{self as studio, Area, Areas, Geo, Sizes};
use prowave_studio::{Bottom, ViewState};
use prowave_ui_kit::{dp, Metrics};

use menus::PianoMenu;
pub(in crate::shell) use menus::Pick;
pub(in crate::shell) use step::content as step_content;

use self::roll::RollView;
use super::{Look, Shell};

/// Where the parts of a roll were last drawn, for tests and screenshots: the window point of
/// its top left, the pixels in a point, its areas in points from there and the grid's scale.
#[derive(Clone, Copy, Debug)]
pub struct PianoLayout {
    pub origin: Point<Pixels>,
    pub point: f32,
    pub areas: Areas,
    pub geo: Geo,
}

impl PianoLayout {
    /// The window position of a point of the roll.
    pub fn window(&self, x: f32, y: f32) -> Point<Pixels> {
        self.origin + gpui::point(gpui::px(x * self.point), gpui::px(y * self.point))
    }

    /// The window position of `beat` (from the region's start) on the row of `pitch`.
    pub fn at(&self, beat: f32, pitch: i32) -> Point<Pixels> {
        self.window(
            self.geo.x_of(beat),
            self.geo.y_of(pitch) + self.geo.key_h / 2.0,
        )
    }
}

/// Where a Piano Roll is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Dock,
    Window,
}

/// What one Piano Roll keeps between frames, besides the session's view state.
#[derive(Default)]
pub(in crate::shell) struct View {
    /// The part of the window the roll was last drawn in.
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Pixels in a point, at the last frame.
    pub point: Rc<Cell<f32>>,
    pub roll: Option<Entity<RollView>>,
    /// The pointer is over this editor.
    hover: bool,
    /// What the roll showed when it was last asked to draw.
    seen: Option<roll::Fingerprint>,
}

#[derive(Default)]
pub(in crate::shell) struct State {
    dock: View,
    window: View,
    /// The editor last pressed, which takes the keys while both show.
    active: Option<Surface>,
    gesture: Option<pointer::Gesture>,
    /// The velocity written beside the pointer while a drag sets it.
    readout: Option<(Surface, (f32, f32), u8)>,
    /// The pointer's shape over a roll.
    cursor: Option<(Surface, gpui::CursorStyle)>,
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

/// The sizes of a roll `height` points tall.
pub(super) fn sizes(m: &Metrics, height: f32) -> Sizes {
    let lane = height * m.piano_lane_share;
    Sizes {
        keys_w: m.piano_keys_w,
        ruler_h: m.piano_ruler_h,
        strip_h: m.piano_strip_h,
        bar: m.scrollbar_w,
        lane_h: lane.clamp(m.piano_lane_min_h, m.piano_lane_max_h).floor(),
        lane_gap: 4.0,
    }
}

/// The parts of the roll drawn in `bounds`, from its top left, in points.
pub(super) fn areas_of(bounds: Bounds<Pixels>, point: f32, m: &Metrics) -> Areas {
    let (w, h) = (
        f32::from(bounds.size.width) / point.max(0.1),
        f32::from(bounds.size.height) / point.max(0.1),
    );
    Areas::new(Area::new(0.0, 0.0, w, h), sizes(m, h))
}

/// Whether the editor of `surface` is on screen.
pub(super) fn open(s: &ViewState, surface: Surface) -> bool {
    match surface {
        Surface::Dock => s.bottom == Bottom::PianoRoll,
        Surface::Window => s.editors.piano,
    }
}

/// What the editor of `surface` shows: its own window has no tabs, so no Score.
pub(super) fn shown(p: &prowave_document::model::Project, s: &ViewState, at: Surface) -> Shown {
    match (content::shown(p, s), at) {
        (Shown::Score(t, r), Surface::Window) => Shown::Notes(t, r),
        (shown, _) => shown,
    }
}

/// The view state of the editor `surface`, the window's standing in for the docked one's
/// while `run` works on it.
pub(super) fn on_surface<R>(
    s: &mut ViewState,
    surface: Surface,
    run: impl FnOnce(&mut ViewState) -> R,
) -> R {
    if surface == Surface::Window {
        studio::swap_views(s);
    }
    let out = run(s);
    if surface == Surface::Window {
        studio::swap_views(s);
    }
    out
}

/// The view of the editor `surface`, to read.
pub(super) fn view_of(s: &ViewState, surface: Surface) -> &studio::PianoView {
    match surface {
        Surface::Dock => &s.piano,
        Surface::Window => &s.editors.piano_view,
    }
}

impl Shell {
    /// Makes the roll's view the first time its editor shows.
    pub(in crate::shell) fn make_piano(&mut self, surface: Surface, cx: &mut Context<Self>) {
        if self.piano.view(surface).roll.is_some() {
            return;
        }
        let shell = cx.weak_entity();
        let view = self.piano.view(surface);
        let (bounds, point) = (view.bounds.clone(), view.point.clone());
        let roll = cx.new(|_| RollView::new(shell, surface, bounds, point));
        self.piano.view_mut(surface).roll = Some(roll);
    }

    /// Where the roll of `surface` was last drawn, unless it has not been.
    pub fn piano_layout(&self, surface: Surface, cx: &App) -> Option<PianoLayout> {
        let view = self.piano.view(surface);
        let areas = self.piano_areas(surface, cx)?;
        let geo = Geo::new(areas.grid, view_of(&self.session.ui, surface), 1.0);
        Some(PianoLayout {
            origin: view.bounds.get().origin,
            point: view.point.get(),
            areas,
            geo,
        })
    }

    /// The parts of the roll of `surface` as it was last drawn, unless it has not been.
    pub(super) fn piano_areas(&self, surface: Surface, cx: &App) -> Option<Areas> {
        let view = self.piano.view(surface);
        let bounds = view.bounds.get();
        if bounds.size.width <= gpui::Pixels::ZERO {
            return None;
        }
        Some(areas_of(bounds, view.point.get(), cx.global::<Metrics>()))
    }

    /// Keeps the editors' views in step with the song: the region centred and fitted when it
    /// is another, the playhead followed while the transport runs, the scroll within reach.
    pub(in crate::shell) fn prepare_piano(&mut self, cx: &App) {
        for surface in [Surface::Dock, Surface::Window] {
            if !open(&self.session.ui, surface) {
                continue;
            }
            let Some(areas) = self.piano_areas(surface, cx) else {
                continue;
            };
            let (p, s) = (&mut self.session.project, &mut self.session.ui);
            let Shown::Notes(t, r) = shown(p, s, surface) else {
                continue;
            };
            let info = content::Region::new(p, (t, r));
            let grid = areas.grid;
            on_surface(s, surface, |s| {
                let v = &mut s.piano;
                v.open_region((t, r), &p.tracks[t].regions[r].notes, grid.h);
                v.apply_fit(grid.w, info.len_beats);
                let moving = p.playing || p.recording;
                v.follow(moving, info.position, info.len_beats, grid.w);
                v.clamp_scroll((grid.w, grid.h), info.len_beats);
            });
        }
    }

    /// Whether the editor has the keyboard: the pointer is over it, or it was pressed last.
    pub(in crate::shell) fn sync_piano_focus(&mut self) {
        let s = &self.session.ui;
        let dock = open(s, Surface::Dock);
        let window = open(s, Surface::Window);
        let over = |at| self.piano.view(at).hover && open(s, at);
        let surface = if over(Surface::Window) {
            Some(Surface::Window)
        } else if over(Surface::Dock) {
            Some(Surface::Dock)
        } else if s.piano.key_focus {
            match self.piano.active {
                Some(Surface::Window) if window => Some(Surface::Window),
                _ if dock => Some(Surface::Dock),
                _ => window.then_some(Surface::Window),
            }
        } else {
            None
        };
        let s = &mut self.session.ui;
        s.piano_focus = surface.is_some();
        s.editors.piano_focused = surface == Some(Surface::Window);
    }

    /// The pointer came over the editor or left it.
    fn piano_hover(&mut self, surface: Surface, over: bool, cx: &mut Context<Self>) {
        self.piano.view_mut(surface).hover = over;
        self.sync_piano_focus();
        cx.notify();
    }

    /// A press in the editor gives it the keys until a press in the Tracks area.
    fn piano_pressed(&mut self, surface: Surface) {
        self.piano.active = Some(surface);
        self.session.ui.piano.key_focus = true;
        self.session.ui.key_commands.memory.focus = None;
        self.sync_piano_focus();
    }

    /// A press in the Tracks area takes the keys back.
    pub(in crate::shell) fn leave_piano(&mut self) {
        self.session.ui.piano.key_focus = false;
        self.session.ui.key_commands.memory.focus = None;
        self.sync_piano_focus();
    }

    /// The roll draws again, after something it shows may have changed.
    pub(in crate::shell) fn redraw_piano(&mut self, cx: &mut Context<Self>) {
        for surface in [Surface::Dock, Surface::Window] {
            let view = self.piano.view_mut(surface);
            view.seen = None;
            if let Some(roll) = &view.roll {
                roll.update(cx, |_, cx| cx.notify());
            }
        }
    }

    /// What a tick does for the editors: waiting menu commands, the notes to let go of, and
    /// drawing the rolls again. A tick of the clock alone, `timed`, draws a roll only when what
    /// it shows changed.
    pub(in crate::shell) fn follow_piano(&mut self, timed: bool, cx: &mut Context<Self>) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        prowave_studio::note_select::run_pending(p, s);
        self.drop_lost_gesture();
        self.sync_piano_focus();
        self.prepare_piano(cx);
        if !timed || self.session.project.recording {
            self.redraw_piano(cx);
            return;
        }
        for surface in [Surface::Dock, Surface::Window] {
            if !open(&self.session.ui, surface) {
                continue;
            }
            let now = roll::Fingerprint::of(&self.session, surface);
            let view = self.piano.view_mut(surface);
            if view.seen.as_ref() == Some(&now) {
                continue;
            }
            view.seen = Some(now);
            if let Some(roll) = &view.roll {
                roll.update(cx, |_, cx| cx.notify());
            }
        }
    }

    /// What the MIDI FX make of region `at` that is not in it.
    pub(super) fn piano_fx(&mut self, surface: Surface, (t, r): (usize, usize)) -> Vec<FxNote> {
        let (p, s) = (&self.session.project, &mut self.session.ui);
        on_surface(s, surface, |s| {
            let extras = &mut s.piano.extras;
            if extras.show_fx {
                extras.fx_notes(p, t, r).to_vec()
            } else {
                Vec::new()
            }
        })
    }

    /// Lets go of the notes a click sounded, and plays the Step Input Keyboard's. Returns when
    /// to look again.
    pub(in crate::shell) fn sound_piano(&mut self, now: f64) -> Option<f64> {
        let down = self.driver.dragging;
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let mut again = prowave_studio::keys::cmds::step_input::sound(p, s, now);
        for surface in [Surface::Dock, Surface::Window] {
            let audition = &mut s.audition;
            let v = match surface {
                Surface::Dock => &mut s.piano,
                Surface::Window => &mut s.editors.piano_view,
            };
            if studio::release_audition(audition, v, down, now) {
                again = Some(again.map_or(0.03, |w: f64| w.min(0.03)));
            }
        }
        again
    }
}

/// The whole editor of `surface`, `height` points tall.
pub(super) fn editor(look: &Look, surface: Surface, height: f32) -> Stateful<Div> {
    let shell = look.shell.clone();
    let hovered = look.shell.clone();
    let t = look.theme;
    let id = match surface {
        Surface::Dock => "piano-editor",
        Surface::Window => "piano-window",
    };
    let body = match shown(look.project(), look.view(), surface) {
        Shown::Notes(t_, r) => div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(inspector::inspector(look, surface, (t_, r)))
            .child(roll::area(look, surface)),
        other => message(look, other),
    };
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .flex_shrink_0()
        .h(dp(height))
        .bg(t.mixer_bg)
        .on_hover(move |over, _, cx| {
            let over = *over;
            hovered.update(cx, |shell, cx| shell.piano_hover(surface, over, cx));
        })
        .capture_any_mouse_down(move |_, _, cx| {
            shell.update(cx, |shell, _| shell.piano_pressed(surface));
        })
        .children((surface == Surface::Dock).then(|| bar::tabs(look)))
        .child(bar::bar(look, surface))
        .child(body)
}

/// What stands where the notes would be.
fn message(look: &Look, shown: Shown) -> Div {
    let text = match shown {
        Shown::Score(..) => bar::not_available("Score Editor"),
        Shown::Steps { drummer: false, .. } => bar::not_available("Step Sequencer"),
        Shown::Steps { drummer: true, .. } => bar::not_available("Drummer Editor"),
        _ => super::choices::say(shown.message().unwrap_or_default()).to_string(),
    };
    div()
        .debug_selector(|| "piano-message".to_string())
        .flex()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .text_color(look.theme.text_dim)
        .child(text)
}

/// The bottom pane with the Piano Roll in it.
pub(super) fn pane(look: &Look) -> Div {
    // The divider above it is the last point of its height.
    let height = look.editor_h - 1.0;
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .child(editor(look, Surface::Dock, height))
}
