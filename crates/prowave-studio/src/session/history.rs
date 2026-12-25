//! Records finished edits for Undo, and runs Undo / Redo.
use super::Session;
use crate::undo::UndoCmd;
use crate::waker::Waker;

/// The history also looks for an edit this often, in ticks, for what no gesture announced
/// (menus in the macOS menu bar send no input events): about half a second of frames.
pub const QUIET_TICKS: u32 = 30;

impl Session {
    /// A gesture ended: a button or finger was let go, a key went down, text arrived. The edit
    /// it made is recorded by the next [`Session::record_edits`].
    pub fn end_gesture(&mut self) {
        self.gesture_ended = true;
    }

    /// The last stage of a tick. An edit is looked for when a gesture ends and every
    /// [`QUIET_TICKS`] ticks, never while the pointer is down. The Undo command picked in this
    /// tick runs after it.
    pub fn record_edits(&mut self, pointer_down: bool, waker: &Waker) {
        self.ticks_since_record += 1;
        let gesture_ended = std::mem::take(&mut self.gesture_ended);
        let undo_cmd = self.ui.undo_cmd.take();
        // A recording is one edit: it is recorded when it ends, not on every tick.
        let recording = self.ui.rec.active() || self.ui.audio_rec.active();
        if !pointer_down
            && !recording
            && (gesture_ended || undo_cmd.is_some() || self.ticks_since_record >= QUIET_TICKS)
        {
            self.ticks_since_record = 0;
            self.history.record(self.project.follow());
        }
        let changed = match undo_cmd {
            Some(UndoCmd::Undo) => self.history.undo(&mut self.project),
            Some(UndoCmd::Redo) => self.history.redo(&mut self.project),
            Some(UndoCmd::Clear) => {
                self.history.clear(&self.project);
                false
            }
            None => false,
        };
        if changed {
            // Track and region numbers may point elsewhere now.
            self.ui.tracks.clear_selection();
            self.ui.piano.selected.clear();
            waker.wake();
        }
        self.ui.can_undo = self.history.can_undo();
        self.ui.can_redo = self.history.can_redo();
    }
}
