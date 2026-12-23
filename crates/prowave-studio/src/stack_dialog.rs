//! Track > Create Track Stack…: Logic's dialog that asks which kind of track stack to make, from
//! the tracks selected in the Tracks area. A Folder Stack is a folder track that holds the
//! tracks, opened and closed with its arrow; a Summing Stack is a sub-mix: an Aux strip that the
//! tracks send their output to. The dialog has a Details panel that describes the choice.

/// The kind of stack the dialog creates.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StackChoice {
    /// A folder track with the tracks inside it: the default.
    #[default]
    Folder,
    /// An Aux strip (a sub-mix) that the tracks inside it send their output to.
    Summing,
}

/// The Create Track Stack dialog: whether it is showing, the choice (kept for the next time, as
/// Logic keeps the last one) and whether the Details panel is folded away.
#[derive(Default)]
pub struct StackDialog {
    pub open: bool,
    pub choice: StackChoice,
    pub details_closed: bool,
}

impl StackDialog {
    /// Track > Create Track Stack… opens the dialog.
    pub fn open(&mut self) {
        self.open = true;
    }
}
