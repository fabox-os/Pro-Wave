//! Logic's screensets: the window layouts kept under numbers 1 to 99, saved with the project.
use std::collections::{BTreeMap, BTreeSet};

/// The last screenset number.
pub const MAX_SCREENSET: u8 = 99;

/// Which windows and panes are open, as bits and a code for the bottom pane (see
/// `keys::cmds::screensets` for what they mean).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Layout {
    pub open: u32,
    pub bottom: u8,
}

/// The screensets and which one is on show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screensets {
    /// As last recalled from or saved to each number.
    pub slots: BTreeMap<u8, Layout>,
    pub current: u8,
    /// A locked screenset keeps its layout however the windows are moved.
    pub locked: BTreeSet<u8>,
}

impl Default for Screensets {
    fn default() -> Self {
        Self {
            slots: BTreeMap::new(),
            current: 1,
            locked: BTreeSet::new(),
        }
    }
}

impl Screensets {
    /// Keeps the numbers a damaged file may hold inside the range.
    pub fn repair(&mut self) {
        let in_range = |n: &u8| (1..=MAX_SCREENSET).contains(n);
        self.slots.retain(|n, _| in_range(n));
        self.locked.retain(in_range);
        if !in_range(&self.current) {
            self.current = 1;
        }
    }
}
