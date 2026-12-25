//! The text of a field as plain data: the caret and the selection, what the input method is
//! composing, and the field's own undo history. Positions are bytes on grapheme boundaries,
//! except those the platform gives, which count UTF-16 units.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// How many undo steps a field keeps.
const UNDO_STEPS: usize = 200;

/// What an edit was, so that a run of the same kind is one undo step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Type,
    Delete,
    Other,
}

#[derive(Clone, Debug)]
struct Snapshot {
    text: String,
    anchor: usize,
    head: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TextModel {
    text: String,
    /// Where the selection started; `head` is the end that moves, where the caret is.
    anchor: usize,
    head: usize,
    /// What the input method is composing.
    marked: Option<Range<usize>>,
    multiline: bool,
    /// The most characters the text may have.
    limit: Option<usize>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The kind of the last edit, while the next one may join its undo step.
    run: Option<Kind>,
}

impl TextModel {
    pub fn set_multiline(&mut self, multiline: bool) {
        self.multiline = multiline;
    }

    pub fn multiline(&self) -> bool {
        self.multiline
    }

    pub fn set_limit(&mut self, limit: usize) {
        self.limit = Some(limit);
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Replaces everything, as the owner does when its value changed: the caret goes to the
    /// end and the history starts again.
    pub fn set(&mut self, text: &str) {
        let mut text = self.clean(text);
        if let Some(limit) = self.limit {
            truncate(&mut text, limit);
        }
        self.head = text.len();
        self.anchor = self.head;
        self.text = text;
        self.marked = None;
        self.undo.clear();
        self.redo.clear();
        self.run = None;
    }

    /// The text as this field takes it: one line or several, without control characters.
    fn clean(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        text.chars()
            .filter_map(|c| match c {
                '\n' | '\t' if !self.multiline => Some(' '),
                '\n' | '\t' => Some(c),
                c if c.is_control() => None,
                c => Some(c),
            })
            .collect()
    }

    pub fn head(&self) -> usize {
        self.head
    }

    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    /// Whether the caret is at the start of the selection.
    pub fn reversed(&self) -> bool {
        self.head < self.anchor
    }

    pub fn selected_text(&self) -> &str {
        &self.text[self.selection()]
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    /// `offset` within the text and on a character boundary.
    fn floor(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    /// Selects from `anchor` to `head`.
    pub fn select(&mut self, anchor: usize, head: usize) {
        self.anchor = self.floor(anchor);
        self.head = self.floor(head);
        self.run = None;
    }

    /// Moves the caret, taking the selection with it when `extend` is set.
    pub fn move_to(&mut self, offset: usize, extend: bool) {
        let anchor = if extend { self.anchor } else { offset };
        self.select(anchor, offset);
    }

    pub fn select_all(&mut self) {
        self.select(0, self.text.len());
    }

    pub fn prev_grapheme(&self, from: usize) -> usize {
        self.text[..self.floor(from)]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    pub fn next_grapheme(&self, from: usize) -> usize {
        let from = self.floor(from);
        self.text[from..]
            .graphemes(true)
            .next()
            .map_or(self.text.len(), |g| from + g.len())
    }

    /// The pieces between word boundaries that are not blank.
    fn words(&self) -> impl DoubleEndedIterator<Item = Range<usize>> + '_ {
        self.text
            .split_word_bound_indices()
            .filter(|(_, word)| !word.trim().is_empty())
            .map(|(i, word)| i..i + word.len())
    }

    /// The start of the word before `from`.
    pub fn prev_word(&self, from: usize) -> usize {
        self.words()
            .rev()
            .find(|w| w.start < from)
            .map_or(0, |w| w.start)
    }

    /// The end of the word after `from`.
    pub fn next_word(&self, from: usize) -> usize {
        self.words()
            .find(|w| w.end > from)
            .map_or(self.text.len(), |w| w.end)
    }

    /// The start of the line `from` is on, lines being what the line breaks part.
    pub fn line_start(&self, from: usize) -> usize {
        self.text[..self.floor(from)]
            .rfind('\n')
            .map_or(0, |i| i + 1)
    }

    pub fn line_end(&self, from: usize) -> usize {
        let from = self.floor(from);
        self.text[from..]
            .find('\n')
            .map_or(self.text.len(), |i| from + i)
    }

    /// What a double click at `offset` selects: the word or the run of blanks there.
    pub fn word_at(&self, offset: usize) -> Range<usize> {
        let offset = self.floor(offset);
        let (start, piece) = self
            .text
            .split_word_bound_indices()
            .take_while(|(i, _)| *i <= offset)
            .last()
            .unwrap_or((0, ""));
        start..start + piece.len()
    }

    /// What a triple click selects: the line, without its break.
    pub fn line_at(&self, offset: usize) -> Range<usize> {
        self.line_start(offset)..self.line_end(offset)
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            anchor: self.anchor,
            head: self.head,
        }
    }

    /// Records where an undo goes back to, unless this edit goes on with the last one.
    fn record(&mut self, kind: Kind, snapshot: Snapshot) {
        if kind == Kind::Other || self.run != Some(kind) {
            self.undo.push(snapshot);
            if self.undo.len() > UNDO_STEPS {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.run = Some(kind);
    }

    fn splice(&mut self, range: Range<usize>, new: &str) {
        self.text.replace_range(range.clone(), new);
        self.head = range.start + new.len();
        self.anchor = self.head;
    }

    /// How much of `new` fits when it replaces `range`.
    fn fitting<'a>(&self, range: &Range<usize>, new: &'a str) -> &'a str {
        let Some(limit) = self.limit else { return new };
        let kept = self.text.chars().count() - self.text[range.clone()].chars().count();
        let room = limit.saturating_sub(kept);
        new.char_indices()
            .nth(room)
            .map_or(new, |(end, _)| &new[..end])
    }

    /// Replaces `range` (by default what is being composed, else the selection) with `new`,
    /// as typing, pasting and an input method's commit do. Returns whether the text changed.
    pub fn replace(&mut self, range: Option<Range<usize>>, new: &str) -> bool {
        let composing = self.marked.take();
        let range = range
            .or_else(|| composing.clone())
            .unwrap_or_else(|| self.selection());
        let range = self.floor(range.start)..self.floor(range.end.max(range.start));
        let new = self.clean(new);
        let new = self.fitting(&range, &new).to_string();
        if range.is_empty() && new.is_empty() {
            return false;
        }
        // The end of a composition belongs to the step its start opened.
        if composing.is_none() {
            let before = self.snapshot();
            let typed = new.graphemes(true).count() == 1 && range.is_empty();
            // A space after a word starts a new step, so that undo takes words off.
            let word_ends =
                new.trim().is_empty() && !self.text[..range.start].ends_with(char::is_whitespace);
            if word_ends {
                self.run = None;
            }
            let kind = if typed { Kind::Type } else { Kind::Other };
            self.record(kind, before);
        }
        let changed = self.text[range.clone()] != new;
        self.splice(range, &new);
        changed || composing.is_some()
    }

    /// Puts what the input method is composing in place of `range` (by default the last
    /// composition, else the selection) and keeps it marked. `selected` is relative to `new`.
    /// The length limit waits until the composition ends.
    pub fn compose(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        selected: Option<Range<usize>>,
    ) {
        let started = self.marked.is_none();
        let range = range
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection());
        let range = self.floor(range.start)..self.floor(range.end.max(range.start));
        let new = self.clean(new);
        if started {
            if new.is_empty() {
                return;
            }
            let before = self.snapshot();
            self.record(Kind::Other, before);
        }
        self.text.replace_range(range.clone(), &new);
        let start = range.start;
        self.marked = (!new.is_empty()).then(|| start..start + new.len());
        let (a, b) = match selected {
            Some(s) => (offset_of_utf16(&new, s.start), offset_of_utf16(&new, s.end)),
            None => (new.len(), new.len()),
        };
        self.anchor = start + a;
        self.head = start + b;
        if new.is_empty() {
            self.run = None;
        }
    }

    /// Ends a composition, keeping its text as far as the limit allows. Returns whether
    /// anything changed.
    pub fn unmark(&mut self) -> bool {
        let Some(marked) = self.marked.take() else {
            return false;
        };
        let Some(limit) = self.limit else { return true };
        let extra = self.text.chars().count().saturating_sub(limit);
        if extra > 0 {
            let part = &self.text[marked.clone()];
            let keep = part.chars().count().saturating_sub(extra);
            let cut = part.char_indices().nth(keep).map_or(part.len(), |(i, _)| i);
            self.splice(marked.start + cut..marked.end, "");
        }
        true
    }

    /// Takes away the selection, or from the caret to `to`. Returns whether the text changed.
    pub fn delete_to(&mut self, to: usize) -> bool {
        self.marked = None;
        let mut range = self.selection();
        let single = range.is_empty();
        if single {
            let to = self.floor(to);
            range = to.min(self.head)..to.max(self.head);
        }
        if range.is_empty() {
            return false;
        }
        let before = self.snapshot();
        self.record(if single { Kind::Delete } else { Kind::Other }, before);
        self.splice(range, "");
        true
    }

    /// Shift-Tab of a code editor: takes the selection away, then one level of indentation
    /// (a tab, or four spaces) from the start of the caret's line. Returns whether the text
    /// changed.
    pub fn outdent(&mut self) -> bool {
        self.marked = None;
        let selected = !self.selection().is_empty();
        if selected {
            self.replace(None, "");
        }
        let start = self.line_start(self.head);
        let rest = &self.text[start..];
        let level = if rest.starts_with('\t') {
            1
        } else if rest.starts_with("    ") {
            4
        } else {
            return selected;
        };
        let head = self.head;
        let before = self.snapshot();
        self.record(Kind::Other, before);
        self.splice(start..start + level, "");
        let head = if head == start {
            start
        } else {
            head.saturating_sub(level).max(start)
        };
        self.select(head, head);
        true
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.text = snapshot.text;
        self.anchor = snapshot.anchor;
        self.head = snapshot.head;
        self.marked = None;
        self.run = None;
    }

    /// Goes back one step. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.snapshot());
        self.restore(snapshot);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(snapshot) = self.redo.pop() else {
            return false;
        };
        self.undo.push(self.snapshot());
        self.restore(snapshot);
        true
    }

    pub fn to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let at = |offset: usize| self.text[..self.floor(offset)].encode_utf16().count();
        at(range.start)..at(range.end)
    }

    /// The bytes of a range given in UTF-16 units, clamped to the text.
    pub fn utf16_bytes(&self, range: &Range<usize>) -> Range<usize> {
        let start = offset_of_utf16(&self.text, range.start);
        let end = offset_of_utf16(&self.text, range.end);
        start..end.max(start)
    }
}

/// The byte where the UTF-16 unit `units` of `text` is, the end of its character if it falls
/// inside one, and the end of the text if it is past it.
pub(crate) fn offset_of_utf16(text: &str, units: usize) -> usize {
    let mut seen = 0;
    for (i, c) in text.char_indices() {
        if seen >= units {
            return i;
        }
        seen += c.len_utf16();
    }
    text.len()
}

fn truncate(text: &mut String, chars: usize) {
    if let Some((end, _)) = text.char_indices().nth(chars) {
        text.truncate(end);
    }
}

#[cfg(test)]
mod tests;
