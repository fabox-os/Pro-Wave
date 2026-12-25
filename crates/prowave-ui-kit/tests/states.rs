//! The live states really are drawn: the headless harness replays a pointer over the controls
//! and the pictures change where, and only where, they should.
#![cfg(any(target_os = "linux", target_os = "freebsd"))]

use gpui::{
    div, point, px, AppContext, Context, IntoElement, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, PlatformInput, Render, Styled, Window,
};
use prowave_ui_kit::headless::{Harness, Shot};
use prowave_ui_kit::{Button, Fader, Icon, Taper};

/// A button at (20, 20), 26 by 20, and a fader in a column at (20, 100), 30 by 130.
struct Two;

impl Render for Two {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .relative()
            .bg(prowave_ui_kit::hex(0x4d4d4d))
            .child(
                div()
                    .absolute()
                    .left(px(20.0))
                    .top(px(20.0))
                    .child(Button::new("button").icon(Icon::Flex, 13.0)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(20.0))
                    .top(px(100.0))
                    .w(px(30.0))
                    .h(px(130.0))
                    .child(
                        Fader::new("fader", 0.5, Taper::linear(0.0, 1.0))
                            .format(|v| format!("{v:.2}")),
                    ),
            )
    }
}

fn shot(harness: &mut Harness, input: Vec<PlatformInput>) -> Shot {
    harness
        .shot_after(200, 260, 1.0, |_, cx| cx.new(|_| Two), input)
        .expect("shot")
}

fn over(x: f32, y: f32, held: bool) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent {
        position: point(px(x), px(y)),
        modifiers: Modifiers::none(),
        pressed_button: held.then_some(MouseButton::Left),
    })
}

fn press(x: f32, y: f32) -> PlatformInput {
    PlatformInput::MouseDown(MouseDownEvent {
        position: point(px(x), px(y)),
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 1,
        first_mouse: false,
    })
}

/// A pixel of the button's face, beside its icon.
fn face(shot: &Shot) -> u32 {
    shot.pixel(24, 30)
}

#[test]
fn a_button_lightens_under_the_pointer_and_darkens_when_pressed() {
    let mut harness = Harness::new().expect("harness");
    let idle = shot(&mut harness, Vec::new());
    let hovered = shot(&mut harness, vec![over(30.0, 30.0, false)]);
    let pressed = shot(
        &mut harness,
        vec![over(30.0, 30.0, false), press(30.0, 30.0)],
    );
    let brightness = |color: u32| (color >> 8) & 0xff;
    assert!(brightness(face(&hovered)) > brightness(face(&idle)));
    assert!(brightness(face(&pressed)) < brightness(face(&idle)));
}

/// How many pixels of the strip above the fader differ.
fn changed_above(a: &Shot, b: &Shot) -> usize {
    (60..96)
        .flat_map(|y| (0..120).map(move |x| (x, y)))
        .filter(|&(x, y)| a.pixel(x, y) != b.pixel(x, y))
        .count()
}

#[test]
fn a_dragged_fader_shows_its_value_above_it() {
    let mut harness = Harness::new().expect("harness");
    let idle = shot(&mut harness, Vec::new());
    let dragged = shot(
        &mut harness,
        vec![press(35.0, 165.0), over(35.0, 150.0, true)],
    );
    assert!(changed_above(&idle, &dragged) > 200, "no value label");
}
