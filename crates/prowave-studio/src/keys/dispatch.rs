//! Which command each key press runs, and running it. The interface turns its own events into
//! [`Press`]es and keeps the ones a command took from everything else.
use super::command::{self, commands, Action, Command, Scope};
use super::{focus, keymap, Key, Modifiers, Shortcut};
use crate::model::Project;
use crate::ViewState;

/// A key that went down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Press {
    pub key: Key,
    /// As the system reports them: [`keymap::pressed`] puts them in one form.
    pub modifiers: Modifiers,
    /// The key was held long enough to repeat.
    pub repeat: bool,
}

impl Press {
    /// A first press of `key`.
    pub fn new(key: Key, modifiers: Modifiers) -> Self {
        Self {
            key,
            modifiers,
            repeat: false,
        }
    }

    /// Command-C, X and V when the toolkit reports them as clipboard events, which carry no
    /// modifiers: `held` are those down now. Command comes with whatever else is held; an event
    /// sent without it (the Copy and Paste keys of a keyboard) is Command alone.
    pub fn clipboard(key: Key, held: Modifiers) -> Self {
        let modifiers = if held.command {
            Modifiers {
                ctrl: held.ctrl && held.mac_cmd,
                mac_cmd: held.mac_cmd,
                alt: held.alt,
                shift: held.shift,
                command: true,
            }
        } else {
            Modifiers::COMMAND
        };
        Self::new(key, modifiers)
    }
}

/// The key presses offered to the commands at once, and where the keyboard is.
#[derive(Clone, Default, Debug)]
pub struct Presses {
    pub pressed: Vec<Press>,
    /// A text field has the keyboard, or had it when the keys were pressed.
    pub in_text: bool,
    /// The interface has a modal dialog up.
    pub modal_open: bool,
}

/// What the commands did with the presses.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Dispatched {
    /// Which of [`Presses::pressed`] ran a command: nothing else must see those.
    pub taken: Vec<usize>,
    /// Copy or Cut ran. The interface must put something on the system clipboard, or the
    /// system never reports a Paste.
    pub claim_clipboard: bool,
}

/// Whether the Project Chooser or a dialog is up.
fn dialog_open(s: &ViewState, modal_open: bool) -> bool {
    s.chooser.is_some() || s.track_dialog.is_some() || s.settings_tab.is_some() || modal_open
}

/// What keeps commands from running.
struct Keyboard {
    in_text: bool,
    in_dialog: bool,
}

/// The command a key press runs, if one can run now.
fn command_for(
    p: &Project,
    s: &ViewState,
    keyboard: &Keyboard,
    press: Press,
) -> Option<&'static Command> {
    let focus = focus::scope(p, s);
    let allowed = |c: &Command, k: &Shortcut| {
        (!keyboard.in_text || c.in_text)
            && (!keyboard.in_dialog || c.in_dialogs)
            && (!press.repeat || c.repeats)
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
                    .any(|k| keymap::matches(k, press.key, press.modifiers) && allowed(c, k))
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

/// Runs command `c`.
fn run(c: &Command, p: &mut Project, s: &mut ViewState) {
    match c.action {
        Action::Menu => crate::menus::apply(c.id, p, s),
        Action::Run(f) => f(p, s),
        Action::Arg(f, n) => f(p, s, n),
        Action::Editor => {}
    }
}

/// Runs the commands of the key presses, in the order the keys went down. Nothing runs while
/// the Key Commands window waits for a key.
pub fn dispatch(p: &mut Project, s: &mut ViewState, keys: &Presses) -> Dispatched {
    let mut done = Dispatched::default();
    if s.key_commands.is_learning() {
        return done;
    }
    for (at, &press) in keys.pressed.iter().enumerate() {
        // A command before this key may have opened or closed a dialog.
        let keyboard = Keyboard {
            in_text: keys.in_text,
            in_dialog: dialog_open(s, keys.modal_open),
        };
        let Some(command) = command_for(p, s, &keyboard, press) else {
            continue;
        };
        done.taken.push(at);
        done.claim_clipboard |=
            matches!(command.action, Action::Menu) && matches!(command.id, "Copy" | "Cut");
        run(command, p, s);
    }
    done
}

/// For the editor under the pointer, which takes its keys itself: whether a press is a key of
/// command `id`. `None` when there is no such command.
pub fn key_test(id: &str) -> Option<impl Fn(Press) -> bool> {
    let c = command::find(id)?;
    let keys = keymap::with(|m| m.keys(c));
    let repeats = c.repeats;
    Some(move |press: Press| {
        (!press.repeat || repeats)
            && keys
                .iter()
                .any(|k| keymap::matches(k, press.key, press.modifiers))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(pressed: &[Press]) -> Presses {
        Presses {
            pressed: pressed.to_vec(),
            ..Presses::default()
        }
    }

    fn song() -> (Project, ViewState) {
        (Project::demo(), ViewState::new())
    }

    #[test]
    fn only_the_presses_that_ran_a_command_are_taken() {
        let (mut p, mut s) = song();
        let unused = Press::new(Key::F35, Modifiers::NONE);
        let space = Press::new(Key::Space, Modifiers::NONE);
        let done = dispatch(&mut p, &mut s, &keys(&[unused, space]));
        assert!(p.playing);
        assert_eq!(done.taken, [1]);
        assert!(!done.claim_clipboard);
    }

    #[test]
    fn a_text_field_a_dialog_and_a_learning_window_keep_their_keys() {
        let (mut p, mut s) = song();
        let space = Press::new(Key::Space, Modifiers::NONE);
        let in_text = Presses {
            in_text: true,
            ..keys(&[space])
        };
        assert!(dispatch(&mut p, &mut s, &in_text).taken.is_empty());
        let modal = Presses {
            modal_open: true,
            ..keys(&[space])
        };
        assert!(dispatch(&mut p, &mut s, &modal).taken.is_empty());
        s.settings_tab = Some(crate::project_settings::SettingsTab::General);
        assert!(dispatch(&mut p, &mut s, &keys(&[space])).taken.is_empty());
        s.settings_tab = None;
        s.key_commands.open = true;
        s.key_commands.learn_next("Join");
        assert!(dispatch(&mut p, &mut s, &keys(&[space])).taken.is_empty());
        assert!(!p.playing);
    }

    #[test]
    fn a_held_key_repeats_only_the_commands_that_repeat() {
        let (mut p, mut s) = song();
        let held = |key, modifiers| Press {
            repeat: true,
            ..Press::new(key, modifiers)
        };
        let space = dispatch(&mut p, &mut s, &keys(&[held(Key::Space, Modifiers::NONE)]));
        assert!(space.taken.is_empty() && !p.playing);
        s.can_undo = true;
        let undo = dispatch(&mut p, &mut s, &keys(&[held(Key::Z, Modifiers::COMMAND)]));
        assert_eq!(undo.taken, [0]);
        assert_eq!(s.undo_cmd, Some(crate::undo::UndoCmd::Undo));
    }

    #[test]
    fn copying_claims_the_clipboard_and_a_clipboard_event_is_command_and_its_key() {
        let (mut p, mut s) = song();
        s.tracks.select_only(0, 0);
        let copy = Press::clipboard(Key::C, Modifiers::NONE);
        assert_eq!(copy.modifiers, Modifiers::COMMAND);
        let done = dispatch(&mut p, &mut s, &keys(&[copy]));
        assert!(done.claim_clipboard && !s.region_clip.is_empty());
        let held = Modifiers::SHIFT | Modifiers::COMMAND;
        assert_eq!(Press::clipboard(Key::V, held).modifiers, held);
    }

    #[test]
    fn an_editors_keys_are_tested_one_press_at_a_time() {
        let quantize = key_test("piano.quantize").expect("command");
        let default =
            keymap::with(|m| m.keys(command::find("piano.quantize").expect("command")))[0];
        assert!(quantize(Press::new(default.key, default.modifiers)));
        assert!(!quantize(Press::new(Key::F35, Modifiers::NONE)));
        assert!(key_test("no.such").is_none());
    }
}
