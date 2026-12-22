//! Running the key commands of one frame.
use super::command::{self, commands, Action, Command, Scope};
use super::keymap;
use crate::model::Project;
use crate::UiState;
use egui::{Context, Event, Key, KeyboardShortcut, Modifiers};

/// The key a press event carries. Command-C, X and V arrive as clipboard events.
pub(super) fn key_of(e: &Event) -> Option<(Key, Modifiers, bool)> {
    match e {
        Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } => Some((*key, *modifiers, *repeat)),
        Event::Copy => Some((Key::C, Modifiers::COMMAND, false)),
        Event::Cut => Some((Key::X, Modifiers::COMMAND, false)),
        Event::Paste(_) => Some((Key::V, Modifiers::COMMAND, false)),
        _ => None,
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
    let allowed = |c: &Command, k: &KeyboardShortcut| {
        (!frame.in_text || c.in_text)
            && (!frame.in_dialog || c.in_dialogs)
            && (!repeat || c.repeats)
            // With Musical Typing open the letter keys are notes.
            && !(s.typing.open && keymap::is_typing_key(k))
            && match c.scope {
                Scope::PianoRoll => false,
                Scope::Tracks => !s.piano_focus,
                Scope::Global => true,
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
    // The Tracks area's own commands come before those that run anywhere.
    found.sort_by_key(|c| c.scope != Scope::Tracks);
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
    let pressed: Vec<Event> = ctx.input(|i| {
        i.events
            .iter()
            .filter(|e| key_of(e).is_some())
            .cloned()
            .collect()
    });
    for event in pressed {
        let Some(press) = key_of(&event) else {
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
        i.events.retain(|e| {
            !key_of(e).is_some_and(|(key, modifiers, repeat)| {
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
