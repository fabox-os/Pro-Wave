//! The drawn controls of the synth windows: drawbars, two-axis pads, step cells and the points
//! of an envelope.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    canvas, div, App, Bounds, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, Rgba,
    SharedString, StatefulInteractiveElement, Styled, Window,
};
use prowave_studio::session::Session;
use prowave_studio::synth_window::dials;
use prowave_ui_kit::{dp, hex, Pad, PadEvent};

use crate::shell::canvas::{alpha, Area, Canvas, BLACK, WHITE};
use crate::shell::{Look, Shell};

pub(super) const ACCENT: Rgba = hex(0x5cb8ff);
const FIELD: Rgba = hex(0x1e1f22);
const GRID: Rgba = hex(0x3a3a3a);

/// What a surface the pointer works on does with the application: the gesture from press to
/// release is one undo step.
pub(super) fn gesture(
    shell: &Entity<Shell>,
    on: impl Fn(&mut Session, &PadEvent) + 'static,
) -> impl Fn(&PadEvent, &mut Window, &mut App) + 'static {
    let shell = shell.clone();
    move |event, window, cx| {
        shell.update(cx, |shell, cx| {
            if matches!(event, PadEvent::Down { .. }) {
                shell.driver.dragging = true;
            }
            on(&mut shell.session, event);
            match event {
                PadEvent::Up { .. } => {
                    shell.driver.dragging = false;
                    shell.acted(window, cx);
                }
                PadEvent::Secondary { .. } => shell.acted(window, cx),
                PadEvent::Down { .. } | PadEvent::Drag { .. } => shell.tick(window, cx),
            }
        });
    }
}

/// A canvas `w` by `h` points painted by `paint`.
pub(super) fn picture(
    (w, h): (f32, f32),
    paint: impl Fn(&mut Canvas) + 'static,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
            let mut c = Canvas::new(window, cx, bounds.origin);
            c.clip(Area::new(0.0, 0.0, w, h), |c| paint(c));
        },
    )
    .absolute()
    .size_full()
}

/// A canvas `w` by `h` points painted by `paint`, under a pad that reports the pointer.
pub(super) fn surface(
    id: SharedString,
    (w, h): (f32, f32),
    paint: impl Fn(&mut Canvas) + 'static,
    on_event: impl Fn(&PadEvent, &mut Window, &mut App) + 'static,
) -> gpui::Div {
    div()
        .relative()
        .flex_shrink_0()
        .w(dp(w))
        .h(dp(h))
        .child(picture((w, h), paint))
        .child(Pad::new(id).on_event(on_event))
}

/// A line of text centred at `x`, its middle at `y`.
pub(super) fn centred(c: &mut Canvas, x: f32, y: f32, size: f32, color: Rgba, text: &str) {
    let width = c.width_of(text, size);
    c.text(x - width / 2.0, y, size, color, text);
}

pub(super) fn disc(c: &mut Canvas, x: f32, y: f32, radius: f32, color: Rgba) {
    c.ellipse((x, y), (radius, radius), 0.0, None, color);
}

/// An organ drawbar, 0 (pushed in) to 8 (pulled out): drag it down to pull it out.
pub(super) fn drawbar(
    look: &Look,
    id: SharedString,
    footage: &'static str,
    color: Rgba,
    value: f32,
    change: impl Fn(&mut Session, f32) + 'static,
) -> gpui::Div {
    const W: f32 = 34.0;
    const H: f32 = 150.0;
    const TOP: f32 = 14.0;
    let step = (H - 4.0 - TOP - 18.0) / 8.0;
    let text = look.theme.text;
    let paint = move |c: &mut Canvas| {
        let track = Area::new(8.0, TOP, W - 16.0, H - 4.0 - TOP);
        centred(c, W / 2.0, 6.0, 9.5, text, footage);
        c.round(track, 2.0, FIELD);
        let cap_top = track.y + value * step;
        c.rect(
            Area::new(W / 2.0 - 4.0, track.y, 8.0, cap_top - track.y),
            hex(0x9a9a9a),
        );
        c.round(Area::new(5.0, cap_top, W - 10.0, 18.0), 3.0, color);
        let ink = if color.r > 0.62 { BLACK } else { WHITE };
        let figure = format!("{value:.0}");
        centred(c, W / 2.0, cap_top + 9.0, 11.0, ink, &figure);
    };
    let place = move |y: f32| ((y - TOP - 9.0) / step).round().clamp(0.0, 8.0);
    surface(
        id,
        (W, H),
        paint,
        gesture(&look.shell, move |session, event| match *event {
            PadEvent::Down { at, .. } | PadEvent::Drag { at, .. } => {
                change(session, place(at.1));
            }
            _ => {}
        }),
    )
}

/// A square two-axis pad with a name in each corner (top left, top right, bottom left, bottom
/// right). `x` and `y` run 0 to 1, `y` downwards.
pub(super) fn xy(
    look: &Look,
    id: SharedString,
    side: f32,
    corners: [String; 4],
    (x, y): (f32, f32),
    change: impl Fn(&mut Session, f32, f32) + 'static,
) -> gpui::Div {
    // The dot stays inside the pad, so the ends of the range are a dot's radius in.
    let inner = side - 14.0;
    let text = look.theme.text;
    let paint = move |c: &mut Canvas| {
        c.round(Area::new(0.0, 0.0, side, side), 4.0, FIELD);
        c.rect(Area::new(side / 2.0, 0.0, 1.0, side), GRID);
        c.rect(Area::new(0.0, side / 2.0, side, 1.0), GRID);
        let (top, bottom) = (11.0, side - 11.0);
        for (i, name) in corners.iter().enumerate() {
            let y = if i < 2 { top } else { bottom };
            if i % 2 == 0 {
                c.text(5.0, y, 10.0, text, name);
            } else {
                c.text_right(side - 5.0, y, 10.0, text, name);
            }
        }
        let (dx, dy) = (7.0 + inner * x, 7.0 + inner * y);
        disc(c, dx, dy, 7.0, WHITE);
        disc(c, dx, dy, 5.5, ACCENT);
    };
    let place = move |at: (f32, f32)| {
        (
            ((at.0 - 7.0) / inner).clamp(0.0, 1.0),
            ((at.1 - 7.0) / inner).clamp(0.0, 1.0),
        )
    };
    surface(
        id,
        (side, side),
        paint,
        gesture(&look.shell, move |session, event| match *event {
            PadEvent::Down { at, .. } | PadEvent::Drag { at, .. } => {
                let (x, y) = place(at);
                change(session, x, y);
            }
            _ => {}
        }),
    )
}

/// One step of a pattern: filled by its velocity, lit while it plays.
pub(super) fn step(
    id: SharedString,
    velocity: f32,
    beat: bool,
    playing: bool,
    click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let back = if playing {
        hex(0x8a8a8a)
    } else if beat {
        hex(0x525252)
    } else {
        hex(0x404040)
    };
    let selector = id.clone();
    let fill = (velocity >= 1.0).then(|| {
        let strength = (velocity / 127.0).clamp(0.2, 1.0);
        div()
            .size_full()
            .rounded(dp(1.0))
            .bg(alpha(ACCENT, strength))
    });
    div()
        .id(id)
        .debug_selector(move || selector.to_string())
        .flex_shrink_0()
        .w(dp(13.0))
        .h(dp(14.0))
        .p(dp(2.0))
        .rounded(dp(2.0))
        .bg(back)
        .on_click(move |_, window, cx| click(window, cx))
        .children(fill)
}

/// A multi-stage envelope: drag a point sideways to change its time and up or down for its
/// level. `sustain` is the number (from 1) of the point held while the key is down.
pub(super) fn envelope(
    look: &Look,
    id: SharedString,
    (w, h): (f32, f32),
    points: Vec<(f32, f32)>,
    sustain: usize,
    moved: impl Fn(&mut Session, usize, f32, f32) + 'static,
) -> gpui::Div {
    let area = [7.0, 7.0, w - 14.0, h - 14.0];
    let placed = dials::envelope_points(area, &points);
    let drawn = placed.clone();
    let paint = move |c: &mut Canvas| {
        c.round(Area::new(0.0, 0.0, w, h), 4.0, FIELD);
        c.line(&drawn, 1.5, ACCENT);
        for (i, &(x, y)) in drawn.iter().enumerate() {
            let color = if i + 1 == sustain {
                hex(0xffb440)
            } else {
                WHITE
            };
            disc(c, x, y, 4.0, color);
        }
    };
    // The point taken hold of, and where the pointer last was.
    let held: Rc<Cell<Option<(usize, (f32, f32))>>> = Rc::default();
    let shell = look.shell.clone();
    let on = move |event: &PadEvent, window: &mut Window, cx: &mut App| {
        // The figures at the last draw, which each move redraws.
        match *event {
            PadEvent::Down { at, .. } => {
                held.set(dials::envelope_grab(&placed, at).map(|i| (i, at)));
            }
            PadEvent::Drag { at, .. } => {
                if let Some((i, was)) = held.get() {
                    let by = (at.0 - was.0, at.1 - was.1);
                    if let Some((time, level)) =
                        dials::envelope_move(&points, i, by, (area[2], area[3]))
                    {
                        shell.update(cx, |shell, cx| {
                            moved(&mut shell.session, i, time, level);
                            shell.tick(window, cx);
                        });
                        held.set(Some((i, at)));
                    }
                }
            }
            PadEvent::Up { .. } | PadEvent::Secondary { .. } => {}
        }
        shell.update(cx, |shell, cx| match event {
            PadEvent::Down { .. } => shell.driver.dragging = true,
            PadEvent::Up { .. } => {
                shell.driver.dragging = false;
                shell.acted(window, cx);
            }
            _ => {}
        });
    };
    surface(id, (w, h), paint, on)
}
