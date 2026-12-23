//! egui's key events as the plain key presses of [`prowave_studio::keys::dispatch`].
use super::{Key, Press, Presses};
use crate::egui_edge::{own_key, own_modifiers};
use crate::model::Project;
use crate::UiState;
use egui::{Context, Event};
use prowave_studio::keys::dispatch::{self as studio, Dispatched};

/// The key a press event carries.
fn press_of(e: &Event, held: egui::Modifiers) -> Option<Press> {
    let held = own_modifiers(held);
    match e {
        Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } => Some(Press {
            key: own_key(*key)?,
            modifiers: own_modifiers(*modifiers),
            repeat: *repeat,
        }),
        Event::Copy => Some(Press::clipboard(Key::C, held)),
        Event::Cut => Some(Press::clipboard(Key::X, held)),
        Event::Paste(_) => Some(Press::clipboard(Key::V, held)),
        _ => None,
    }
}

/// This frame's key presses, each with where it is among the input's events. `in_text` says
/// whether a text field had the keyboard before the panels ran (Return leaves a field in the
/// same frame).
fn presses(ctx: &Context, in_text: bool) -> (Vec<usize>, Presses) {
    let (at, pressed) = ctx.input(|i| {
        i.events
            .iter()
            .enumerate()
            .filter_map(|(n, e)| Some((n, press_of(e, i.modifiers)?)))
            .unzip()
    });
    let keys = Presses {
        pressed,
        in_text: in_text || ctx.egui_wants_keyboard_input(),
        modal_open: ctx.memory(|m| m.top_modal_layer().is_some()),
    };
    (at, keys)
}

fn ran_id() -> egui::Id {
    egui::Id::unique("key-command-ran")
}

/// Whether a key command ran since the last time this was asked: Undo records what it did.
pub fn ran(ctx: &Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(ran_id()))
        .unwrap_or(false)
}

fn note_ran(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(ran_id(), true));
}

/// Takes what the commands used out of the input, and does what only egui can: `at` is where
/// the presses were among the events.
fn finish(ctx: &Context, at: &[usize], done: &Dispatched) {
    if done.taken.is_empty() {
        return;
    }
    note_ran(ctx);
    let gone: Vec<usize> = done
        .taken
        .iter()
        .filter_map(|&n| at.get(n).copied())
        .collect();
    ctx.input_mut(|i| {
        let mut n = 0;
        i.events.retain(|_| {
            n += 1;
            !gone.contains(&(n - 1))
        });
    });
    // Paste only reaches the app when the system clipboard holds something.
    if done.claim_clipboard {
        ctx.copy_text("Pro Wave".into());
    }
}

/// Takes this frame's key commands out of the input and runs them. Called after the panels, so
/// that an editor under the pointer takes its keys first; see [`presses`] for `in_text`.
pub fn dispatch(ctx: &Context, p: &mut Project, s: &mut UiState, in_text: bool) {
    let (at, keys) = presses(ctx, in_text);
    let done = studio::dispatch(p, s, &keys);
    finish(ctx, &at, &done);
}

/// For the editor under the pointer: whether a key of command `id` was pressed, taking it out
/// of the input.
pub fn take(ui: &egui::Ui, id: &str) -> bool {
    let Some(is_key) = studio::key_test(id) else {
        return false;
    };
    let taken = ui.input_mut(|i| {
        let before = i.events.len();
        let held = i.modifiers;
        i.events.retain(|e| !press_of(e, held).is_some_and(&is_key));
        before != i.events.len()
    });
    if taken {
        note_ran(ui.ctx());
    }
    taken
}

/// While a command of the Key Commands window waits for its key: takes the keys of this frame
/// before anything else sees them. Called before the panels.
pub fn capture(ctx: &Context, s: &mut UiState) {
    if !s.key_commands.is_capturing() {
        return;
    }
    let pressed: Vec<Press> = ctx.input_mut(|i| {
        let held = i.modifiers;
        let pressed = i.events.iter().filter_map(|e| press_of(e, held)).collect();
        i.events.retain(|e| {
            !matches!(e, Event::Text(_) | Event::Key { .. }) && press_of(e, held).is_none()
        });
        pressed
    });
    s.key_commands.capture(&pressed);
}
