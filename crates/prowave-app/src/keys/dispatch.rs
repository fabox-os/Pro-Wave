//! Running the key commands of one frame.
use super::command::{self, commands, Action, Command, Scope};
use super::{focus, keymap, Key, Modifiers, Shortcut};
use crate::egui_edge::{own_key, own_modifiers};
use crate::model::Project;
use crate::UiState;
use egui::{Context, Event};

/// The key a press event carries. Command-C, X and V arrive as clipboard events, which carry
/// no modifiers: `held` are those down now.
pub(super) fn key_of(e: &Event, held: egui::Modifiers) -> Option<(Key, Modifiers, bool)> {
    let held = own_modifiers(held);
    match e {
        Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } => Some((own_key(*key)?, own_modifiers(*modifiers), *repeat)),
        Event::Copy => Some((Key::C, with_command(held), false)),
        Event::Cut => Some((Key::X, with_command(held), false)),
        Event::Paste(_) => Some((Key::V, with_command(held), false)),
        _ => None,
    }
}

/// Command with whatever else is held. A clipboard event sent without Command (the Copy and
/// Paste keys of a keyboard) is Command alone.
fn with_command(held: Modifiers) -> Modifiers {
    if !held.command {
        return Modifiers::COMMAND;
    }
    Modifiers {
        ctrl: held.ctrl && held.mac_cmd,
        mac_cmd: held.mac_cmd,
        alt: held.alt,
        shift: held.shift,
        command: true,
    }
}

/// Whether the Project Chooser or a dialog is up.
fn dialog_open(ctx: &Context, s: &UiState) -> bool {
    s.chooser.is_some()
        || s.track_dialog.is_some()
        || s.settings_tab.is_some()
        || ctx.memory(|m| m.top_modal_layer().is_some())
}

/// What keeps commands from running in this frame.
struct Frame {
    in_text: bool,
    in_dialog: bool,
}

/// The command a key press runs, if one can run now.
fn command_for(
    p: &Project,
    s: &UiState,
    frame: &Frame,
    (key, modifiers, repeat): (Key, Modifiers, bool),
) -> Option<&'static Command> {
    let focus = focus::scope(p, s);
    let allowed = |c: &Command, k: &Shortcut| {
        (!frame.in_text || c.in_text)
            && (!frame.in_dialog || c.in_dialogs)
            && (!repeat || c.repeats)
            // With Musical Typing open the letter keys are notes.
            && !(s.typing.open && keymap::is_typing_key(k))
            && match c.scope {
                Scope::Tracks => !s.piano_focus,
                Scope::Global => true,
                // The Piano Roll takes its own keys as it is drawn.
                own => !matches!(c.action, Action::Editor) && focus == Some(own),
            }
    };
    let mut found: Vec<&'static Command> = keymap::with(|m| {
        commands()
            .iter()
            .filter(|c| {
                m.keys(c)
                    .iter()
                    .any(|k| keymap::matches(k, key, modifiers) && allowed(c, k))
            })
            .collect()
    });
    // The focused editor's commands come first, then the Tracks area's, then the rest.
    found.sort_by_key(|c| match c.scope {
        Scope::Global => 2,
        Scope::Tracks => 1,
        _ => 0,
    });
    found
        .into_iter()
        .find(|c| !matches!(c.action, Action::Menu) || crate::menus::enabled(c.id, p, s))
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

/// Runs command `c`.
fn run(ctx: &Context, c: &Command, p: &mut Project, s: &mut UiState) {
    note_ran(ctx);
    match c.action {
        Action::Menu => {
            crate::menus::apply(c.id, p, s);
            // Paste only reaches the app when the system clipboard holds something.
            if matches!(c.id, "Copy" | "Cut") {
                ctx.copy_text("Pro Wave".into());
            }
        }
        Action::Run(f) => f(p, s),
        Action::Arg(f, n) => f(p, s, n),
        Action::Editor => {}
    }
}

/// Takes this frame's key commands out of the input and runs them. Called after the panels, so
/// that an editor under the pointer takes its keys first; `in_text` says whether a text field
/// had the keyboard before the panels ran (Return leaves a field in the same frame).
pub fn dispatch(ctx: &Context, p: &mut Project, s: &mut UiState, in_text: bool) {
    if s.key_commands.is_learning() {
        return;
    }
    let (pressed, held) = ctx.input(|i| {
        let pressed: Vec<Event> = i
            .events
            .iter()
            .filter(|e| key_of(e, i.modifiers).is_some())
            .cloned()
            .collect();
        (pressed, i.modifiers)
    });
    for event in pressed {
        let Some(press) = key_of(&event, held) else {
            continue;
        };
        let frame = Frame {
            in_text: in_text || ctx.egui_wants_keyboard_input(),
            in_dialog: dialog_open(ctx, s),
        };
        let Some(command) = command_for(p, s, &frame, press) else {
            continue;
        };
        ctx.input_mut(|i| {
            if let Some(at) = i.events.iter().position(|e| *e == event) {
                i.events.remove(at);
            }
        });
        run(ctx, command, p, s);
    }
}

/// For the editor under the pointer: whether a key of command `id` was pressed, taking it out
/// of the input.
pub fn take(ui: &egui::Ui, id: &str) -> bool {
    let Some(c) = command::find(id) else {
        return false;
    };
    let keys = keymap::with(|m| m.keys(c));
    let taken = ui.input_mut(|i| {
        let before = i.events.len();
        let held = i.modifiers;
        i.events.retain(|e| {
            !key_of(e, held).is_some_and(|(key, modifiers, repeat)| {
                (!repeat || c.repeats) && keys.iter().any(|s| keymap::matches(s, key, modifiers))
            })
        });
        before != i.events.len()
    });
    if taken {
        note_ran(ui.ctx());
    }
    taken
}
