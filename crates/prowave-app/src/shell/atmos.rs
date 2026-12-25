//! Dolby Atmos: the 3D Object Panner of a track and the settings of the room.

use std::rc::Rc;

use gpui::{
    canvas, div, App, Context, DispatchPhase, Div, HitboxBehavior, InteractiveElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, SharedString, Styled, Window,
};
use prowave_document::i18n::trf;
use prowave_engine::spatial::{Monitor, Role, MAX_OBJECTS};
use prowave_studio::atmos::panner::{editable, position_at, role_label, ROLES};
use prowave_studio::atmos::{axis_text, objects, placeable};
use prowave_studio::native_popup::Item;
use prowave_ui_kit::{
    dp, scroll_area, Anchoring, Button, ButtonLook, Icon, MenuButton, MenuSpec, Painter,
    ScrollAxes, Slider, Taper, Target,
};

use super::choices::{say, studio_menu};
use super::controls::{Param, Shape};
use super::{Look, Shell};

/// The width of the room's views and the sliders under them.
const VIEW_W: f32 = 260.0;
/// The margin of a view inside its box, in points.
const INSET: f32 = 8.0;

type Place = Rc<dyn Fn(f32, f32, &mut Window, &mut App)>;

/// One view of the room with the track's sides in it, the axis `rows` drawn upwards from `low`
/// to 1. A press or a drag calls `place` with the point, as (x, up) in room units.
fn view(
    look: &Look,
    id: &'static str,
    sides: Vec<[f32; 3]>,
    rows: usize,
    low: f32,
    height: f32,
    place: Option<Place>,
) -> Div {
    let theme = look.theme;
    let shell = look.shell.clone();
    let picture = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            let mut p = Painter::new(window, bounds);
            let (w, h) = p.size();
            let (iw, ih) = (w - 2.0 * INSET, h - 2.0 * INSET);
            let at = |x: f32, up: f32| {
                (
                    w / 2.0 + x * iw / 2.0,
                    h - INSET - (up - low) / (1.0 - low) * ih,
                )
            };
            p.round(0.0, 0.0, w, h, 4.0, theme.field);
            for (x, y, w, h) in [
                (INSET, INSET, iw, 1.0),
                (INSET, h - INSET - 1.0, iw, 1.0),
                (INSET, INSET, 1.0, ih),
                (w - INSET - 1.0, INSET, 1.0, ih),
            ] {
                p.rect(x, y, w, h, theme.control_line);
            }
            p.line(at(0.0, low), at(0.0, 1.0), 1.0, theme.button);
            p.line(at(-1.0, 0.0), at(1.0, 0.0), 1.0, theme.button);
            for side in &sides {
                let (x, y) = at(side[0], side[rows]);
                p.disc(x, y, 6.0, theme.atmos_puck);
            }
            let Some(place) = place.clone() else {
                return;
            };
            let point = f32::from(window.rem_size()) / 16.0;
            let room = move |position: gpui::Point<gpui::Pixels>| {
                let px = f32::from(position.x - bounds.origin.x) / point;
                let py = f32::from(position.y - bounds.origin.y) / point;
                let x = (px - w / 2.0) / (iw / 2.0);
                let up = low + (h - INSET - py) / ih * (1.0 - low);
                (x.clamp(-1.0, 1.0), up.clamp(low, 1.0))
            };
            let (down, on_down) = (shell.clone(), place.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && hitbox.is_hovered(window)
                {
                    cx.stop_propagation();
                    down.update(cx, |shell, _| shell.hold_pad(id));
                    let (x, up) = room(event.position);
                    on_down(x, up, window, cx);
                }
            });
            let (moving, on_move) = (shell.clone(), place.clone());
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                let held = event.pressed_button == Some(MouseButton::Left)
                    && moving.read(cx).pad == Some(id);
                if phase == DispatchPhase::Capture && held {
                    let (x, up) = room(event.position);
                    on_move(x, up, window, cx);
                }
            });
            let up = shell.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    up.update(cx, |shell, cx| shell.let_go_pad(id, window, cx));
                }
            });
        },
    )
    .size_full();
    div()
        .flex_shrink_0()
        .w(dp(VIEW_W))
        .h(dp(height))
        .child(picture)
        .debug_selector(move || id.to_string())
}

/// A note over several lines.
fn note(look: &Look, text: SharedString, dim: bool) -> Div {
    let ink = if dim {
        look.theme.text_dim
    } else {
        look.theme.text
    };
    div().w(dp(VIEW_W)).text_color(ink).child(text)
}

/// The list of ways a track goes into the room.
fn role_menu(look: &Look, id: SharedString, track: usize, role: Role) -> MenuButton {
    let shell = look.shell.clone();
    MenuButton::pop_up(id, SharedString::from(role_label(role)))
        .width(130.0)
        .label(say("Surround Panner"))
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_role_menu(track, target, window, cx);
            });
        })
}

/// A dial of the panner: a slider with its name and value.
struct Dial {
    id: &'static str,
    name: &'static str,
    value: f32,
    range: (f32, f32),
    text: String,
    param: Param,
}

fn slider(look: &Look, dial: Dial, enabled: bool) -> Div {
    let (low, high) = dial.range;
    div()
        .flex()
        .items_center()
        .gap(dp(6.0))
        .child(
            Slider::new(dial.id, dial.value, Taper::linear(low, high))
                .width(130.0)
                .label(say(dial.name))
                .disabled(!enabled)
                .on_edit(look.edit(dial.param)),
        )
        .child(div().w(dp(52.0)).child(dial.text))
        .child(say(dial.name))
}

/// The 3D Object Panner of the track it shows.
pub(super) fn panner(look: &Look) -> Div {
    let p = look.project();
    let column = div().flex().flex_col().gap(dp(6.0)).p(dp(10.0));
    let shown = look.view().file_menu.atmos.panner;
    let Some((i, t)) = shown
        .and_then(|i| p.tracks.get(i).map(|t| (i, t)))
        .filter(|(_, t)| placeable(t))
    else {
        return column;
    };
    if !p.atmos.on {
        let turn_on = Button::new("atmos-turn-on")
            .text(say("Turn On Dolby Atmos"))
            .width(160.0)
            .on_click(look.act(|s| s.project.atmos.on = true));
        let off = say("Dolby Atmos is off: the track plays in stereo.");
        return column.child(note(look, off, false)).child(turn_on);
    }
    if t.output > 0 {
        let bus = say("This track plays into a bus: the bus's track places it in the room.");
        return column.child(note(look, bus, false));
    }
    let s = t.params.spatial;
    let column = column.child(role_menu(look, "panner-role".into(), i, s.role));
    if s.role == Role::Stereo {
        let stereo = say("The pan knob places this track in L and R of the bed.");
        return column.child(note(look, stereo, false));
    }
    let at = position_at(t, p.position_beats);
    let free = editable(t);
    let paired = s.role == Role::Surround || s.stereo;
    let sides = if paired {
        vec![s.side(at, 0), s.side(at, 1)]
    } else {
        vec![at]
    };
    // A view moves two of the three axes and keeps the third.
    let place = |up_axis: usize| {
        let shell = look.shell.clone();
        free.then(|| {
            Rc::new(move |x: f32, up: f32, window: &mut Window, cx: &mut App| {
                shell.update(cx, |shell, cx| {
                    shell.move_puck(i, x, (up_axis, up), window, cx);
                });
            }) as Place
        })
    };
    let mut column = column
        .child(say("Top view (the screen is at the top)"))
        .child(view(
            look,
            "room-top",
            sides.clone(),
            1,
            -1.0,
            200.0,
            place(1),
        ))
        .child(say("Front view (the ceiling is at the top)"))
        .child(view(look, "room-front", sides, 2, 0.0, 90.0, place(2)));
    for (axis, (id, name)) in [
        ("position-x", "Position X"),
        ("position-y", "Position Y"),
        ("position-z", "Elevation"),
    ]
    .into_iter()
    .enumerate()
    {
        let low = if axis == 2 { 0.0 } else { -1.0 };
        let dial = Dial {
            id,
            name,
            value: at[axis],
            range: (low, 1.0),
            text: axis_text(axis as u8, at[axis]),
            param: Param::Position(i, axis),
        };
        column = column.child(slider(look, dial, free));
    }
    if !free {
        let read =
            say("The track reads its position automation. Choose Touch or Latch to move it.");
        column = column.child(note(look, read, true));
    }
    column = column.child(div().h(dp(1.0)).bg(look.theme.split));
    if s.role == Role::Object {
        let check = Button::new("stereo-object")
            .look(ButtonLook::Field)
            .width(13.0)
            .height(13.0)
            .label(say("Stereo object (two objects)"))
            .lit(look.theme.button_on);
        let check = if s.stereo {
            check.icon(Icon::Check, 10.0)
        } else {
            check
        };
        let check = look.toggle(check, s.stereo, move |session, on| {
            if let Some(t) = session.project.tracks.get_mut(i) {
                t.params.spatial.stereo = on;
            }
        });
        column = column.child(
            div()
                .flex()
                .items_center()
                .gap(dp(6.0))
                .child(check)
                .child(say("Stereo object (two objects)")),
        );
    }
    let shapes = [
        ("size", "Size", Shape::Size, s.size, true),
        ("spread", "Spread", Shape::Spread, s.spread, paired),
        ("lfe", "LFE", Shape::Lfe, s.lfe, s.role == Role::Surround),
    ];
    for (id, name, shape, value, shown) in shapes {
        if shown {
            let dial = Dial {
                id,
                name,
                value,
                range: (0.0, 1.0),
                text: format!("{:.0} %", value * 100.0),
                param: Param::Shape(i, shape),
            };
            column = column.child(slider(look, dial, true));
        }
    }
    column
}

/// The Dolby Atmos window: the room on or off, its monitoring and how each track goes into it.
pub(super) fn settings(look: &Look, cx: &App) -> Div {
    let p = look.project();
    let on = p.atmos.on;
    let check = Button::new("atmos-on")
        .look(ButtonLook::Field)
        .width(13.0)
        .height(13.0)
        .label(say("Dolby Atmos"))
        .lit(look.theme.button_on);
    let check = if on {
        check.icon(Icon::Check, 10.0)
    } else {
        check
    };
    let check = look.toggle(check, on, |s, on| s.project.atmos.on = on);
    let monitor = |id, text: &'static str, m: Monitor| {
        let button = Button::new(id).look(ButtonLook::Plain).text(say(text));
        look.toggle(button, p.atmos.monitor == m, move |s, _| {
            s.project.atmos.monitor = m;
        })
    };
    let top = div()
        .flex()
        .items_center()
        .gap(dp(6.0))
        .child(check)
        .child(say("Dolby Atmos"));
    let monitoring = div()
        .flex()
        .items_center()
        .gap(dp(6.0))
        .child(say("Monitoring"))
        .child(monitor(
            "monitor-binaural",
            "Binaural (headphones)",
            Monitor::Binaural,
        ))
        .child(monitor(
            "monitor-stereo",
            "Stereo speakers",
            Monitor::Stereo,
        ));
    let used = objects(p).len();
    let rows = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| placeable(t))
        .map(|(i, t)| {
            let row = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(dp(8.0))
                .h(dp(22.0))
                .child(
                    div()
                        .w(dp(150.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(t.name.clone()),
                );
            if t.output > 0 {
                return row.child(
                    div()
                        .text_color(look.theme.text_dim)
                        .child(say("Plays into a bus")),
                );
            }
            let id = SharedString::from(format!("atmos-role-{i}"));
            let panner = Button::new(SharedString::from(format!("atmos-panner-{i}")))
                .text(say("Panner…"))
                .width(70.0)
                .on_click(look.act(move |s| s.ui.file_menu.atmos.panner = Some(i)));
            let row = if on {
                row.child(role_menu(look, id, i, t.params.spatial.role))
            } else {
                row.child(
                    MenuButton::pop_up(id, SharedString::from(role_label(t.params.spatial.role)))
                        .width(130.0)
                        .disabled(true),
                )
            };
            row.child(panner.disabled(!on))
        })
        .fold(div().flex().flex_col(), |list, row| list.child(row));
    div()
        .flex()
        .flex_col()
        .size_full()
        .gap(dp(8.0))
        .p(dp(10.0))
        .child(top)
        .child(monitoring)
        .child(div().h(dp(1.0)).bg(look.theme.split))
        .child(trf("7.1.2 bed, {} of {} objects", &[&used, &MAX_OBJECTS]))
        .child(div().flex_1().min_h_0().child(scroll_area(
            "atmos-tracks",
            &look.scrolls.mappings,
            ScrollAxes::Vertical,
            rows,
            cx,
        )))
        .child(
            div().text_color(look.theme.text_dim).child(say(
                "The Stereo Out's effects and fader are heard in the monitoring, but are not in the ADM BWF file.",
            )),
        )
}

impl Shell {
    /// A drag in a view of the room started.
    fn hold_pad(&mut self, id: &'static str) {
        self.pad = Some(id);
        self.driver.dragging = true;
    }

    /// The puck of track `i` was dragged to `x` and to `up` on one other axis.
    fn move_puck(
        &mut self,
        i: usize,
        x: f32,
        (axis, up): (usize, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = &mut self.session.project;
        let Some(t) = p.tracks.get(i) else {
            return;
        };
        let mut to = position_at(t, p.position_beats);
        to[0] = x;
        to[axis] = up;
        prowave_studio::atmos::panner::move_to(p, i, to);
        self.tick(window, cx);
    }

    fn let_go_pad(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.pad != Some(id) {
            return;
        }
        self.pad = None;
        self.driver.dragging = false;
        if let Some(i) = self.session.ui.file_menu.atmos.panner {
            prowave_studio::atmos::panner::release(&mut self.session.project, i);
        }
        self.acted(window, cx);
    }

    fn open_role_menu(
        &mut self,
        i: usize,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = self.session.project.tracks.get(i) else {
            return;
        };
        let now = t.params.spatial.role;
        let items = ROLES
            .map(|r| Item::checked(role_label(r), r == now, r))
            .into_iter()
            .collect();
        let menu = studio_menu(items);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Below(target));
        self.show(
            spec,
            move |shell, id, window, cx| {
                let Some(role) = menu.action(id) else {
                    return;
                };
                if let Some(t) = shell.session.project.tracks.get_mut(i) {
                    t.params.spatial.role = role;
                }
                shell.acted(window, cx);
            },
            window,
            cx,
        );
    }
}
