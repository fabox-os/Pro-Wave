//! The keys the editor takes itself while it has the keyboard, before the key commands.

use gpui::{Context, Window};
use prowave_studio::keys::dispatch::Press;
use prowave_studio::piano_roll::content::{self, Shown};
use prowave_studio::piano_roll::edit::{self, NoteActions};
use prowave_studio::piano_roll::keys::{editor_key, EditorKey};
use prowave_studio::piano_roll::piano_step;

use super::{on_surface, open, shown, Surface};
use crate::shell::Shell;

impl Shell {
    /// Offers `press` to the editor that has the keyboard. Returns whether it took it.
    pub(in crate::shell) fn piano_key(
        &mut self,
        press: Press,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let s = &self.session.ui;
        if !s.piano_focus {
            return false;
        }
        let surface = if s.editors.piano_focused {
            Surface::Window
        } else {
            Surface::Dock
        };
        if !open(s, surface) {
            return false;
        }
        let Shown::Notes(t, r) = shown(&self.session.project, s, surface) else {
            return false;
        };
        let Some(key) = editor_key(press) else {
            return false;
        };
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let info = content::Region::new(p, (t, r));
        on_surface(s, surface, |s| {
            let step = piano_step(
                s.tracks.snap,
                s.piano.beat_px,
                info.beats_per_bar,
                info.beat_unit,
            );
            let mut act = NoteActions::default();
            match key {
                EditorKey::Note(command) => act.command = Some(command),
                EditorKey::Quantize => act.quantize = true,
                EditorKey::Tool(tool) => s.piano.tool = tool,
                EditorKey::Transpose(by) => {
                    edit::nudge(&mut s.piano, &mut p.tracks[t].regions[r].notes, by, 0.0);
                }
                EditorKey::Nudge(by) => {
                    let beats = by as f32 * step;
                    edit::nudge(&mut s.piano, &mut p.tracks[t].regions[r].notes, 0, beats);
                }
            }
            if act != NoteActions::default() {
                edit::apply(p, s, (t, r), act, (info.position, info.len_beats));
            }
            edit::commit(p, &mut s.piano, false);
        });
        self.acted(window, cx);
        true
    }
}
