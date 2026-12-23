//! The interface of [`prowave_studio::musical_typing`].
pub(crate) use prowave_studio::musical_typing::*;

use crate::egui_edge::own_key;
use crate::keys::Key;
#[cfg(test)]
use crate::recorder::LiveNote;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

/// The semitone (from the lowest C) each note key plays.
const NOTE_KEYS: [(Key, u8); 18] = [
    (Key::A, 0),
    (Key::W, 1),
    (Key::S, 2),
    (Key::E, 3),
    (Key::D, 4),
    (Key::F, 5),
    (Key::T, 6),
    (Key::G, 7),
    (Key::Y, 8),
    (Key::H, 9),
    (Key::U, 10),
    (Key::J, 11),
    (Key::K, 12),
    (Key::O, 13),
    (Key::L, 14),
    (Key::P, 15),
    (Key::Semicolon, 16),
    (Key::Quote, 17),
];

/// What the key `key` does, if anything.
pub fn action_of(key: Key) -> Option<Action> {
    if let Some((_, semi)) = NOTE_KEYS.iter().find(|(k, _)| *k == key) {
        return Some(Action::Note(*semi));
    }
    Some(match key {
        Key::Z => Action::OctaveDown,
        Key::X => Action::OctaveUp,
        Key::C => Action::VelocityDown,
        Key::V => Action::VelocityUp,
        Key::Num1 => Action::BendDown,
        Key::Num2 => Action::BendUp,
        Key::Num3 => Action::Modulation(0),
        Key::Num4 => Action::Modulation(1),
        Key::Num5 => Action::Modulation(2),
        Key::Num6 => Action::Modulation(3),
        Key::Num7 => Action::Modulation(4),
        Key::Num8 => Action::Modulation(5),
        Key::Tab => Action::Sustain,
        _ => return None,
    })
}

/// The name of the C that is `octave` (Logic's numbering: middle C is C3).
pub fn octave_name(octave: i8) -> String {
    format!("C{octave}")
}

/// Reads this frame's key events. Call every frame; it does nothing while the window is
/// closed (a key that was down then is let go).
pub fn read_keys(typing: &mut MusicalTyping, ctx: &egui::Context) {
    if !typing.open {
        if !typing.down.is_empty() || !typing.sustained.is_empty() {
            typing.release_all();
        }
        return;
    }
    // Typing in a text field is typing, not playing (a focused button is not).
    if ctx.text_edit_focused() {
        typing.release_all();
        return;
    }
    let events = ctx.input(|i| i.events.clone());

    for event in events {
        let egui::Event::Key {
            key,
            physical_key,
            pressed,
            repeat,
            modifiers,
            ..
        } = event
        else {
            continue;
        };
        let Some(key) = own_key(physical_key.unwrap_or(key)) else {
            continue;
        };
        let Some(action) = action_of(key) else {
            continue;
        };
        if pressed {
            // Ctrl, Cmd and Alt are for the app's own key commands (Ctrl+Z, Cmd+K…).
            if repeat || modifiers.command || modifiers.alt || modifiers.ctrl || modifiers.mac_cmd {
                continue;
            }
            typing.press(Source::Key(key), action);
        } else {
            typing.release(Source::Key(key));
        }
    }
    // A key that was let go while the window had no focus never sends its release: the
    // keys that are no longer down are let go.
    let held: Vec<Source> = typing.down.iter().map(|d| d.source).collect();
    for s in held {
        if let Source::Key(k) = s {
            let down = egui::Key::from_name(k.name());
            if !ctx.input(|i| down.is_some_and(|k| i.key_down(k))) {
                typing.release(s);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The window.

const WHITE: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf4);
const BLACK: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
const LIT: Color32 = Color32::from_rgb(0x4d, 0x9f, 0xff);
const KEY_W: f32 = 46.0;
const KEY_H: f32 = 118.0;
const PAD: f32 = 14.0;

/// The label a key shows (its letter).
fn key_label(key: Key) -> &'static str {
    match key {
        Key::Semicolon => ";",
        Key::Quote => "'",
        Key::Tab => "tab",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        other => other.name(),
    }
}

/// The window, while Musical Typing is open. `track_name` is the instrument that is played.
pub fn show(ctx: &egui::Context, typing: &mut MusicalTyping, track_name: Option<&str>) {
    if !typing.open {
        return;
    }
    let mut open = true;
    let title = match track_name {
        Some(n) => format!("{} - {n}", crate::i18n::tr("Musical Typing")),
        None => crate::i18n::tr("Musical Typing").to_string(),
    };
    egui::Window::new(title)
        .id(egui::Id::unique("musical_typing_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| draw(ui, typing));
    if !open {
        typing.open = false;
        typing.release_all();
    }
}

/// A small coloured key: its label, and a caption above it. Plays `action` with the mouse.
#[allow(clippy::too_many_arguments)]
fn small_key(
    ui: &mut Ui,
    typing: &mut MusicalTyping,
    rect: Rect,
    key: Key,
    caption: &str,
    colour: Color32,
    action: Action,
    lit: bool,
) {
    let resp = ui.interact(
        rect,
        ui.scope_id().with(("mt_small", key.name())),
        Sense::click_and_drag(),
    );
    mouse(typing, &resp, action);
    let g = ui.painter_at(rect);
    let fill = if lit || resp.is_pointer_button_down_on() {
        colour.gamma_multiply(0.6)
    } else {
        colour
    };
    g.rect_filled(rect, 5.0, fill);
    g.text(
        rect.right_top() + egui::vec2(-6.0, 12.0),
        Align2::RIGHT_CENTER,
        caption,
        FontId::proportional(11.0),
        Color32::WHITE,
    );
    g.text(
        rect.left_bottom() + egui::vec2(8.0, -10.0),
        Align2::LEFT_CENTER,
        key_label(key),
        FontId::proportional(13.0),
        Color32::WHITE,
    );
}

/// Presses and releases `action` as the pointer goes down on and up from `resp`.
fn mouse(typing: &mut MusicalTyping, resp: &egui::Response, action: Action) {
    let source = Source::Mouse(action);
    if resp.is_pointer_button_down_on() {
        typing.press(source, action);
    } else {
        typing.release(source);
    }
}

fn draw(ui: &mut Ui, typing: &mut MusicalTyping) {
    let top = ui.min_rect().min + egui::vec2(PAD, PAD);
    let whites = [
        Key::A,
        Key::S,
        Key::D,
        Key::F,
        Key::G,
        Key::H,
        Key::J,
        Key::K,
        Key::L,
        Key::Semicolon,
        Key::Quote,
    ];
    let width = whites.len() as f32 * KEY_W + 2.0 * PAD + 96.0;
    let height = 34.0 + 50.0 + KEY_H + 20.0 + 56.0 + PAD * 2.0;
    let (area, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let origin = area.min;
    let _ = top;
    let label = |ui: &Ui, pos: Pos2, text: String| {
        ui.painter().text(
            pos,
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(12.0),
            Color32::from_gray(0xb8),
        );
    };

    // Pitch Bend (1, 2) and Modulation (3 to 8).
    let row1 = origin.y + PAD;
    label(
        ui,
        Pos2::new(origin.x + PAD, row1 + 14.0),
        format!(
            "{}: {}",
            crate::i18n::tr("Pitch Bend"),
            match typing.bend() {
                BEND_MAX => "+".to_string(),
                1 => "-".to_string(),
                _ => "0".to_string(),
            }
        ),
    );
    let small = egui::vec2(48.0, 42.0);
    let blue = Color32::from_rgb(0x1e, 0x6f, 0xc8);
    let purple = Color32::from_rgb(0x8a, 0x2b, 0xc2);
    let mut x = origin.x + 96.0 + PAD;
    for (key, caption, action) in [
        (Key::Num1, "-", Action::BendDown),
        (Key::Num2, "+", Action::BendUp),
    ] {
        let lit = typing.is_down(action);
        small_key(
            ui,
            typing,
            Rect::from_min_size(Pos2::new(x, row1 + 26.0), small),
            key,
            caption,
            blue,
            action,
            lit,
        );
        x += small.x + 2.0;
    }
    x += 10.0;
    for (n, key) in [
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
    ]
    .into_iter()
    .enumerate()
    {
        let caption = match n {
            0 => "off",
            5 => "max",
            _ => "",
        };
        let action = Action::Modulation(n as u8);
        let lit = typing.modulation() == MODULATION[n];
        small_key(
            ui,
            typing,
            Rect::from_min_size(Pos2::new(x, row1 + 26.0), small),
            key,
            caption,
            purple,
            action,
            lit,
        );
        x += small.x + 2.0;
    }
    label(
        ui,
        Pos2::new(x + 8.0, row1 + 40.0),
        crate::i18n::tr("Modulation").to_string(),
    );

    // Sustain and the piano.
    let piano_y = row1 + 26.0 + small.y + 14.0;
    let green = Color32::from_rgb(0x1d, 0x8a, 0x3a);
    let sustain_rect = Rect::from_min_size(
        Pos2::new(origin.x + PAD, piano_y + 30.0),
        egui::vec2(76.0, 50.0),
    );
    {
        let lit = typing.sustaining();
        small_key(
            ui,
            typing,
            sustain_rect,
            Key::Tab,
            crate::i18n::tr("sustain"),
            green,
            Action::Sustain,
            lit,
        );
    }
    let piano_x = origin.x + 96.0 + PAD;
    // White keys first, then the black keys on top.
    let white_semis = [0u8, 2, 4, 5, 7, 9, 11, 12, 14, 16, 17];
    for (i, key) in whites.iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(piano_x + i as f32 * KEY_W, piano_y),
            egui::vec2(KEY_W - 1.0, KEY_H),
        );
        piano_key(ui, typing, rect, *key, white_semis[i], false);
    }
    // Black keys sit between white ones: after C, D, F, G, A, C, D.
    let blacks = [
        (Key::W, 1u8, 0usize),
        (Key::E, 3, 1),
        (Key::T, 6, 3),
        (Key::Y, 8, 4),
        (Key::U, 10, 5),
        (Key::O, 13, 7),
        (Key::P, 15, 8),
    ];
    for (key, semi, after) in blacks {
        let rect = Rect::from_min_size(
            Pos2::new(
                piano_x + (after as f32 + 1.0) * KEY_W - KEY_W * 0.3,
                piano_y,
            ),
            egui::vec2(KEY_W * 0.6, KEY_H * 0.62),
        );
        piano_key(ui, typing, rect, key, semi, true);
    }

    // Octave and Velocity.
    let row3 = piano_y + KEY_H + 18.0;
    let gold = Color32::from_rgb(0xcf, 0x9a, 0x0a);
    let orange = Color32::from_rgb(0xd1, 0x5a, 0x0a);
    label(
        ui,
        Pos2::new(origin.x + PAD, row3 + 20.0),
        format!(
            "{}: {}",
            crate::i18n::tr("Octave"),
            octave_name(typing.octave())
        ),
    );
    let mut x = origin.x + 96.0 + PAD;
    for (key, caption, action) in [
        (Key::Z, "-", Action::OctaveDown),
        (Key::X, "+", Action::OctaveUp),
    ] {
        let lit = typing.is_down(action);
        small_key(
            ui,
            typing,
            Rect::from_min_size(Pos2::new(x, row3), small),
            key,
            caption,
            gold,
            action,
            lit,
        );
        x += small.x + 2.0;
    }
    x += 14.0;
    for (key, caption, action) in [
        (Key::C, "-", Action::VelocityDown),
        (Key::V, "+", Action::VelocityUp),
    ] {
        let lit = typing.is_down(action);
        small_key(
            ui,
            typing,
            Rect::from_min_size(Pos2::new(x, row3), small),
            key,
            caption,
            orange,
            action,
            lit,
        );
        x += small.x + 2.0;
    }
    label(
        ui,
        Pos2::new(x + 14.0, row3 + 20.0),
        format!("{}: {}", crate::i18n::tr("Velocity"), typing.velocity()),
    );
}

/// One piano key: its letter at the bottom; it lights while played, by key or mouse.
fn piano_key(ui: &mut Ui, typing: &mut MusicalTyping, rect: Rect, key: Key, semi: u8, black: bool) {
    let action = Action::Note(semi);
    let resp = ui.interact(
        rect,
        ui.scope_id().with(("mt_key", key.name())),
        Sense::click_and_drag(),
    );
    mouse(typing, &resp, action);
    let lit = typing.is_down(action);
    let g = ui.painter_at(rect.expand(1.0));
    g.rect_filled(
        rect,
        3.0,
        if lit {
            LIT
        } else if black {
            BLACK
        } else {
            WHITE
        },
    );
    g.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, Color32::from_gray(0x55)),
        StrokeKind::Inside,
    );
    g.text(
        rect.center_bottom() + egui::vec2(0.0, -14.0),
        Align2::CENTER_CENTER,
        key_label(key),
        FontId::proportional(14.0),
        if black || lit {
            Color32::WHITE
        } else {
            Color32::from_gray(0x33)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typing() -> MusicalTyping {
        let mut t = MusicalTyping::new();
        t.open = true;
        t
    }

    fn on(pitch: u8, vel: u8) -> LiveNote {
        LiveNote::On { pitch, vel }
    }

    #[test]
    fn the_home_row_plays_the_white_keys_and_the_row_above_the_black_ones() {
        let semis: Vec<u8> = [
            Key::A,
            Key::S,
            Key::D,
            Key::F,
            Key::G,
            Key::H,
            Key::J,
            Key::K,
            Key::L,
            Key::Semicolon,
            Key::Quote,
        ]
        .into_iter()
        .filter_map(action_of)
        .map(|a| if let Action::Note(s) = a { s } else { 255 })
        .collect();
        // C D E F G A B C D E F: the white keys.
        assert_eq!(semis, vec![0, 2, 4, 5, 7, 9, 11, 12, 14, 16, 17]);
        let blacks: Vec<u8> = [Key::W, Key::E, Key::T, Key::Y, Key::U, Key::O, Key::P]
            .into_iter()
            .filter_map(action_of)
            .map(|a| if let Action::Note(s) = a { s } else { 255 })
            .collect();
        assert_eq!(blacks, vec![1, 3, 6, 8, 10, 13, 15]);
        // Every note key is a different semitone and nothing else is.
        let mut all: Vec<u8> = NOTE_KEYS.iter().map(|(_, s)| *s).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 18);
        assert_eq!(action_of(Key::Q), None);
        assert_eq!(action_of(Key::Space), None, "Space stays the transport's");
        assert_eq!(action_of(Key::Z), Some(Action::OctaveDown));
        assert_eq!(action_of(Key::Tab), Some(Action::Sustain));
    }

    #[test]
    fn a_key_plays_a_note_at_the_octave_and_velocity_and_ends_it_when_it_comes_up() {
        let mut t = typing();
        t.press(Source::Key(Key::A), Action::Note(0));
        // Octave 3 is middle C (60); the default velocity is 93.
        assert_eq!(t.take(), vec![on(60, 93)]);
        t.press(Source::Key(Key::J), Action::Note(11));
        assert_eq!(t.take(), vec![on(71, 93)]);
        t.release(Source::Key(Key::A));
        assert_eq!(t.take(), vec![LiveNote::Off { pitch: 60 }]);
        // A key held down does not start again, and one that was never down ends nothing.
        t.press(Source::Key(Key::J), Action::Note(11));
        t.release(Source::Key(Key::Q));
        assert!(t.take().is_empty());
    }

    #[test]
    fn the_octave_keys_move_the_keyboard_and_a_held_note_ends_on_the_note_it_started() {
        let mut t = typing();
        t.press(Source::Key(Key::A), Action::Note(0));
        t.take();
        t.press(Source::Key(Key::X), Action::OctaveUp);
        t.release(Source::Key(Key::X));
        assert_eq!(t.octave(), 4);
        t.release(Source::Key(Key::A));
        assert_eq!(
            t.take(),
            vec![LiveNote::Off { pitch: 60 }],
            "the note that started is the one that ends"
        );
        t.press(Source::Key(Key::A), Action::Note(0));
        assert_eq!(t.take(), vec![on(72, 93)]);
        for _ in 0..20 {
            t.press(Source::Key(Key::X), Action::OctaveUp);
            t.release(Source::Key(Key::X));
        }
        assert_eq!(t.octave(), MAX_OCTAVE);
        for _ in 0..20 {
            t.press(Source::Key(Key::Z), Action::OctaveDown);
            t.release(Source::Key(Key::Z));
        }
        assert_eq!(t.octave(), MIN_OCTAVE);
        // At the top a key past note 127 plays nothing; at the bottom note 0 is the first.
        t.release(Source::Key(Key::A));
        t.take();
        t.press(Source::Key(Key::A), Action::Note(0));
        assert_eq!(t.take(), vec![on(0, 93)]);
        for _ in 0..20 {
            t.press(Source::Key(Key::X), Action::OctaveUp);
            t.release(Source::Key(Key::X));
        }
        t.take();
        t.press(Source::Key(Key::Quote), Action::Note(17));
        assert_eq!(
            t.take(),
            vec![on(125, 93)],
            "C7 and 17 semitones is still note 125"
        );
        assert_eq!(octave_name(3), "C3");
        assert_eq!(octave_name(-2), "C-2");
    }

    #[test]
    fn the_velocity_keys_step_within_one_to_127() {
        let mut t = typing();
        for _ in 0..30 {
            t.press(Source::Key(Key::V), Action::VelocityUp);
            t.release(Source::Key(Key::V));
        }
        assert_eq!(t.velocity(), 127);
        for _ in 0..30 {
            t.press(Source::Key(Key::C), Action::VelocityDown);
            t.release(Source::Key(Key::C));
        }
        assert_eq!(t.velocity(), 1);
        t.press(Source::Key(Key::V), Action::VelocityUp);
        assert_eq!(t.velocity(), 9);
        t.release(Source::Key(Key::V));
        t.press(Source::Key(Key::A), Action::Note(0));
        assert_eq!(t.take(), vec![on(60, 9)]);
    }

    #[test]
    fn sustain_holds_released_notes_until_it_is_let_go_and_a_note_struck_again_starts_afresh() {
        let mut t = typing();
        t.press(Source::Key(Key::Tab), Action::Sustain);
        assert!(t.sustaining());
        t.press(Source::Key(Key::A), Action::Note(0));
        t.press(Source::Key(Key::S), Action::Note(2));
        t.release(Source::Key(Key::A));
        t.release(Source::Key(Key::S));
        assert_eq!(
            t.take(),
            vec![on(60, 93), on(62, 93)],
            "no note ended: the pedal is down"
        );
        // The held note is struck again: it ends and starts.
        t.press(Source::Key(Key::A), Action::Note(0));
        assert_eq!(t.take(), vec![LiveNote::Off { pitch: 60 }, on(60, 93)]);
        t.release(Source::Key(Key::A));
        assert!(t.take().is_empty());
        t.release(Source::Key(Key::Tab));
        let mut ended: Vec<u8> = t
            .take()
            .into_iter()
            .filter_map(|n| {
                if let LiveNote::Off { pitch } = n {
                    Some(pitch)
                } else {
                    None
                }
            })
            .collect();
        ended.sort_unstable();
        assert_eq!(ended, vec![60, 62]);
        assert!(!t.sustaining());
        // A note held when the pedal comes up is not cut.
        t.press(Source::Key(Key::Tab), Action::Sustain);
        t.press(Source::Key(Key::D), Action::Note(4));
        t.take();
        t.release(Source::Key(Key::Tab));
        assert!(t.take().is_empty(), "the key is still down");
        t.release(Source::Key(Key::D));
        assert_eq!(t.take(), vec![LiveNote::Off { pitch: 64 }]);
    }

    #[test]
    fn pitch_bend_springs_back_and_both_keys_are_the_centre_and_modulation_sets_its_steps() {
        let mut t = typing();
        t.press(Source::Key(Key::Num2), Action::BendUp);
        assert_eq!(t.take(), vec![LiveNote::Bend { val: 16383 }]);
        t.press(Source::Key(Key::Num1), Action::BendDown);
        assert_eq!(t.take(), vec![LiveNote::Bend { val: 8192 }]);
        t.release(Source::Key(Key::Num2));
        assert_eq!(t.take(), vec![LiveNote::Bend { val: 1 }]);
        t.release(Source::Key(Key::Num1));
        assert_eq!(t.take(), vec![LiveNote::Bend { val: 8192 }]);
        assert_eq!(t.bend(), 8192);
        let mut got = Vec::new();
        for (key, step) in [(Key::Num4, 1), (Key::Num8, 5), (Key::Num3, 0)] {
            t.press(Source::Key(key), Action::Modulation(step));
            t.release(Source::Key(key));
            got.extend(t.take());
        }
        assert_eq!(
            got,
            vec![
                LiveNote::Modulation { val: 25 },
                LiveNote::Modulation { val: 127 },
                LiveNote::Modulation { val: 0 }
            ]
        );
    }

    #[test]
    fn the_mouse_plays_the_same_actions_and_key_and_mouse_on_one_note_keep_it_sounding() {
        let mut t = typing();
        t.press(Source::Mouse(Action::Note(0)), Action::Note(0));
        t.press(Source::Key(Key::A), Action::Note(0));
        assert_eq!(t.take(), vec![on(60, 93), on(60, 93)]);
        t.release(Source::Mouse(Action::Note(0)));
        assert!(t.take().is_empty(), "the key still holds it");
        t.release(Source::Key(Key::A));
        assert_eq!(t.take(), vec![LiveNote::Off { pitch: 60 }]);
    }

    #[test]
    fn releasing_everything_ends_every_note_the_bend_and_the_pedal() {
        let mut t = typing();
        t.press(Source::Key(Key::Tab), Action::Sustain);
        t.press(Source::Key(Key::A), Action::Note(0));
        t.press(Source::Key(Key::S), Action::Note(2));
        t.release(Source::Key(Key::A));
        t.press(Source::Key(Key::Num2), Action::BendUp);
        t.take();
        t.release_all();
        let out = t.take();
        assert!(
            out.contains(&LiveNote::Off { pitch: 60 })
                && out.contains(&LiveNote::Off { pitch: 62 }),
            "{out:?}"
        );
        assert!(out.contains(&LiveNote::Bend { val: 8192 }));
        assert!(!t.sustaining());
        assert_eq!(t.bend(), 8192);
        assert!(!t.is_down(Action::Note(2)));
    }

    /// A frame of events through a real egui context.
    fn key_event(key: egui::Key, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn keys_from_egui_play_while_open_and_nothing_is_taken_when_closed_or_with_ctrl() {
        let mut h = crate::ui_test::Harness::new(400.0, 300.0);
        let mut t = MusicalTyping::new();
        // Closed: a key does nothing.
        h.frame(
            vec![key_event(egui::Key::A, true, egui::Modifiers::NONE)],
            |ui| read_keys(&mut t, ui.ctx()),
        );
        assert!(t.take().is_empty());
        h.frame(
            vec![key_event(egui::Key::A, false, egui::Modifiers::NONE)],
            |ui| read_keys(&mut t, ui.ctx()),
        );
        t.open = true;
        h.frame(
            vec![key_event(egui::Key::A, true, egui::Modifiers::NONE)],
            |ui| read_keys(&mut t, ui.ctx()),
        );
        assert_eq!(t.take(), vec![on(60, 93)]);
        h.frame(
            vec![key_event(egui::Key::A, false, egui::Modifiers::NONE)],
            |ui| read_keys(&mut t, ui.ctx()),
        );
        assert_eq!(t.take(), vec![LiveNote::Off { pitch: 60 }]);
        // Ctrl+A is the app's own command, not a note.
        h.frame(
            vec![key_event(egui::Key::S, true, egui::Modifiers::CTRL)],
            |ui| read_keys(&mut t, ui.ctx()),
        );
        assert!(t.take().is_empty());
        // The window closes with a key down: it is let go.
        h.frame(
            vec![key_event(egui::Key::D, true, egui::Modifiers::NONE)],
            |ui| read_keys(&mut t, ui.ctx()),
        );
        t.take();
        t.open = false;
        h.frame(vec![], |ui| read_keys(&mut t, ui.ctx()));
        assert_eq!(t.take(), vec![LiveNote::Off { pitch: 64 }]);
    }

    #[test]
    fn the_window_draws_with_and_without_an_instrument_and_looking_plays_nothing() {
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        let mut t = typing();
        for name in [Some("Inst 1"), None] {
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut t, name));
            }
        }
        assert!(t.open, "it stays open");
        assert!(t.take().is_empty());
        t.open = false;
        h.frame(vec![], |ui| show(ui.ctx(), &mut t, Some("Inst 1")));
    }

    #[test]
    fn a_drum_kit_moves_the_keyboard_to_its_pads_once() {
        let mut t = MusicalTyping::new();
        assert_eq!(t.octave(), 3);
        t.follow_track(Some(0), false);
        assert_eq!(t.octave(), 3, "a synth keeps C3");
        t.follow_track(Some(1), true);
        assert_eq!(t.octave(), 1, "a drum kit plays from C1");
        t.press(Source::Key(Key::X), Action::OctaveUp);
        t.follow_track(Some(1), true);
        assert_eq!(t.octave(), 2, "the user's choice is kept on the same track");
    }
}
