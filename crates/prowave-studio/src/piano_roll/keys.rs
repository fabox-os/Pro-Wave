//! The keys the editor takes itself while it has the keyboard, before the key commands. Their
//! keys are in Key Commands.
use crate::keys::dispatch::{key_test, Press};
use crate::keys::Key;
use crate::note_select::NoteCommand;

use super::Tool;

/// What a key of the editor does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditorKey {
    /// Delete, Select All, Cut, Copy and Paste.
    Note(NoteCommand),
    Quantize,
    Tool(Tool),
    /// Transpose the selected notes by this many semitones.
    Transpose(i32),
    /// Move the selected notes by this many Snap steps.
    Nudge(i32),
}

/// The editor's key commands, in the order a key is tried against them.
pub const EDITOR_KEYS: [(&str, EditorKey); 13] = [
    ("piano.delete", EditorKey::Note(NoteCommand::Delete)),
    ("piano.select_all", EditorKey::Note(NoteCommand::SelectAll)),
    ("piano.quantize", EditorKey::Quantize),
    ("piano.pencil", EditorKey::Tool(Tool::Pencil)),
    ("piano.pointer", EditorKey::Tool(Tool::Pointer)),
    ("piano.brush", EditorKey::Tool(Tool::Brush)),
    ("piano.velocity", EditorKey::Tool(Tool::Velocity)),
    ("piano.up", EditorKey::Transpose(1)),
    ("piano.down", EditorKey::Transpose(-1)),
    ("piano.octave_up", EditorKey::Transpose(12)),
    ("piano.octave_down", EditorKey::Transpose(-12)),
    ("piano.right", EditorKey::Nudge(1)),
    ("piano.left", EditorKey::Nudge(-1)),
];

/// What the editor does with a press. Command with C, X or V is Copy, Cut or Paste where the
/// toolkit reports them as keys.
pub fn editor_key(press: Press) -> Option<EditorKey> {
    let named = EDITOR_KEYS
        .iter()
        .find(|(id, _)| key_test(id).is_some_and(|is| is(press)));
    if let Some(&(_, key)) = named {
        return Some(key);
    }
    let m = press.modifiers;
    let command = match press.key {
        Key::C => NoteCommand::Copy,
        Key::X => NoteCommand::Cut,
        Key::V => NoteCommand::Paste,
        _ => return None,
    };
    (m.command && !m.shift && !m.alt).then_some(EditorKey::Note(command))
}
