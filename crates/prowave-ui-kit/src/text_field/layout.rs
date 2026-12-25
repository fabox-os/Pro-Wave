//! Where the characters of a painted field are: its lines, each wrapped into rows.

use std::ops::Range;

use gpui::{point, px, Pixels, Point, SharedString, WrappedLine};

/// A line of the text, ended by a break or the end.
struct Line {
    /// Its first byte in the text.
    start: usize,
    line: WrappedLine,
    /// The first byte of each of its rows, from `start`.
    rows: Vec<usize>,
    /// How many rows come before it.
    row: usize,
}

impl Line {
    fn new(start: usize, row: usize, line: WrappedLine) -> Self {
        let runs = &line.unwrapped_layout.runs;
        let breaks = line.wrap_boundaries().iter();
        let rows = std::iter::once(0)
            .chain(breaks.map(|b| runs[b.run_ix].glyphs[b.glyph_ix].index))
            .collect();
        Self {
            start,
            line,
            rows,
            row,
        }
    }

    fn len(&self) -> usize {
        self.line.len()
    }

    /// The bytes of its row `row`, from its start.
    fn span(&self, row: usize) -> Range<usize> {
        let end = self.rows.get(row + 1).copied().unwrap_or(self.len());
        self.rows[row]..end
    }

    fn x(&self, local: usize) -> Pixels {
        self.line.unwrapped_layout.x_for_index(local)
    }
}

/// The text as it was painted. Positions are relative to `origin`; offsets are bytes.
pub(crate) struct Shaped {
    /// What was shaped.
    pub text: SharedString,
    lines: Vec<Line>,
    pub line_height: Pixels,
    /// The top left of the text in the window, scroll included.
    pub origin: Point<Pixels>,
    pub width: Pixels,
    /// The height of what is visible.
    pub view_height: Pixels,
}

impl Shaped {
    pub fn new(
        text: SharedString,
        wrapped: impl IntoIterator<Item = WrappedLine>,
        line_height: Pixels,
    ) -> Self {
        let (mut start, mut row) = (0, 0);
        let lines = wrapped
            .into_iter()
            .map(|line| {
                let line = Line::new(start, row, line);
                start += line.len() + 1;
                row += line.rows.len();
                line
            })
            .collect();
        Self {
            text,
            lines,
            line_height,
            origin: Point::default(),
            width: Pixels::ZERO,
            view_height: line_height,
        }
    }

    pub fn rows(&self) -> usize {
        self.lines.last().map_or(1, |l| l.row + l.rows.len())
    }

    pub fn height(&self) -> Pixels {
        self.line_height * self.rows() as f32
    }

    /// The width of its longest line, unwrapped.
    pub fn text_width(&self) -> Pixels {
        self.lines
            .iter()
            .map(|l| l.line.unwrapped_layout.width)
            .fold(Pixels::ZERO, Pixels::max)
    }

    /// The rows a Page Up or Down goes by.
    pub fn page_rows(&self) -> usize {
        ((self.view_height / self.line_height) as usize)
            .saturating_sub(1)
            .max(1)
    }

    fn line_of(&self, offset: usize) -> Option<&Line> {
        let after = self.lines.partition_point(|l| l.start <= offset);
        self.lines.get(after.checked_sub(1)?)
    }

    /// The row `offset` is on within its line. An offset where a line wraps is on the row
    /// after.
    fn row_in(line: &Line, offset: usize) -> usize {
        line.rows
            .partition_point(|&start| start <= offset - line.start)
            - 1
    }

    /// The top left of the caret at `offset`.
    pub fn position(&self, offset: usize) -> Point<Pixels> {
        let Some(line) = self.line_of(offset) else {
            return Point::default();
        };
        let offset = offset.min(line.start + line.len());
        let row = Self::row_in(line, offset);
        let x = line.x(offset - line.start) - line.x(line.rows[row]);
        point(x, self.line_height * (line.row + row) as f32)
    }

    /// The offset nearest `x` on the row numbered `row` from the top.
    fn index_on(&self, row: usize, x: Pixels) -> usize {
        let after = self.lines.partition_point(|l| l.row <= row);
        let Some(line) = after.checked_sub(1).map(|i| &self.lines[i]) else {
            return 0;
        };
        let within = (row - line.row).min(line.rows.len() - 1);
        let span = line.span(within);
        let at = line.x(span.start) + x.max(px(0.0));
        let local = line
            .line
            .unwrapped_layout
            .closest_index_for_x(at)
            .clamp(span.start, span.end);
        // At a wrap, the end of this row is the start of the next one: stay on this one, before
        // the blank that the line wrapped at.
        let wraps = local == span.end && local < line.len();
        let text = &self.text.as_ref()[line.start..line.start + local];
        match text.chars().next_back() {
            Some(c) if wraps && c.is_whitespace() => line.start + local - c.len_utf8(),
            _ => line.start + local,
        }
    }

    /// The offset nearest `at`. Above the text is its start and below it its end, unless there
    /// is only one row.
    pub fn index_at(&self, at: Point<Pixels>) -> usize {
        let row = if self.rows() == 1 {
            0
        } else if at.y < Pixels::ZERO {
            return 0;
        } else {
            (at.y / self.line_height) as usize
        };
        if row >= self.rows() {
            return self.text.len();
        }
        self.index_on(row, at.x)
    }

    /// The offset `by` rows from that of `offset`, at `x`.
    pub fn index_rows_away(&self, offset: usize, by: isize, x: Pixels) -> usize {
        let row = (self.position(offset).y / self.line_height).round() as isize + by;
        if row < 0 {
            0
        } else if row as usize >= self.rows() {
            self.text.len()
        } else {
            self.index_on(row as usize, x)
        }
    }

    /// The bytes of the row `offset` is on.
    pub fn row_of(&self, offset: usize) -> Range<usize> {
        let Some(line) = self.line_of(offset) else {
            return 0..0;
        };
        let span = line.span(Self::row_in(line, offset));
        line.start + span.start..line.start + span.end
    }

    /// Where End goes on the row of `offset`: before the blank it wrapped at.
    pub fn row_end(&self, offset: usize, text: &str) -> usize {
        let row = self.row_of(offset);
        let wraps = text[row.end..].chars().next().is_some_and(|c| c != '\n');
        match text[..row.end].chars().next_back() {
            Some(c) if wraps && c.is_whitespace() => row.end - c.len_utf8(),
            _ => row.end,
        }
    }

    /// The lines with where each is painted.
    pub fn lines(&self) -> impl Iterator<Item = (&WrappedLine, Point<Pixels>)> {
        self.lines.iter().map(|l| {
            let y = self.line_height * l.row as f32;
            (&l.line, self.origin + point(px(0.0), y))
        })
    }

    /// The rectangles of a selection, as `(x, y, width)` of a row's height.
    pub fn selected(&self, range: Range<usize>) -> Vec<(Pixels, Pixels, Pixels)> {
        let mut rects = Vec::new();
        for line in &self.lines {
            for row in 0..line.rows.len() {
                let span = line.span(row);
                let (start, end) = (line.start + span.start, line.start + span.end);
                let from = range.start.max(start);
                let to = range.end.min(end);
                // A selected line break shows as a short stub after its line.
                let breaks = row + 1 == line.rows.len() && range.start <= end && range.end > end;
                if from >= to && !breaks {
                    continue;
                }
                let left = line.x(span.start);
                let x = line.x(from.min(end) - line.start) - left;
                let right = line.x(to.max(from.min(end)) - line.start) - left;
                let stub = if breaks { px(5.0) } else { px(0.0) };
                let y = self.line_height * (line.row + row) as f32;
                rects.push((x, y, right - x + stub));
            }
        }
        rects
    }
}
