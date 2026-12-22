//! The parameter moves of one block, kept in frame order: a list of fixed size, so that the
//! audio thread fills and sorts it without allocating.

use crate::MAX_CHANGES;

/// A parameter's new position, at a frame of the block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Change {
    pub offset: u32,
    /// The parameter, by its place in [`crate::Instance::params`].
    pub index: u32,
    pub norm: f32,
}

/// The moves of the next block, ordered by frame; moves at one frame keep the order they were
/// made in.
pub(crate) struct Changes {
    list: [Change; MAX_CHANGES],
    len: usize,
}

impl Default for Changes {
    fn default() -> Self {
        Self {
            list: [Change::default(); MAX_CHANGES],
            len: 0,
        }
    }
}

impl Changes {
    pub(crate) fn is_full(&self) -> bool {
        self.len == MAX_CHANGES
    }

    /// Adds a move. A full list still takes the parameter's newest value, in place of the
    /// last move it holds for it, so that the parameter ends where it was sent.
    pub(crate) fn push(&mut self, change: Change) {
        if self.is_full() {
            let held = self.list.iter_mut().rev().find(|c| c.index == change.index);
            if let Some(held) = held {
                held.norm = change.norm;
            }
            return;
        }
        let at = self.list[..self.len]
            .iter()
            .rposition(|c| c.offset <= change.offset)
            .map_or(0, |i| i + 1);
        self.list.copy_within(at..self.len, at + 1);
        self.list[at] = change;
        self.len += 1;
    }

    /// Moves that missed their block happen at the start of the next one, in their order.
    pub(crate) fn flatten(&mut self) {
        for change in &mut self.list[..self.len] {
            change.offset = 0;
        }
    }

    /// The moves of a block of `frames` frames: one past its end happens at its last frame.
    pub(crate) fn block(&mut self, frames: usize) -> &[Change] {
        let last = frames.saturating_sub(1) as u32;
        for change in &mut self.list[..self.len] {
            change.offset = change.offset.min(last);
        }
        &self.list[..self.len]
    }

    pub(crate) fn clear(&mut self) {
        self.len = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(offset: u32, index: u32, norm: f32) -> Change {
        Change {
            offset,
            index,
            norm,
        }
    }

    fn offsets(changes: &mut Changes, frames: usize) -> Vec<(u32, u32)> {
        changes
            .block(frames)
            .iter()
            .map(|c| (c.offset, c.index))
            .collect()
    }

    #[test]
    fn moves_come_out_in_frame_order_and_equal_frames_keep_their_order() {
        let mut changes = Changes::default();
        changes.push(change(40, 0, 0.1));
        changes.push(change(0, 1, 0.2));
        changes.push(change(40, 2, 0.3));
        changes.push(change(16, 3, 0.4));
        changes.push(change(0, 4, 0.5));
        changes.push(change(900, 5, 0.6));
        assert_eq!(
            offsets(&mut changes, 128),
            [(0, 1), (0, 4), (16, 3), (40, 0), (40, 2), (127, 5)]
        );
        changes.flatten();
        assert!(changes.block(128).iter().all(|c| c.offset == 0));
        changes.clear();
        assert!(changes.block(128).is_empty());
    }

    #[test]
    fn a_full_list_keeps_the_newest_value_of_a_parameter() {
        let mut changes = Changes::default();
        for i in 0..MAX_CHANGES {
            changes.push(change(i as u32, (i % 2) as u32, 0.0));
        }
        changes.push(change(3, 0, 1.0));
        changes.push(change(3, 7, 1.0));
        let list = changes.block(1024);
        assert_eq!(list.len(), MAX_CHANGES);
        let last = list.iter().rev().find(|c| c.index == 0).map(|c| c.norm);
        assert_eq!(last, Some(1.0));
        assert!(list.iter().all(|c| c.index != 7));
    }
}
