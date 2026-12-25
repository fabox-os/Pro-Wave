//! The Remix FX pads: hold and drag on a pad for its effect; across is the first value of the
//! effect and up is the second.

use gpui::{canvas, div, App, Context, Div, ParentElement, Styled, Window};
use prowave_engine::live::Pad as Effect;
use prowave_studio::live::pads::{next, pads as each, NAMES};
use prowave_ui_kit::{dp, hex, Button, ButtonLook, DpStyled, Icon, Pad, PadEvent, Theme};

use super::{say, Look, Shell};
use crate::shell::canvas::{Area, Canvas, WHITE};

/// The largest and smallest side of a pad, in points.
const SIDE: (f32, f32) = (56.0, 104.0);
const GAP: f32 = 6.0;

impl Shell {
    fn remix_pointer(
        &mut self,
        which: usize,
        side: f32,
        event: PadEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let held = |(x, y): (f32, f32)| {
            let unit = |v: f32| (v / side).clamp(0.0, 1.0);
            Some((unit(x), 1.0 - unit(y)))
        };
        let at = match event {
            PadEvent::Down { at, .. } | PadEvent::Drag { at, .. } => held(at),
            PadEvent::Up { .. } => None,
            PadEvent::Secondary { .. } => return,
        };
        let live = &mut self.session.ui.live;
        let latch = live.latch;
        if let Some(pad) = each(&mut live.remix).into_iter().nth(which) {
            *pad = next(*pad, at, latch);
        }
        self.tick(window, cx);
    }
}

fn paint(c: &mut Canvas, theme: Theme, side: f32, pad: Effect) {
    let whole = Area::new(0.0, 0.0, side, side);
    let fill = if pad.on { hex(0x2a4a78) } else { theme.grid };
    c.round(whole, 4.0, fill);
    c.outline(whole, 4.0, 1.0, hex(0x707070));
    if pad.on {
        let (x, y) = (pad.x * side, (1.0 - pad.y) * side);
        let line = hex(0xb0b0b0);
        c.rect(Area::new(x, 0.0, 1.0, side), line);
        c.rect(Area::new(0.0, y, side, 1.0), line);
        c.ellipse((x, y), (5.0, 5.0), 0.0, None, WHITE);
    }
}

fn pad(look: &Look, which: usize, side: f32, effect: Effect) -> Div {
    let painted = canvas(
        |_, _, _| (),
        move |bounds, (), window: &mut Window, cx: &mut App| {
            let theme = *cx.global::<Theme>();
            let mut c = Canvas::new(window, cx, bounds.origin);
            paint(&mut c, theme, side, effect);
        },
    )
    .size_full();
    let shell = look.shell.clone();
    let surface = Pad::new(("live-remix", which)).on_event(move |&event, window, cx| {
        shell.update(cx, |shell, cx| {
            shell.remix_pointer(which, side, event, window, cx);
        });
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(2.0))
        .child(
            div()
                .relative()
                .w(dp(side))
                .h(dp(side))
                .child(painted)
                .child(surface),
        )
        .child(say(NAMES[which]))
}

/// The row of pads, sized to the grid's `width`, and smaller in a low window so that the
/// grid keeps its rows.
pub(super) fn pads(look: &Look, width: f32) -> Div {
    let live = &look.view().live;
    let low = look.layout.height * 0.1;
    let side = ((width - 16.0 - 3.0 * GAP) / 4.0)
        .min(low)
        .clamp(SIDE.0, SIDE.1);
    let square = Button::new("live-latch")
        .look(ButtonLook::Field)
        .width(13.0)
        .height(13.0)
        .label(say("Latch"))
        .lit(look.theme.button_on);
    let square = if live.latch {
        square.icon(Icon::Check, 10.0)
    } else {
        square
    };
    let latch = look.toggle(square, live.latch, |s, on| s.ui.live.latch = on);
    let mut remix = live.remix;
    let effects = each(&mut remix).map(|p| *p);
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .px(dp(8.0))
        .py(dp(6.0))
        .border_t_dp(1.0)
        .border_color(look.theme.split)
        .child(
            div()
                .flex()
                .items_center()
                .gap(dp(6.0))
                .child(say("Remix FX"))
                .child(latch)
                .child(say("Latch")),
        )
        .child(
            div().flex().gap(dp(GAP)).children(
                effects
                    .into_iter()
                    .enumerate()
                    .map(|(which, effect)| pad(look, which, side, effect)),
            ),
        )
}
