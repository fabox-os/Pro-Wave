//! Which rows of a table are selected: the rules of a click, of the arrows and of Select All.

use std::collections::BTreeSet;

/// The selected rows, by their place in the table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    rows: BTreeSet<usize>,
    /// Where a range starts from.
    anchor: Option<usize>,
    /// The row the arrows move from.
    cursor: Option<usize>,
}

impl Selection {
    pub fn contains(&self, row: usize) -> bool {
        self.rows.contains(&row)
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The selected rows from the top.
    pub fn rows(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().copied()
    }

    /// The row the arrows move from.
    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Selects these rows and no others.
    pub fn set(&mut self, rows: impl IntoIterator<Item = usize>) {
        self.rows = rows.into_iter().collect();
        self.cursor = self.rows.iter().next().copied();
        self.anchor = self.cursor;
    }

    fn range(&mut self, to: usize) {
        let from = self.anchor.unwrap_or(to);
        self.rows = (from.min(to)..=from.max(to)).collect();
        self.anchor = Some(from);
        self.cursor = Some(to);
    }

    /// A click on `row`: alone it selects the row, `toggle` (Command or Control) adds or takes
    /// it away, `extend` (Shift) takes the rows from the last one clicked.
    pub fn click(&mut self, row: usize, toggle: bool, extend: bool) {
        if extend {
            self.range(row);
            return;
        }
        if toggle {
            if !self.rows.remove(&row) {
                self.rows.insert(row);
            }
        } else {
            self.rows = BTreeSet::from([row]);
        }
        self.anchor = Some(row);
        self.cursor = Some(row);
    }

    /// Moves the cursor `by` rows within `count`, `extend` keeping the start of the range. From
    /// no row, down goes to the first and up to the last.
    pub fn step(&mut self, by: isize, extend: bool, count: usize) {
        let Some(last) = count.checked_sub(1) else {
            return;
        };
        let to = match self.cursor {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by > 0 => 0,
            None => last,
        };
        if extend {
            self.range(to);
        } else {
            self.click(to, false, false);
        }
    }

    pub fn all(&mut self, count: usize) {
        self.rows = (0..count).collect();
        self.anchor = self.anchor.or(count.checked_sub(1).map(|_| 0));
        self.cursor = self.cursor.or(self.anchor);
    }

    /// Forgets the rows from `count` on.
    pub fn truncate(&mut self, count: usize) {
        self.rows.split_off(&count);
        self.anchor = self.anchor.filter(|&row| row < count);
        self.cursor = self.cursor.filter(|&row| row < count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(s: &Selection) -> Vec<usize> {
        s.rows().collect()
    }

    #[test]
    fn clicks_select_toggle_and_extend() {
        let mut s = Selection::default();
        s.click(3, false, false);
        s.click(6, false, true);
        assert_eq!(rows(&s), [3, 4, 5, 6]);
        // Shift again goes from the same start.
        s.click(1, false, true);
        assert_eq!(rows(&s), [1, 2, 3]);
        s.click(8, true, false);
        s.click(2, true, false);
        assert_eq!(rows(&s), [1, 3, 8]);
        s.click(5, false, false);
        assert_eq!(rows(&s), [5]);
    }

    #[test]
    fn the_arrows_stop_at_the_ends_and_extend_from_the_start() {
        let mut s = Selection::default();
        s.step(1, false, 4);
        assert_eq!(rows(&s), [0]);
        s.step(-1, false, 4);
        assert_eq!(rows(&s), [0]);
        s.step(2, true, 4);
        assert_eq!(rows(&s), [0, 1, 2]);
        s.step(-1, true, 4);
        assert_eq!(rows(&s), [0, 1]);
        s.step(100, false, 4);
        assert_eq!((rows(&s), s.cursor()), (vec![3], Some(3)));
        let mut up = Selection::default();
        up.step(-1, false, 4);
        assert_eq!(rows(&up), [3]);
        up.step(1, false, 0);
        assert_eq!(rows(&up), [3], "no rows to go to");
    }

    #[test]
    fn a_shorter_table_keeps_what_it_still_has() {
        let mut s = Selection::default();
        s.all(10);
        assert_eq!((s.len(), s.cursor()), (10, Some(0)));
        s.click(8, false, false);
        s.click(2, true, false);
        s.truncate(5);
        assert_eq!((rows(&s), s.cursor()), (vec![2], Some(2)));
        s.truncate(0);
        assert!(s.is_empty());
        assert_eq!(s.cursor(), None);
        s.all(0);
        assert!(s.is_empty());
    }
}
