//! Window > Chartroom (Ctrl/Cmd+Shift+P): type a few letters of what you want to do and run it.
//!
//! The chartroom lists every command of the menu bar that can be chosen right now (greyed-out
//! entries are left out), best match first, with the menu it lives in and its shortcut. The
//! letters only have to appear in order (`shmx` finds Show Mixer); matches at the start of a
//! word and runs of letters score higher. Up and Down choose, Enter runs, Escape (or a click
//! outside) closes. Running goes through the same `menus::apply` as the menu bar, so a command
//! does exactly what its menu entry does.

#[derive(Default)]
pub struct Chartroom {
    pub open: bool,
    pub query: String,
    /// The chosen row.
    pub at: usize,
    /// The window was just opened: the text field takes the keyboard.
    pub fresh: bool,
}

/// Window > Chartroom.
pub fn toggle(c: &mut Chartroom) {
    c.open = !c.open;
    if c.open {
        c.query.clear();
        c.at = 0;
        c.fresh = true;
    }
}

impl Chartroom {
    /// For pictures (`PROWAVE_SHOT_SCENE=chartroom`): the window with `text` already typed.
    pub fn type_for_picture(&mut self, text: &str) {
        self.query = text.to_string();
    }
}
