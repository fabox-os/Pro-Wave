//! The screenshot harness itself: it renders with no display server, the same view gives the same
//! bytes, the interface scale applies to elements and painters alike, and text and icons draw.
#![cfg(any(target_os = "linux", target_os = "freebsd"))]

use gpui::{canvas, div, AppContext, Context, IntoElement, ParentElement, Render, Styled, Window};
use prowave_ui_kit::headless::{Harness, Shot};
use prowave_ui_kit::{dp, hex, icon, Icon, Painter, FONT_FAMILY};

const BACK: u32 = 0x101010;
const BOX: u32 = 0xff0000;
const PAINTED: u32 = 0x00ff00;

/// An element box and a painted rectangle, both 40 x 20 points.
struct Boxes;

impl Render for Boxes {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let painted = canvas(
            |_, _, _| (),
            |bounds, (), window, _| {
                Painter::new(window, bounds).rect(0.0, 0.0, 40.0, 20.0, hex(PAINTED));
            },
        )
        .w(dp(40.0))
        .h(dp(20.0));
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .bg(hex(BACK))
            .child(div().w(dp(40.0)).h(dp(20.0)).bg(hex(BOX)))
            .child(painted)
    }
}

struct Words {
    icon: Option<Icon>,
}

impl Render for Words {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .size_full()
            .bg(hex(BACK))
            .font_family(FONT_FAMILY)
            .text_size(dp(20.0))
            .text_color(hex(0xffffff));
        if let Some(name) = self.icon {
            root = root.child(icon(name, 32.0, hex(0xffffff)));
        } else {
            root = root.child("Tempo Мікшер");
        }
        root
    }
}

fn boxes(harness: &mut Harness, scale: f32) -> Shot {
    harness
        .shot(200, 120, scale, |_, cx| cx.new(|_| Boxes))
        .expect("boxes")
}

/// How many pixels are not the background.
fn inked(shot: &Shot) -> usize {
    let (w, h) = shot.image.dimensions();
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| shot.pixel(x, y) != BACK)
        .count()
}

#[test]
fn a_view_is_rendered_at_the_asked_size_and_twice_the_same() {
    let mut harness = Harness::new().expect("harness");
    let first = boxes(&mut harness, 1.0);
    assert_eq!(first.image.dimensions(), (200, 120));
    assert_eq!(first.pixel(1, 1), BOX);
    assert_eq!(first.pixel(1, 21), PAINTED);
    assert_eq!(first.pixel(199, 119), BACK);
    let second = boxes(&mut harness, 1.0);
    let other = boxes(&mut Harness::new().expect("second harness"), 1.0);
    assert_eq!(first.png().unwrap(), second.png().unwrap());
    assert_eq!(first.png().unwrap(), other.png().unwrap());
}

#[test]
fn the_interface_scale_reaches_elements_and_painters() {
    let mut harness = Harness::new().expect("harness");
    for scale in [1.0_f32, 1.5, 2.0] {
        let shot = boxes(&mut harness, scale);
        let (w, h) = ((40.0 * scale) as u32, (20.0 * scale) as u32);
        for (top, color) in [(0, BOX), (h, PAINTED)] {
            assert_eq!(shot.pixel(w - 1, top + h - 1), color, "scale {scale}");
            assert_eq!(shot.pixel(w, top), BACK, "scale {scale}");
        }
        assert_eq!(shot.pixel(0, 2 * h), BACK, "scale {scale}");
    }
}

#[test]
fn the_embedded_fonts_and_the_icons_draw() {
    let mut harness = Harness::new().expect("harness");
    let words = harness
        .shot(200, 60, 1.0, |_, cx| cx.new(|_| Words { icon: None }))
        .expect("words");
    assert!(inked(&words) > 200, "no text was drawn");
    for &name in Icon::ALL {
        let shot = harness
            .shot(48, 48, 1.0, |_, cx| cx.new(|_| Words { icon: Some(name) }))
            .expect("icon");
        assert!(inked(&shot) > 20, "{name:?} is blank");
    }
}
