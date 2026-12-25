//! The one place where the pointer, the keys, the wheel and a screen reader become an [`Edit`]
//! gesture. A value control gives its `div` to [`drive`] and draws; nothing else.
//!
//! What a drag does is the egui app's: it moves the value by how far the pointer goes (a slider
//! instead follows the pointer), Shift makes the steps five times finer, a double click goes
//! back to the default.

use gpui::accesskit::{Action, ActionData};
use gpui::{
    canvas, App, Bounds, Context, CursorStyle, DispatchPhase, Entity, FocusHandle, HitboxBehavior,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, ScrollEvent, Stateful, StatefulInteractiveElement,
    Styled, Window,
};

use super::{point_of, Edit, OnEdit, Taper};

/// How much of the normal step a drag or a key makes while Shift is held.
pub(crate) const FINE: f32 = 0.2;
/// The part of the travel one arrow key or one notch of the wheel moves.
const KEY_STEP: f32 = 0.01;

/// How a drag moves a value along its travel.
#[derive(Clone, Copy)]
pub(crate) enum Motion {
    /// Vertically; `points` points of drag cross the whole travel.
    Vertical { points: f32 },
    /// Vertically along the control's own height, less `inset` points: a fader.
    Column { inset: f32 },
    /// Where the pointer is along the control's width, less `inset` points at each end: a
    /// slider.
    Along { inset: f32 },
    /// As far as the pointer went since the press, the value being points on screen: a pane
    /// divider. `grows` is the way that makes the value greater.
    Split { grows: Grow },
}

/// Which way a divider moves to make its value greater.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grow {
    Left,
    Right,
    Up,
    Down,
}

impl Grow {
    /// Whether the divider moves left and right.
    pub(crate) fn sideways(self) -> bool {
        matches!(self, Grow::Left | Grow::Right)
    }

    /// How much of a move of `(dx, dy)` goes this way.
    fn along(self, dx: f32, dy: f32) -> f32 {
        match self {
            Grow::Left => -dx,
            Grow::Right => dx,
            Grow::Up => -dy,
            Grow::Down => dy,
        }
    }
}

/// The points an arrow key moves a divider by.
const SPLIT_STEP: f32 = 10.0;

/// What a value control is right now.
#[derive(Clone)]
pub(crate) struct Drive {
    pub value: f32,
    pub taper: Taper,
    pub motion: Motion,
    /// What a double click and Backspace go back to.
    pub default: Option<f32>,
    /// Changes are whole multiples of this.
    pub step: Option<f32>,
    pub wheel: bool,
    pub disabled: bool,
    pub on_edit: Option<OnEdit>,
    /// What a double click and Backspace do in place of going to `default`: for an owner whose
    /// defaults are not one value of the control.
    pub reset: Option<OnReset>,
    /// What a click that changes nothing, and Return, do: to type a figure.
    pub click: Option<OnReset>,
}

/// How far the pointer may go between press and release for it to be a click, in points.
const CLICK_SLOP: f32 = 4.0;

/// The owner's own reset of a value control.
pub(crate) type OnReset = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

/// What a control remembers from one frame to the next: its keyboard focus and the gesture under
/// way. Never the value.
pub(crate) struct Gesture {
    focus: FocusHandle,
    slide: Slide,
    on_edit: Option<OnEdit>,
}

/// The gesture under way.
#[derive(Default)]
struct Slide {
    grab: Option<Grab>,
    /// `Begin` was reported and `End` is owed.
    begun: bool,
}

struct Grab {
    /// Where the button went down, and the fraction of the travel then.
    origin: Point<Pixels>,
    from: f32,
    last: Point<Pixels>,
    /// The value at the press, that steps are counted from.
    start: f32,
    fraction: f32,
    /// The last value the owner was told.
    told: f32,
}

impl Gesture {
    /// Whether the button is down on the control.
    pub fn grabbed(&self) -> bool {
        self.slide.grab.is_some()
    }

    pub fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// Whether letting go at `at` ends a click: nothing was changed and the pointer stayed.
    fn clicked(&self, at: Point<Pixels>, point: f32) -> bool {
        let near = |a: Pixels, b: Pixels| f32::from(a - b).abs() <= CLICK_SLOP * point;
        !self.slide.begun
            && self
                .slide
                .grab
                .as_ref()
                .is_some_and(|g| near(g.origin.x, at.x) && near(g.origin.y, at.y))
    }
}

impl Slide {
    /// Takes the new fraction of the travel and returns what to tell the owner.
    fn slide(&mut self, fraction: f32, drive: &Drive) -> Vec<Edit> {
        let Some(grab) = self.grab.as_mut() else {
            return Vec::new();
        };
        let fraction = fraction.clamp(0.0, 1.0);
        if fraction == grab.fraction {
            return Vec::new();
        }
        grab.fraction = fraction;
        let value = snap(drive, grab.start, drive.taper.value(fraction));
        if value == grab.told {
            return Vec::new();
        }
        grab.told = value;
        let mut edits = Vec::with_capacity(2);
        if !self.begun {
            self.begun = true;
            edits.push(Edit::Begin);
        }
        edits.push(Edit::Change(value));
        edits
    }

    fn release(&mut self) -> Vec<Edit> {
        self.grab = None;
        if std::mem::take(&mut self.begun) {
            vec![Edit::End]
        } else {
            Vec::new()
        }
    }
}

/// `value` as a whole number of steps from `start`, within the range.
fn snap(drive: &Drive, start: f32, value: f32) -> f32 {
    match drive.step {
        Some(step) if step > 0.0 => {
            let (min, max) = drive.taper.range();
            (start + ((value - start) / step).round() * step).clamp(min, max)
        }
        _ => value,
    }
}

/// The state of the control `id`. If the control stops being drawn during a gesture, the owner
/// is still told that it ended.
pub(crate) fn state(id: gpui::ElementId, window: &mut Window, cx: &mut App) -> Entity<Gesture> {
    window.use_keyed_state(id, cx, |window, cx: &mut Context<Gesture>| {
        let handle = window.window_handle();
        cx.on_release(move |gesture, cx| {
            if !gesture.slide.begun {
                return;
            }
            if let Some(on_edit) = gesture.on_edit.take() {
                cx.defer(move |cx| {
                    // A closed window has no one left to tell.
                    let _ = handle.update(cx, |_, window, cx| on_edit(&Edit::End, window, cx));
                });
            }
        })
        .detach();
        Gesture {
            focus: cx.focus_handle().tab_stop(true),
            slide: Slide::default(),
            on_edit: None,
        }
    })
}

fn report(on_edit: &Option<OnEdit>, edits: &[Edit], window: &mut Window, cx: &mut App) {
    if let Some(on_edit) = on_edit {
        for edit in edits {
            on_edit(edit, window, cx);
        }
    }
    if !edits.is_empty() {
        window.refresh();
    }
}

/// A whole gesture in one go: a key, a notch of the wheel, a double click.
fn jump(drive: &Drive, to: f32, window: &mut Window, cx: &mut App) {
    let (min, max) = drive.taper.range();
    let to = to.clamp(min, max);
    if to != drive.value {
        let edits = [Edit::Begin, Edit::Change(to), Edit::End];
        report(&drive.on_edit, &edits, window, cx);
    }
}

/// The value `notches` steps away, `fine` with Shift held.
fn nudged(drive: &Drive, notches: f32, fine: bool) -> f32 {
    match drive.step {
        Some(step) => drive.value + step * notches,
        None => {
            let part = KEY_STEP * if fine { FINE } else { 1.0 };
            let fraction = drive.taper.fraction(drive.value) + part * notches;
            drive.taper.value(fraction)
        }
    }
}

/// The value a key asks for, or `None` if the key is not one of the control's.
fn keyed(drive: &Drive, event: &KeyDownEvent) -> Option<f32> {
    let keys = &event.keystroke;
    let mods = keys.modifiers;
    if mods.control || mods.alt || mods.platform || mods.function {
        return None;
    }
    if let Motion::Split { grows } = drive.motion {
        // The arrows move the divider the way they point.
        let way = match keys.key.as_str() {
            "left" => Some(grows.along(-1.0, 0.0)),
            "right" => Some(grows.along(1.0, 0.0)),
            "up" => Some(grows.along(0.0, -1.0)),
            "down" => Some(grows.along(0.0, 1.0)),
            _ => None,
        };
        if let Some(way) = way {
            let step = SPLIT_STEP * if mods.shift { FINE } else { 1.0 };
            return (way != 0.0).then_some(drive.value + way * step);
        }
    }
    Some(match keys.key.as_str() {
        "up" | "right" => nudged(drive, 1.0, mods.shift),
        "down" | "left" => nudged(drive, -1.0, mods.shift),
        "pageup" => nudged(drive, 10.0, mods.shift),
        "pagedown" => nudged(drive, -10.0, mods.shift),
        "home" => drive.taper.value(0.0),
        "end" => drive.taper.value(1.0),
        "backspace" | "delete" => drive.default?,
        _ => return None,
    })
}

fn travel(extent: Pixels, inset: f32, point: f32) -> f32 {
    (f32::from(extent) - inset * point).max(1.0)
}

/// The fraction of the travel a slider has under the pointer.
fn under(position: Point<Pixels>, bounds: Bounds<Pixels>, inset: f32, point: f32) -> f32 {
    let x = f32::from(position.x - bounds.origin.x) - inset * point;
    x / travel(bounds.size.width, 2.0 * inset, point)
}

fn press(
    state: &Entity<Gesture>,
    drive: &Drive,
    event: &MouseDownEvent,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if event.click_count == 2 {
        if let Some(reset) = &drive.reset {
            reset(window, cx);
            return;
        }
        if let Some(default) = drive.default {
            jump(drive, default, window, cx);
            return;
        }
    }
    let point = point_of(window);
    let edits = state.update(cx, |gesture, cx| {
        // A release that never arrived, if any, is settled first.
        let mut edits = gesture.slide.release();
        gesture.slide.grab = Some(Grab {
            origin: event.position,
            from: drive.taper.fraction(drive.value),
            last: event.position,
            start: drive.value,
            fraction: drive.taper.fraction(drive.value),
            told: drive.value,
        });
        if let Motion::Along { inset } = drive.motion {
            if !event.modifiers.shift {
                let fraction = under(event.position, bounds, inset, point);
                edits.extend(gesture.slide.slide(fraction, drive));
            }
        }
        cx.notify();
        edits
    });
    report(&drive.on_edit, &edits, window, cx);
}

fn drag(
    state: &Entity<Gesture>,
    drive: &Drive,
    event: &MouseMoveEvent,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if !state.read(cx).grabbed() {
        return;
    }
    if event.pressed_button != Some(MouseButton::Left) {
        // The button was let go where we could not see it.
        window.release_pointer();
        release(state, drive, window, cx);
        return;
    }
    if drive.disabled {
        return;
    }
    let point = point_of(window);
    let shift = event.modifiers.shift;
    let fine = if shift { FINE } else { 1.0 };
    let edits = state.update(cx, |gesture, _| {
        let Some(grab) = gesture.slide.grab.as_mut() else {
            return Vec::new();
        };
        let moved = event.position - grab.last;
        grab.last = event.position;
        let (dx, dy) = (f32::from(moved.x), f32::from(moved.y));
        let fraction = match drive.motion {
            Motion::Vertical { points } => grab.fraction - dy / (points * point) * fine,
            Motion::Column { inset } => {
                grab.fraction - dy / travel(bounds.size.height, inset, point) * fine
            }
            Motion::Along { inset } if shift => {
                grab.fraction + dx / travel(bounds.size.width, 2.0 * inset, point) * fine
            }
            // Only a sideways move says where the pointer wants the value.
            Motion::Along { .. } if dx == 0.0 => grab.fraction,
            Motion::Along { inset } => under(event.position, bounds, inset, point),
            // From the press, so that the divider stays under the pointer after it was held
            // at a limit. Shift does not apply.
            Motion::Split { grows } => {
                let from = event.position - grab.origin;
                let went = grows.along(f32::from(from.x), f32::from(from.y));
                let (min, max) = drive.taper.range();
                grab.from + went / ((max - min) * point).max(1.0)
            }
        };
        gesture.slide.slide(fraction, drive)
    });
    report(&drive.on_edit, &edits, window, cx);
}

fn release(state: &Entity<Gesture>, drive: &Drive, window: &mut Window, cx: &mut App) {
    if !state.read(cx).grabbed() {
        return;
    }
    let edits = state.update(cx, |gesture, cx| {
        cx.notify();
        gesture.slide.release()
    });
    report(&drive.on_edit, &edits, window, cx);
    window.refresh();
}

/// The invisible layer over the control that takes the pointer.
fn pointer_layer(state: Entity<Gesture>, drive: Drive) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            if !drive.disabled {
                let style = match drive.motion {
                    Motion::Along { .. } => CursorStyle::ResizeLeftRight,
                    Motion::Split { grows } if grows.sideways() => CursorStyle::ResizeColumn,
                    Motion::Split { .. } => CursorStyle::ResizeRow,
                    _ => CursorStyle::ResizeUpDown,
                };
                window.set_cursor_style(style, &hitbox);
                if state.read(cx).grabbed() {
                    window.set_window_cursor_style(style);
                }
                let (state, drive) = (state.clone(), drive.clone());
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble
                        && event.button == MouseButton::Left
                        && hitbox.is_hovered(window)
                    {
                        // Keeps the keyboard focus where it is and the click to ourselves.
                        window.prevent_default();
                        cx.stop_propagation();
                        window.capture_pointer(hitbox.id);
                        press(&state, &drive, event, bounds, window, cx);
                    }
                });
            }
            let (moving, moved) = (state.clone(), drive.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    drag(&moving, &moved, event, bounds, window, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    let click = drive.click.as_ref().filter(|_| !drive.disabled);
                    let clicked = click.is_some()
                        && bounds.contains(&event.position)
                        && state.read(cx).clicked(event.position, point_of(window));
                    release(&state, &drive, window, cx);
                    if let Some(click) = click.filter(|_| clicked) {
                        click(window, cx);
                    }
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Makes `control` work: pointer, keys, wheel if asked, and screen reader actions.
pub(crate) fn drive(
    control: Stateful<gpui::Div>,
    state: &Entity<Gesture>,
    drive: Drive,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    state.update(cx, |gesture, _| gesture.on_edit = drive.on_edit.clone());
    let layer = pointer_layer(state.clone(), drive.clone());
    let mut control = control.relative().child(layer);
    if drive.disabled {
        return control;
    }
    let (held, keys) = (state.clone(), drive.clone());
    control = control
        .track_focus(state.read(cx).focus())
        .on_key_down(move |event, window, cx| {
            if held.read(cx).grabbed() {
                return;
            }
            let reset_key = matches!(event.keystroke.key.as_str(), "backspace" | "delete")
                && !event.keystroke.modifiers.modified();
            if let Some(reset) = keys.reset.as_ref().filter(|_| reset_key) {
                cx.stop_propagation();
                reset(window, cx);
                return;
            }
            let enter = event.keystroke.key == "enter" && !event.keystroke.modifiers.modified();
            if let Some(click) = keys.click.as_ref().filter(|_| enter) {
                cx.stop_propagation();
                click(window, cx);
                return;
            }
            if let Some(to) = keyed(&keys, event) {
                cx.stop_propagation();
                jump(&keys, to, window, cx);
            }
        });
    if drive.wheel {
        let turned = drive.clone();
        control = control.on_scroll(move |event: &ScrollEvent, window, cx| {
            let up = f32::from(event.delta.pixel_delta(window.line_height()).y);
            if up != 0.0 {
                cx.stop_propagation();
                let to = nudged(&turned, up.signum(), event.modifiers.shift);
                jump(&turned, to, window, cx);
            }
        });
    }
    for (action, notches) in [(Action::Increment, 1.0), (Action::Decrement, -1.0)] {
        let stepped = drive.clone();
        control = control.on_a11y_action(action, move |_, window, cx| {
            jump(&stepped, nudged(&stepped, notches, false), window, cx);
        });
    }
    control.on_a11y_action(Action::SetValue, move |data, window, cx| {
        if let Some(ActionData::NumericValue(to)) = data {
            jump(&drive, *to as f32, window, cx);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive_of(value: f32, step: Option<f32>) -> Drive {
        Drive {
            value,
            taper: Taper::linear(0.0, 100.0),
            motion: Motion::Vertical { points: 100.0 },
            default: Some(50.0),
            step,
            wheel: false,
            disabled: false,
            on_edit: None,
            reset: None,
            click: None,
        }
    }

    #[test]
    fn steps_are_counted_from_where_the_drag_started() {
        let drive = drive_of(10.25, Some(1.0));
        assert_eq!(snap(&drive, 10.25, 10.6), 10.25);
        assert_eq!(snap(&drive, 10.25, 12.0), 12.25);
        assert_eq!(snap(&drive, 10.25, 250.0), 100.0);
        assert_eq!(snap(&drive_of(10.25, None), 10.25, 10.6), 10.6);
    }

    #[test]
    fn a_gesture_opens_on_the_first_change_and_closes_once() {
        let drive = drive_of(50.0, None);
        let grab = Grab {
            origin: Point::default(),
            from: 0.5,
            last: Point::default(),
            start: 50.0,
            fraction: 0.5,
            told: 50.0,
        };
        let mut gesture = Slide {
            grab: Some(grab),
            begun: false,
        };
        assert_eq!(gesture.slide(0.5, &drive), []);
        assert_eq!(
            gesture.slide(0.75, &drive),
            [Edit::Begin, Edit::Change(75.0)]
        );
        assert_eq!(gesture.slide(2.0, &drive), [Edit::Change(100.0)]);
        assert_eq!(gesture.slide(3.0, &drive), []);
        assert_eq!(gesture.release(), [Edit::End]);
        assert_eq!(gesture.release(), []);
    }
}
