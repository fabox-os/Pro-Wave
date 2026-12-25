//! The pointer on the roll: what a press lands on decides which gesture begins, and each move
//! and the release are handed to the studio. A gesture is one undo step.

use gpui::{
    px, App, Context, DispatchPhase, Entity, Hitbox, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PinchEvent, Pixels, Point, ScrollEvent, Window,
};
use prowave_document::model::Region;
use prowave_studio::piano_handles::{self, Part};
use prowave_studio::piano_lane::{self, Axis, LaneParam};
use prowave_studio::piano_roll::content::{self, Shown};
use prowave_studio::piano_roll::gesture::Hand;
use prowave_studio::piano_roll::{edit, piano_step, Areas, Geo, PianoView};
use prowave_studio::{piano_extras, piano_roll::Audition};

use super::{on_surface, shown, Surface};
use crate::shell::Shell;

/// How far the pointer goes before a press becomes a drag, in points.
const DRAG_FROM: f32 = 3.0;
/// The points one notch of a wheel scrolls, as in the egui app.
const LINE: f32 = 40.0;

/// A gesture on a roll, from its press to its release.
pub(super) struct Gesture {
    pub surface: Surface,
    kind: Kind,
    /// Where the button went down and where the pointer is, in the roll's points.
    origin: (f32, f32),
    at: (f32, f32),
    /// The pointer went further than a click allows.
    moved: bool,
    shift: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// On the keys: a note sounds, a drag is a glissando.
    Keys,
    Grid,
    /// A velocity stem of the lane.
    Velocity,
    /// MIDI Draw in a controller lane.
    Draw,
    /// The right button rubbing controller events out.
    Erase,
    Handles,
}

/// What a gesture works on.
pub(super) struct Ctx<'a> {
    pub(super) region: &'a mut Region,
    pub(super) v: &'a mut PianoView,
    pub(super) out: &'a mut Vec<Audition>,
    pub(super) track: u16,
    pub(super) geo: Geo,
    pub(super) areas: Areas,
    pub(super) len_beats: f32,
}

impl Ctx<'_> {
    pub(super) fn hand(&mut self) -> Hand<'_> {
        Hand {
            notes: &mut self.region.notes,
            v: self.v,
            out: self.out,
            track: self.track,
            geo: self.geo,
        }
    }

    /// The lane's beats, as the grid's.
    fn axis(&self) -> Axis {
        Axis {
            left: self.areas.lane.x,
            beat_px: self.geo.beat_px,
            scroll_x: self.geo.scroll_x,
        }
    }

    /// The step MIDI Draw writes events at.
    fn draw_step(&self) -> f32 {
        self.geo.step.clamp(1.0 / 32.0, 0.125)
    }
}

impl super::State {
    /// Where the pointer of the rubber band is, on the roll of `surface`.
    pub(super) fn gesture_pointer(&self, surface: Surface) -> Option<(f32, f32)> {
        let g = self.gesture.as_ref().filter(|g| g.surface == surface)?;
        Some(g.at)
    }
}

/// The points of the roll under window position `at`, its top left being at `origin`.
fn local(at: Point<Pixels>, origin: Point<Pixels>, point: f32) -> (f32, f32) {
    (
        f32::from(at.x - origin.x) / point,
        f32::from(at.y - origin.y) / point,
    )
}

fn point_of(window: &Window) -> f32 {
    f32::from(window.rem_size()) / 16.0
}

/// Hears the pointer over the roll: registered each time it is painted.
pub(super) fn listen(
    shell: &Entity<Shell>,
    surface: Surface,
    hitbox: Hitbox,
    origin: Point<Pixels>,
    window: &mut Window,
) {
    let (entity, pressed) = (shell.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !pressed.is_hovered(window) {
            return;
        }
        let at = local(event.position, origin, point_of(window));
        entity.update(cx, |shell, cx| {
            shell.roll_down(surface, at, event, window, cx);
        });
    });
    let (entity, over) = (shell.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let at = local(event.position, origin, point_of(window));
        let held = entity
            .read(cx)
            .piano
            .gesture
            .as_ref()
            .is_some_and(|g| g.surface == surface);
        if held {
            entity.update(cx, |shell, cx| {
                shell.roll_moved(at, event.pressed_button, window, cx);
            });
        } else if over.is_hovered(window) {
            entity.update(cx, |shell, cx| shell.roll_hover(surface, at, cx));
        }
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        let held = entity
            .read(cx)
            .piano
            .gesture
            .as_ref()
            .is_some_and(|g| g.surface == surface);
        if phase != DispatchPhase::Bubble || !held {
            return;
        }
        let at = local(event.position, origin, point_of(window));
        entity.update(cx, |shell, cx| {
            shell.roll_up(at, event.button, window, cx);
        });
    });
    let (entity, over) = (shell.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !over.should_handle_scroll(window) {
            return;
        }
        cx.stop_propagation();
        let point = point_of(window);
        let delta = event.delta.pixel_delta(px(LINE * point));
        let by = (f32::from(delta.x) / point, f32::from(delta.y) / point);
        entity.update(cx, |shell, cx| {
            shell.roll_wheel(surface, by, event.modifiers, cx);
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &PinchEvent, phase, window, cx| {
        // As for the wheel: a pinch after a key press still counts.
        if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
            return;
        }
        cx.stop_propagation();
        let (x, _) = local(event.position, origin, point_of(window));
        entity.update(cx, |shell, cx| {
            shell.roll_pinch(surface, x, 1.0 + event.delta, cx);
        });
    });
}

impl Shell {
    /// Runs `run` on the region the roll of `surface` shows. What it sounds carries its
    /// articulation.
    pub(super) fn on_roll<R>(
        &mut self,
        surface: Surface,
        cx: &App,
        run: impl FnOnce(&mut Ctx<'_>) -> R,
    ) -> Option<R> {
        let areas = self.piano_areas(surface, cx)?;
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let Shown::Notes(t, r) = shown(p, s, surface) else {
            return None;
        };
        let info = content::Region::new(p, (t, r));
        let snap = s.tracks.snap;
        on_surface(s, surface, |s| {
            let step = piano_step(snap, s.piano.beat_px, info.beats_per_bar, info.beat_unit);
            let geo = Geo::new(areas.grid, &s.piano, step);
            let heard = s.audition.len();
            let mut ctx = Ctx {
                region: &mut p.tracks[t].regions[r],
                v: &mut s.piano,
                out: &mut s.audition,
                track: t.min(u16::MAX as usize) as u16,
                geo,
                areas,
                len_beats: info.len_beats,
            };
            let out = run(&mut ctx);
            let notes = &p.tracks[t].regions[r].notes;
            piano_extras::audition_articulations(&mut s.audition, heard, notes, &s.piano.selected);
            Some(out)
        })
    }

    /// Ends a gesture whose editor went away under it (a key closed it): no release would be
    /// heard there, and the drag would hold back undo for good.
    pub(super) fn drop_lost_gesture(&mut self) {
        let Some(surface) = self.piano.gesture.as_ref().map(|g| g.surface) else {
            return;
        };
        let (p, s) = (&self.session.project, &self.session.ui);
        let there = super::open(s, surface) && matches!(shown(p, s, surface), Shown::Notes(..));
        if there {
            return;
        }
        self.piano.gesture = None;
        self.piano.readout = None;
        self.driver.dragging = false;
        on_surface(&mut self.session.ui, surface, |s| {
            s.piano.drag = prowave_studio::piano_roll::Drag::None;
            s.piano.lane.vel_drag = None;
            s.piano.lane.drawing = None;
            s.piano.handles.drag = None;
        });
        self.commit_piano(surface);
        self.session.end_gesture();
    }

    /// Rebuilds the engine's song after a change that no button holds.
    fn commit_piano(&mut self, surface: Surface) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        on_surface(s, surface, |s| edit::commit(p, &mut s.piano, false));
    }

    fn roll_down(
        &mut self,
        surface: Surface,
        (x, y): (f32, f32),
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.piano_pressed(surface);
        let Some(areas) = self.piano_areas(surface, cx) else {
            return;
        };
        if event.button == MouseButton::Left && areas.lane_label.contains(x, y) {
            self.open_lane_menu_at(surface, event.position, window, cx);
            return;
        }
        let shift = event.modifiers.shift;
        let kind = match event.button {
            MouseButton::Right => self.on_roll(surface, cx, |c| {
                if c.areas.grid.contains(x, y) {
                    c.hand().delete_at((x, y));
                    None
                } else {
                    erase(c, x, y).then_some(Kind::Erase)
                }
            }),
            MouseButton::Left => self.on_roll(surface, cx, |c| press(c, x, y)),
            _ => return,
        };
        let Some(kind) = kind else {
            return;
        };
        match kind {
            Some(kind) => {
                self.piano.gesture = Some(Gesture {
                    surface,
                    kind,
                    origin: (x, y),
                    at: (x, y),
                    moved: false,
                    shift,
                });
                self.driver.dragging = true;
                self.tick(window, cx);
            }
            // A right-click on a note has done its work.
            None => {
                self.commit_piano(surface);
                self.acted(window, cx);
            }
        }
    }

    fn roll_moved(
        &mut self,
        (x, y): (f32, f32),
        button: Option<MouseButton>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The button was let go where no window heard it.
        if button.is_none() {
            let button = match self.piano.gesture.as_ref().map(|g| g.kind) {
                Some(Kind::Erase) => MouseButton::Right,
                _ => MouseButton::Left,
            };
            self.roll_up((x, y), button, window, cx);
            return;
        }
        let Some(mut g) = self.piano.gesture.take() else {
            return;
        };
        g.at = (x, y);
        let (fx, fy) = g.origin;
        let first = !g.moved && (x - fx).hypot(y - fy) >= DRAG_FROM;
        g.moved |= first;
        let surface = g.surface;
        let (kind, shift, moved) = (g.kind, g.shift, g.moved);
        let readout = self.on_roll(surface, cx, |c| {
            let mut readout = None;
            match kind {
                Kind::Keys => c.hand().key(y),
                Kind::Grid => {
                    if first {
                        c.hand().drag_start((fx, fy), shift);
                    }
                    if moved {
                        readout = c.hand().drag_to((x, y));
                    }
                }
                Kind::Velocity => {
                    let lane = c.areas.lane;
                    let selected = c.v.selected.clone();
                    c.v.dirty |=
                        piano_lane::velocity_to(&c.v.lane, &mut c.region.notes, &selected, lane, y);
                }
                Kind::Draw => {
                    if let LaneParam::Control(num) = c.v.lane.param {
                        let (axis, lane, len) = (c.axis(), c.areas.lane, c.len_beats);
                        let at = |p| piano_lane::control_point(num, axis, lane, len, p);
                        if first {
                            c.v.lane.drawing = Some(at((fx, fy)));
                        }
                        if moved {
                            let step = c.draw_step();
                            c.v.dirty |= piano_lane::draw_to(
                                &mut c.v.lane,
                                &mut c.region.controls,
                                num,
                                at((x, y)),
                                step,
                            );
                        }
                    }
                }
                Kind::Erase => {
                    erase(c, x, y);
                }
                Kind::Handles => {
                    let (beat, step) = (c.axis().beat(x), c.geo.step);
                    c.v.dirty |= c.v.handles.drag_to(&mut c.region.notes, beat, step);
                }
            }
            readout
        });
        self.piano.readout = readout.flatten().map(|v| (surface, (x, y), v));
        self.piano.gesture = Some(g);
        self.tick(window, cx);
    }

    fn roll_up(
        &mut self,
        (x, y): (f32, f32),
        button: MouseButton,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(g) = self.piano.gesture.as_ref() else {
            return;
        };
        let wanted = if g.kind == Kind::Erase {
            MouseButton::Right
        } else {
            MouseButton::Left
        };
        if button != wanted {
            return;
        }
        let Some(g) = self.piano.gesture.take() else {
            return;
        };
        let now = self.seconds(cx);
        self.on_roll(g.surface, cx, |c| match g.kind {
            Kind::Grid => {
                if g.moved {
                    c.hand().drag_stop();
                } else {
                    c.hand().click((x, y), g.shift, now);
                }
            }
            Kind::Velocity => c.v.lane.vel_drag = None,
            Kind::Draw => {
                if let LaneParam::Control(num) = c.v.lane.param {
                    if !g.moved {
                        let at = piano_lane::control_point(
                            num,
                            c.axis(),
                            c.areas.lane,
                            c.len_beats,
                            g.origin,
                        );
                        let step = c.draw_step();
                        prowave_document::piano_ops::draw_controls(
                            &mut c.region.controls,
                            num,
                            at,
                            at,
                            step,
                        );
                        c.v.dirty = true;
                    }
                }
                c.v.lane.drawing = None;
            }
            Kind::Handles => c.v.handles.drag = None,
            Kind::Keys | Kind::Erase => {}
        });
        self.piano.readout = None;
        self.driver.dragging = false;
        self.commit_piano(g.surface);
        self.acted(window, cx);
    }
}

/// The handle of the Time Handles under a point of the strip.
pub(super) fn handle_at(c: &Ctx<'_>, x: f32, y: f32) -> Option<Part> {
    if !c.v.extras.show_handles || c.v.selected.len() < 2 {
        return None;
    }
    let (t0, t1) = piano_handles::span(&c.region.notes, &c.v.selected)?;
    let ends = (c.geo.x_of(t0), c.geo.x_of(t1));
    piano_handles::part_at(c.areas.strip, ends, (x, y))
}

/// The right button in a controller's lane rubs events out. Returns whether it was there.
fn erase(c: &mut Ctx<'_>, x: f32, y: f32) -> bool {
    let LaneParam::Control(num) = c.v.lane.param else {
        return false;
    };
    if !c.areas.lane.contains(x, y) {
        return false;
    }
    let axis = c.axis();
    c.v.dirty |= piano_lane::erase_at(&mut c.region.controls, num, axis, x);
    true
}

/// What a press of the left button begins.
fn press(c: &mut Ctx<'_>, x: f32, y: f32) -> Option<Kind> {
    let a = c.areas;
    if a.keys.contains(x, y) {
        c.hand().key(y);
        return Some(Kind::Keys);
    }
    if a.grid.contains(x, y) {
        return Some(Kind::Grid);
    }
    if a.lane.contains(x, y) {
        return Some(match c.v.lane.param {
            LaneParam::Velocity => {
                c.v.lane.drawing = None;
                let axis = c.axis();
                piano_lane::velocity_press(
                    &mut c.v.lane,
                    &c.region.notes,
                    &mut c.v.selected,
                    axis,
                    x,
                );
                let selected = c.v.selected.clone();
                c.v.dirty |=
                    piano_lane::velocity_to(&c.v.lane, &mut c.region.notes, &selected, a.lane, y);
                Kind::Velocity
            }
            LaneParam::Control(_) => {
                c.v.lane.vel_drag = None;
                Kind::Draw
            }
        });
    }
    let part = handle_at(c, x, y)?;
    let beat = c.axis().beat(x);
    c.v.handles
        .begin(&c.region.notes, &c.v.selected, part, beat);
    Some(Kind::Handles)
}
