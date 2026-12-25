//! Window > Show Musical Typing: the computer keyboard plays the selected instrument. Here are
//! the window, and the keys it hears: each is held until it comes up or the window loses the
//! keyboard.

use gpui::{div, Context, KeyDownEvent, KeyUpEvent, Keystroke, ParentElement, Styled};
use gpui::{Rgba, SharedString, Window};
use prowave_document::i18n::tr;
use prowave_studio::keys::Key;
use prowave_studio::musical_typing::{
    action_of, octave_name, Action, KeyEdge, MusicalTyping, Source, Typed, BEND_KEYS, BLACK_KEYS,
    MODULATION_KEYS, OCTAVE_KEYS, VELOCITY_KEYS, WHITE_KEYS,
};
use prowave_ui_kit::{dp, hex, typing_in_field, Pad, PadEvent};

use super::pads::centred;
use super::places::{Place, Places};
use crate::shell::canvas::{alpha, Area, Canvas};
use crate::shell::keys::press_of;
use crate::shell::{Look, Shell};

const KEY_W: f32 = 46.0;
const KEY_H: f32 = 118.0;
const PAD: f32 = 14.0;
const SMALL: (f32, f32) = (48.0, 42.0);
const LEFT: f32 = 96.0 + PAD;
const PIANO_Y: f32 = PAD + 26.0 + SMALL.1 + 14.0;
const ROW_3: f32 = PIANO_Y + KEY_H + 18.0;

pub(super) const SIZE: (f32, f32) = (
    WHITE_KEYS.len() as f32 * KEY_W + 2.0 * PAD + 96.0,
    ROW_3 + SMALL.1 + PAD,
);

/// The key of `keystroke` as Musical Typing knows it. GPUI names a key by what it prints, not
/// by its place: `places` puts the letters of other layouts back in theirs, and a shifted
/// character stands for the key of a US keyboard that types it.
fn typing_key(places: Places, keystroke: &Keystroke) -> Option<Key> {
    let key = match places.place(keystroke) {
        Place::At(key) => key,
        Place::Silent => return None,
        Place::Printed => match press_of(keystroke, false, cfg!(target_os = "macos"))?.key {
            Key::Colon => Key::Semicolon,
            Key::Exclamationmark => Key::Num1,
            key => key,
        },
    };
    action_of(key).map(|_| key)
}

/// The keys heard since the last tick, and those held down.
#[derive(Default)]
pub(in crate::shell) struct Keys {
    edges: Vec<KeyEdge>,
    /// Each key held, with the name GPUI gave it as it went down.
    held: Vec<(String, Key)>,
}

impl Keys {
    /// What the session is told at a tick.
    pub fn take(&mut self, in_text: bool) -> Typed {
        Typed {
            edges: std::mem::take(&mut self.edges),
            held: self.held.iter().map(|(_, key)| *key).collect(),
            in_text,
        }
    }

    fn edge(&mut self, key: Key, pressed: bool, repeat: bool) {
        self.edges.push(KeyEdge {
            key,
            pressed,
            repeat,
            modified: false,
        });
    }
}

impl Shell {
    /// A key going down while Musical Typing is open. Returns whether it plays: nothing else
    /// sees it then.
    pub(in crate::shell) fn typing_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let m = event.keystroke.modifiers;
        if !self.session.ui.typing.open
            || m.control
            || m.alt
            || m.platform
            || self.prompting()
            || typing_in_field(window, cx)
        {
            return false;
        }
        let places = Places::of(cx.keyboard_layout());
        let Some(key) = typing_key(places, &event.keystroke) else {
            return false;
        };
        let keys = &mut self.driver.typed;
        if !keys.held.iter().any(|(_, held)| *held == key) {
            keys.held.push((event.keystroke.key.clone(), key));
        }
        keys.edge(key, true, event.is_held);
        cx.stop_propagation();
        window.prevent_default();
        self.tick(window, cx);
        true
    }

    pub(in crate::shell) fn typing_up(
        &mut self,
        event: &KeyUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = typing_key(Places::of(cx.keyboard_layout()), &event.keystroke);
        let keys = &mut self.driver.typed;
        // A key that comes up may print something else than as it went down (Shift pressed
        // meanwhile): then its name finds it.
        let at = keys
            .held
            .iter()
            .position(|(_, held)| Some(*held) == found)
            .or_else(|| {
                let name = &event.keystroke.key;
                keys.held.iter().position(|(down, _)| down == name)
            });
        let Some(at) = at else {
            return;
        };
        let (_, key) = keys.held.remove(at);
        keys.edge(key, false, false);
        self.tick(window, cx);
    }

    /// The keyboard went to another window: what was held comes up, as no release will be
    /// heard.
    pub(in crate::shell) fn typing_lost(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let held = std::mem::take(&mut self.driver.typed.held);
        for (_, key) in &held {
            self.driver.typed.edge(*key, false, false);
        }
        if !held.is_empty() {
            self.tick(window, cx);
        }
    }
}

/// One key of the window: where it is, what it does and how it looks.
struct Cap {
    key: Key,
    action: Action,
    area: Area,
    caption: &'static str,
    face: Rgba,
    /// A key of the piano, with its letter at the foot.
    piano: bool,
    black: bool,
}

/// Every key, those drawn over others last.
fn caps() -> Vec<Cap> {
    let mut caps = Vec::new();
    let mut small = |key, caption, action, x: f32, y: f32, face| {
        caps.push(Cap {
            key,
            action,
            area: Area::new(x, y, SMALL.0, SMALL.1),
            caption,
            face,
            piano: false,
            black: false,
        });
    };
    let row_1 = PAD + 26.0;
    let mut x = LEFT;
    for (key, caption, action) in BEND_KEYS {
        small(key, caption, action, x, row_1, hex(0x1e6fc8));
        x += SMALL.0 + 2.0;
    }
    x += 10.0;
    for (key, caption, action) in MODULATION_KEYS {
        small(key, caption, action, x, row_1, hex(0x8a2bc2));
        x += SMALL.0 + 2.0;
    }
    let mut x = LEFT;
    for (key, caption, action) in OCTAVE_KEYS {
        small(key, caption, action, x, ROW_3, hex(0xcf9a0a));
        x += SMALL.0 + 2.0;
    }
    x += 14.0;
    for (key, caption, action) in VELOCITY_KEYS {
        small(key, caption, action, x, ROW_3, hex(0xd15a0a));
        x += SMALL.0 + 2.0;
    }
    caps.push(Cap {
        key: Key::Tab,
        action: Action::Sustain,
        area: Area::new(PAD, PIANO_Y + 30.0, 76.0, 50.0),
        caption: tr("sustain"),
        face: hex(0x1d8a3a),
        piano: false,
        black: false,
    });
    for (i, (key, semi)) in WHITE_KEYS.iter().enumerate() {
        caps.push(Cap {
            key: *key,
            action: Action::Note(*semi),
            area: Area::new(LEFT + i as f32 * KEY_W, PIANO_Y, KEY_W - 1.0, KEY_H),
            caption: "",
            face: hex(0xf4f4f4),
            piano: true,
            black: false,
        });
    }
    // Black keys sit between white ones: after C, D, F, G, A, C, D.
    for (key, semi, after) in BLACK_KEYS {
        let x = LEFT + (after as f32 + 1.0) * KEY_W - KEY_W * 0.3;
        caps.push(Cap {
            key,
            action: Action::Note(semi),
            area: Area::new(x, PIANO_Y, KEY_W * 0.6, KEY_H * 0.62),
            caption: "",
            face: hex(0x121212),
            piano: true,
            black: true,
        });
    }
    caps
}

fn paint_cap(c: &mut Canvas, cap: &Cap, lit: bool, places: Places) {
    let a = cap.area;
    let white = hex(0xffffff);
    if cap.piano {
        let face = if lit { hex(0x4d9fff) } else { cap.face };
        c.round(a, 3.0, face);
        c.outline(a, 3.0, 1.0, hex(0x555555));
        let ink = if cap.black || lit {
            white
        } else {
            hex(0x333333)
        };
        let x = a.x + a.w / 2.0;
        centred(c, x, a.bottom() - 14.0, 14.0, ink, places.label(cap.key));
        return;
    }
    c.round(a, 5.0, if lit { alpha(cap.face, 0.6) } else { cap.face });
    c.text_right(a.right() - 6.0, a.y + 12.0, 11.0, white, cap.caption);
    c.text(
        a.x + 8.0,
        a.bottom() - 10.0,
        13.0,
        white,
        places.label(cap.key),
    );
}

pub(super) fn content(look: &Look, places: Places) -> gpui::Div {
    let typing: &MusicalTyping = &look.view().typing;
    let caps = caps();
    let lit: Vec<bool> = caps
        .iter()
        .map(|cap| {
            if cap.piano {
                typing.is_down(cap.action)
            } else {
                typing.lit(cap.action)
            }
        })
        .collect();
    let pads: Vec<gpui::Div> = caps
        .iter()
        .map(|cap| {
            let action = cap.action;
            let shell = look.shell.clone();
            let on = move |event: &PadEvent, window: &mut Window, cx: &mut gpui::App| {
                let source = Source::Mouse(action);
                shell.update(cx, |shell, cx| {
                    let typing = &mut shell.session.ui.typing;
                    match event {
                        PadEvent::Down { .. } => typing.press(source, action),
                        PadEvent::Up { .. } => typing.release(source),
                        _ => return,
                    }
                    shell.tick(window, cx);
                });
            };
            let id: SharedString = format!("typing-{}", cap.key.name()).into();
            div()
                .absolute()
                .left(dp(cap.area.x))
                .top(dp(cap.area.y))
                .w(dp(cap.area.w))
                .h(dp(cap.area.h))
                .child(Pad::new(id).on_event(on))
        })
        .collect();
    let bend = format!("{}: {}", tr("Pitch Bend"), typing.bend_sign());
    let octave = format!("{}: {}", tr("Octave"), octave_name(typing.octave()));
    let velocity = format!("{}: {}", tr("Velocity"), typing.velocity());
    let text = look.theme.text;
    let paint = move |c: &mut Canvas| {
        for (cap, &lit) in caps.iter().zip(&lit) {
            paint_cap(c, cap, lit, places);
        }
        c.text(PAD, PAD + 14.0, 12.0, text, &bend);
        let modulation = LEFT + 8.0 * (SMALL.0 + 2.0) + 18.0;
        c.text(modulation, PAD + 40.0, 12.0, text, tr("Modulation"));
        c.text(PAD, ROW_3 + 20.0, 12.0, text, &octave);
        let after = LEFT + 4.0 * (SMALL.0 + 2.0) + 28.0;
        c.text(after, ROW_3 + 20.0, 12.0, text, &velocity);
    };
    let picture = super::pads::picture(SIZE, paint);
    div()
        .relative()
        .flex_shrink_0()
        .w(dp(SIZE.0))
        .h(dp(SIZE.1))
        .child(picture)
        .children(pads)
}
