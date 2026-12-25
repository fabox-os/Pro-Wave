//! Ten thousand notes painted in one canvas: the load of experiment E2 (see docs/GPUI-PORT.md).

use gpui::{canvas, Context, IntoElement, Render, Styled, Window};
use prowave_ui_kit::{Painter, Theme};

pub(super) const NOTES: u32 = 10_000;

pub(super) struct Notes;

impl Render for Notes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let mut p = Painter::new(window, bounds);
                let (w, h) = p.size();
                p.rect(0.0, 0.0, w, h, t.roll_white);
                let columns = 200;
                let rows = NOTES / columns;
                let (cw, ch) = (w / columns as f32, h / rows as f32);
                for i in 0..NOTES {
                    // A fixed scatter of widths, so that the picture is the same every time.
                    let k = i.wrapping_mul(2_654_435_761) >> 28;
                    let x = (i % columns) as f32 * cw;
                    let y = (i / columns) as f32 * ch;
                    let color = if k % 3 == 0 { t.meter_green } else { t.insert };
                    p.round(
                        x,
                        y + 1.0,
                        cw * (0.4 + k as f32 / 32.0),
                        ch - 2.0,
                        2.0,
                        color,
                    );
                }
            },
        )
        .size_full()
    }
}
