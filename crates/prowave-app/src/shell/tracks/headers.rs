//! The track headers: number, icon, name, the buttons that record, mute and solo, the volume
//! slider and the pan knob; selection, the height of a track by its lower edge, and dragging a
//! header to another place.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    canvas, div, Bounds, Context, CursorStyle, DispatchPhase, Div, Entity, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Point, SharedString, Stateful, Styled, Window,
};
use prowave_document::model::{HeaderPart, Place, TrackKind, STACK_COLOR};
use prowave_document::track_icons::track_icon;
use prowave_studio::mixer::edit;
use prowave_studio::tracks_area::{self as area, db_to_slider, slider_to_db};
use prowave_ui_kit::{dp, Button, ButtonLook, DpStyled, Icon, Knob, Slider, Taper};

use super::geometry::{Geo, EDGE_GRIP};
use super::pointer::DRAG_FROM;
use super::{icons, Look};
use crate::shell::canvas::{colour, Area, Canvas};
use crate::shell::controls::Param;
use crate::shell::{choices, rename, texts, Shell, StripKey};

/// How far each level of a track stack is set in.
const INDENT: f32 = 14.0;
/// Rows lower than this have no room for the buttons.
const COMPACT: f32 = 46.0;
/// The volume slider's width and height.
const SLIDER: (f32, f32) = (56.0, 14.0);

/// What the pointer is doing to the headers.
pub(in crate::shell) enum HeaderDrag {
    /// Held on a header: it moves once the pointer has gone far enough.
    Move {
        from: usize,
        press_y: f32,
        moved: bool,
        /// Where it would go, and the y of the line that shows it.
        place: Option<(Place, f32)>,
    },
    /// The lower edge of a header.
    Height(usize),
}

/// M, S, R or I of a header: the same state as the strips'.
fn letter(look: &Look, track: usize, text: &'static str) -> Button {
    let t = look.theme;
    // The first track's buttons keep the plain names.
    let id = match track {
        0 => format!("track-{text}"),
        track => format!("track{track}-{text}"),
    };
    let button = Button::new(SharedString::from(id))
        .look(ButtonLook::Letter)
        .text(text)
        .width(17.0);
    let mut button = match text {
        "M" => button.lit(t.mute_on).label(choices::say("Mute")),
        "S" => button
            .lit(t.solo_on)
            .lit_ink(t.solo_ink)
            .label(choices::say("Solo")),
        "R" => button.lit(t.arm_on).label(choices::say("Record Enable")),
        _ => button
            .lit(t.monitor_on)
            .label(choices::say("Input Monitoring")),
    };
    if let Some(tip) = choices::button_tip(text) {
        button = button.tooltip(tip);
    }
    let Some(channel) = look.project().tracks.get(track) else {
        return button;
    };
    let folder = channel.is_stack_parent();
    let on = match text {
        "M" => channel.mute,
        "S" => channel.solo,
        "R" => channel.rec,
        _ => channel.monitor,
    };
    look.toggle(button, on, move |session, on| {
        let p = &mut session.project;
        match text {
            // A stack's Mute and Solo reach the tracks inside it.
            "M" if folder => p.set_folder_flags(track, Some(on), None),
            "S" if folder => p.set_folder_flags(track, None, Some(on)),
            _ => {
                let Some(t) = p.tracks.get_mut(track) else {
                    return;
                };
                *match text {
                    "M" => &mut t.mute,
                    "S" => &mut t.solo,
                    "R" => &mut t.rec,
                    _ => &mut t.monitor,
                } = on;
            }
        }
    })
}

/// Keeps a press on a control from selecting or dragging its header.
fn held(control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(control)
}

fn volume(look: &Look, i: usize) -> Div {
    let db = look.project().tracks[i].volume_db;
    let levels = look.meters.strip(StripKey::Track(i)).levels();
    let taper = || Taper::mapped(db_to_slider, slider_to_db);
    let slider = Slider::new(SharedString::from(format!("volume-{i}")), db, taper())
        .pill(SLIDER.1)
        .width(SLIDER.0)
        .meter(levels, taper())
        .default_value(0.0)
        .label(choices::say("Volume"))
        .format(texts::volume)
        .on_edit(look.edit(Param::TrackVolume(i)));
    let name = format!("volume-{i}");
    held(slider).debug_selector(move || name.clone())
}

fn pan(look: &Look, i: usize) -> Div {
    let knob = Knob::pan(
        SharedString::from(format!("pan-{i}")),
        look.project().tracks[i].pan,
    )
    .size(20.0)
    .format(texts::pan)
    .on_edit(look.edit(Param::Pan(i)));
    let name = format!("pan-{i}");
    held(knob).debug_selector(move || name.clone())
}

fn buttons(look: &Look, i: usize) -> Div {
    let track = &look.project().tracks[i];
    let folder = track.is_stack_parent();
    let mut letters = vec!["M", "S"];
    // Aux and Folder tracks hold no regions: there is nothing to record into.
    if !folder && track.kind.has_regions() {
        letters.push("R");
    }
    if !folder && track.kind == TrackKind::Audio {
        letters.push("I");
    }
    div()
        .flex()
        .items_center()
        .gap(dp(1.0))
        .children(letters.into_iter().map(|l| letter(look, i, l)))
}

fn header(look: &Look, i: usize, top: f32, height: f32) -> Stateful<Div> {
    let t = look.theme;
    let p = look.project();
    let track = &p.tracks[i];
    let folder = track.is_stack_parent();
    let shows = |part| !p.header_hidden.contains(&part);
    let selected = look.view().tracks.track_selected(p, i);
    let tall = height >= COMPACT;
    let fold = folder.then(|| {
        let arrow = if track.folded {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        };
        let button = Button::new(SharedString::from(format!("fold-{i}")))
            .icon(arrow, 9.0)
            .width(14.0)
            .label(choices::say("Show or hide the tracks inside"))
            .on_click(look.act(move |s| {
                if let Some(t) = s.project.tracks.get_mut(i) {
                    t.folded = !t.folded;
                }
            }));
        held(button)
    });
    let ink = if edit::silent(p, i) {
        t.text_dim
    } else {
        t.text
    };
    let name = shows(HeaderPart::Name).then(|| rename::name(look, "header", StripKey::Track(i)));
    let level = shows(HeaderPart::Volume).then(|| volume(look, i));
    let knob =
        (shows(HeaderPart::Pan) && (!folder || track.kind == TrackKind::Aux)).then(|| pan(look, i));
    let column = div().flex().flex_1().min_w_0().text_color(ink);
    // A tall row has the name over the buttons, the slider and the knob; a low one has room
    // for one line only, without the buttons.
    let column = if tall {
        let controls = div()
            .flex()
            .items_center()
            .gap(dp(4.0))
            .children(shows(HeaderPart::Buttons).then(|| buttons(look, i)))
            .child(div().flex_1())
            .children(level)
            .children(knob);
        column
            .flex_col()
            .gap(dp(3.0))
            .children(name)
            .child(controls)
    } else {
        column
            .items_center()
            .gap(dp(4.0))
            .child(div().flex().flex_1().min_w_0().children(name))
            .children(level)
            .children(knob)
    };
    let icon_side = (height - 14.0).clamp(22.0, 34.0);
    // The tracks inside a stack are marked with a thin bar at the left of their block.
    let line = (track.indent > 0).then(|| {
        div()
            .absolute()
            .left(dp(22.0 + f32::from(track.indent - 1) * INDENT + 5.0))
            .top_0()
            .bottom_0()
            .w(dp(1.0))
            .bg(colour(STACK_COLOR))
    });
    let press = look.on_shell(|shell, _, _| {
        shell.session.ui.key_commands.memory.focus = None;
    });
    let shell = look.shell.clone();
    let context = look.shell.clone();
    div()
        .id(("track-header", i))
        .debug_selector(move || format!("track-header-{i}"))
        .absolute()
        .top(dp(top))
        .left_0()
        .right_0()
        .h(dp(height))
        .flex()
        .items_center()
        .gap(dp(4.0))
        .px(dp(4.0))
        .overflow_hidden()
        .border_b_dp(1.0)
        .border_color(t.header_line)
        .bg(if selected { t.control_bar } else { t.header })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            press(window, cx);
            let keys = event.modifiers;
            let at = event.position;
            shell.update(cx, |shell, cx| {
                shell.header_down(i, at, keys.shift, keys.secondary(cx), window, cx);
            });
        })
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            context.update(cx, |shell, cx| {
                shell.header_menu(i, event.position, window, cx);
            });
        })
        .children(line)
        .children(shows(HeaderPart::Number).then(|| {
            div()
                .flex_shrink_0()
                .w(dp(18.0))
                .text_color(if selected { t.control_icon } else { t.label })
                .child(format!("{}", i + 1))
        }))
        .child(
            div()
                .flex_shrink_0()
                .w(dp(f32::from(track.indent) * INDENT)),
        )
        .children(fold)
        .children(shows(HeaderPart::Icon).then(|| icons::icon(track_icon(track), icon_side)))
        .child(column)
        .child(edge(look, i))
}

/// The strip along the bottom of a header that sets the track's height.
fn edge(look: &Look, i: usize) -> Stateful<Div> {
    let shell = look.shell.clone();
    div()
        .id(("track-edge", i))
        .debug_selector(move || format!("track-edge-{i}"))
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(dp(EDGE_GRIP * 1.5))
        .cursor(CursorStyle::ResizeUpDown)
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            cx.stop_propagation();
            let twice = event.click_count >= 2;
            shell.update(cx, |shell, cx| {
                if twice {
                    if let Some(t) = shell.session.project.tracks.get_mut(i) {
                        t.height = 1.0;
                    }
                }
                shell.tracks.header = Some(HeaderDrag::Height(i));
                shell.driver.dragging = true;
                shell.tick(window, cx);
            });
        })
}

/// The column of headers, `scrolled` points down, `width` points wide.
pub(super) fn headers(look: &Look, width: f32, scrolled: f32) -> Div {
    let t = look.theme;
    let geo = Geo::new(look.session);
    let rows = geo.rows.clone();
    let list = div()
        .absolute()
        .left_0()
        .right_0()
        .top(dp(-scrolled))
        .h(dp(geo.height()))
        .children(
            rows.iter()
                .enumerate()
                .filter(|(_, &(_, h))| h > 0.0)
                .map(|(i, &(top, h))| header(look, i, top, h)),
        );
    div()
        .relative()
        .flex_shrink_0()
        .h_full()
        .w(dp(width))
        .overflow_hidden()
        .bg(t.header)
        .border_r_dp(1.0)
        .border_color(t.header_line)
        .child(list)
        .child(listener(
            look.shell.clone(),
            look.tracks.headers.clone(),
            scrolled,
        ))
}

/// Over the headers: the line where a dragged one would go, and the rest of a drag, wherever
/// the pointer goes.
fn listener(
    shell: Entity<Shell>,
    column: Rc<Cell<Bounds<Pixels>>>,
    scrolled: f32,
) -> impl IntoElement {
    canvas(
        move |bounds, _, _| column.set(bounds),
        move |bounds, (), window, cx| {
            let state = shell.read(cx);
            let line = match &state.tracks.header {
                Some(HeaderDrag::Move {
                    moved: true,
                    place: Some((_, y)),
                    ..
                }) => Some(*y - scrolled),
                _ => None,
            };
            let color = cx.global::<prowave_ui_kit::Theme>().focus_line;
            if let Some(y) = line {
                let width = f32::from(bounds.size.width);
                let mut c = Canvas::new(window, cx, bounds.origin);
                let width = width / c.point;
                c.rect(Area::new(0.0, y - 1.0, width, 2.0), color);
            }
            listen(&shell, bounds.origin, scrolled, window);
        },
    )
    .absolute()
    .size_full()
}

fn listen(shell: &Entity<Shell>, origin: Point<Pixels>, scrolled: f32, window: &mut Window) {
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || entity.read(cx).tracks.header.is_none() {
            return;
        }
        let point = f32::from(window.rem_size()) / 16.0;
        let y = f32::from(event.position.y - origin.y) / point + scrolled;
        let held = event.pressed_button == Some(MouseButton::Left);
        entity.update(cx, |shell, cx| {
            if held {
                shell.header_moved(y, window, cx);
            } else {
                shell.header_up(window, cx);
            }
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && event.button == MouseButton::Left
            && entity.read(cx).tracks.header.is_some()
        {
            entity.update(cx, |shell, cx| shell.header_up(window, cx));
        }
    });
    let _ = MouseDownEvent::default;
}

impl Shell {
    fn header_down(
        &mut self,
        i: usize,
        at: Point<Pixels>,
        shift: bool,
        toggle: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (p, v) = (&mut self.session.project, &mut self.session.ui.tracks);
        v.click_track(p, i, shift, toggle);
        let point = f32::from(window.rem_size()) / 16.0;
        let column = self.tracks.headers.get();
        let press_y = f32::from(at.y - column.origin.y) / point + v.scroll_y;
        self.tracks.header = (!shift && !toggle).then_some(HeaderDrag::Move {
            from: i,
            press_y,
            moved: false,
            place: None,
        });
        self.acted(window, cx);
    }

    fn header_menu(
        &mut self,
        i: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (p, v) = (&mut self.session.project, &mut self.session.ui.tracks);
        // A right click on an unselected track selects it alone, as Logic does.
        if !v.track_selected(p, i) {
            v.click_track(p, i, false, false);
        }
        let items = area::track_menu(p, v, i);
        self.tick(window, cx);
        self.context_menu(items, at, window, cx);
    }

    fn header_moved(&mut self, y: f32, window: &mut Window, cx: &mut Context<Self>) {
        let geo = Geo::new(&self.session);
        let p = &mut self.session.project;
        match &mut self.tracks.header {
            Some(HeaderDrag::Height(i)) => {
                let i = *i;
                let top = geo.rows.get(i).map_or(0.0, |r| r.0);
                area::set_track_height(p, &self.session.ui.tracks, i, y - top);
                self.driver.dragging = true;
            }
            Some(HeaderDrag::Move {
                press_y,
                moved,
                place,
                ..
            }) => {
                *moved |= (y - *press_y).abs() >= DRAG_FROM;
                if *moved {
                    *place = Some(place_at(p, &geo, y));
                    self.driver.dragging = true;
                }
            }
            None => return,
        }
        self.tick(window, cx);
    }

    fn header_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(HeaderDrag::Move {
            from,
            moved: true,
            place: Some((place, _)),
            ..
        }) = self.tracks.header.take()
        {
            let (p, s) = (&mut self.session.project, &mut self.session.ui);
            area::drop_header(p, s, from, place);
        }
        self.driver.dragging = false;
        self.acted(window, cx);
    }
}

/// Where a header dropped at `y` goes, and the y of the line that shows it: above the row in
/// its upper half; into a stack at the middle of its parent; else after the row.
fn place_at(p: &prowave_document::model::Project, geo: &Geo, y: f32) -> (Place, f32) {
    let Some(i) = geo.row_at(y) else {
        return (Place::End, geo.height());
    };
    let (top, height) = geo.rows[i];
    let at = (y - top) / height;
    if p.tracks[i].is_stack_parent() && (0.3..0.7).contains(&at) {
        return (Place::Into(i), top + height / 2.0);
    }
    if at < 0.5 {
        return (Place::Before(i), top);
    }
    let next = area::visible_tracks(p).into_iter().find(|&j| j > i);
    (next.map_or(Place::End, Place::Before), top + height)
}
