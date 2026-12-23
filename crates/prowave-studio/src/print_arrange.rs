//! The arrangement pages of File > Print: the tracks and their regions over a bar ruler, as
//! many bars across and tracks down as fit, on as many pages as it takes.
pub use crate::model::Project;
use crate::model::Region;
use crate::model::Track;
use crate::pdf;
use crate::pdf::Page;
use crate::pdf::Rgb;
use crate::pdf::BLACK;
use crate::pdf::GREY;

/// Width of the column with the track names.
const NAMES: f32 = 110.0;
const HEADER: f32 = 44.0;
const RULER: f32 = 16.0;
const ROW: f32 = 26.0;
/// The narrowest a bar is printed; a longer song goes on to more pages.
const MIN_BAR: f32 = 12.0;
/// A song printed on more pages than this is cut off.
const MAX_PAGES: usize = 200;

/// The bars the song covers: to the end of its last region, at least eight.
fn bar_count(p: &Project) -> usize {
    let end = crate::render_queue::song_end(p);
    (p.beats_to_bar(end) - 1e-6).ceil().clamp(8.0, 10_000.0) as usize
}

fn light(c: Rgb) -> Rgb {
    // Pale enough for black writing on it.
    let part = |v: u8| 255 - ((255 - u16::from(v)) * 2 / 5) as u8;
    Rgb(part(c.0), part(c.1), part(c.2))
}

/// The notes of a MIDI region as small dashes inside its box.
fn notes(page: &mut Page, p: &Project, r: &Region, at: (f32, f32), size: (f32, f32)) {
    let beats = p.region_end_beats(r) - p.region_start_beats(r);
    let Some((low, high)) = r
        .notes
        .iter()
        .map(|n| (n.pitch, n.pitch))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    else {
        return;
    };
    let span = f32::from(high - low).max(12.0);
    let per_beat = size.0 / beats.max(1e-6) as f32;
    let (top, bottom) = (at.1 + 10.0, at.1 + size.1 - 2.0);
    for note in r.notes.iter().take(4000) {
        let x = at.0 + note.start * per_beat;
        let y = bottom - f32::from(note.pitch - low) / span * (bottom - top);
        let w = (note.len * per_beat).max(0.6);
        if x < at.0 + size.0 {
            page.line((x, y), ((x + w).min(at.0 + size.0), y), 0.8, BLACK);
        }
    }
}

struct Grid {
    left: f32,
    top: f32,
    bar_width: f32,
    first_bar: usize,
    bars: usize,
}

impl Grid {
    /// The x of a position in bars, kept inside the page's stretch.
    fn x(&self, bar: f64) -> f32 {
        let bar = (bar - self.first_bar as f64).clamp(0.0, self.bars as f64);
        self.left + NAMES + bar as f32 * self.bar_width
    }
}

fn regions(page: &mut Page, p: &Project, grid: &Grid, t: &Track, y: f32) {
    let (from, to) = (grid.first_bar as f64, (grid.first_bar + grid.bars) as f64);
    for r in &t.regions {
        let start = p.beats_to_bar(p.region_start_beats(r));
        let end = p.beats_to_bar(p.region_end_beats(r));
        if end <= from || start >= to {
            continue;
        }
        let x = grid.x(start);
        let size = ((grid.x(end) - x).max(1.0), ROW - 3.0);
        page.fill((x, y + 1.5), size, light(r.params.color.unwrap_or(t.color)));
        page.outline((x, y + 1.5), size, 0.5, GREY);
        page.text(
            (x + 2.0, y + 9.0),
            6.5,
            false,
            BLACK,
            &pdf::fit(&r.name, 6.5, size.0 - 4.0),
        );
        // Notes of a region that starts on an earlier page are not drawn again from the left.
        if start >= from && end <= to {
            notes(page, p, r, (x, y + 1.5), size);
        }
    }
}

fn header(page: &mut Page, p: &Project, margin: f32, number: (usize, usize)) {
    page.text((margin, margin + 16.0), 16.0, true, BLACK, &p.name);
    let line = format!("{:.1} bpm    {}/{}    {}", p.tempo, p.sig.0, p.sig.1, p.key);
    page.text((margin, margin + 30.0), 9.0, false, GREY, &line);
    let count = format!("{}/{}", number.0, number.1);
    let x = page.width - margin - pdf::text_width(&count, 9.0);
    page.text((x, margin + 30.0), 9.0, false, GREY, &count);
}

fn ruler(page: &mut Page, grid: &Grid, rows: usize) {
    let bottom = grid.top + RULER + rows as f32 * ROW;
    // Numbers every bar when there is room, else every few.
    let every = ((24.0 / grid.bar_width).ceil() as usize).max(1);
    for k in 0..=grid.bars {
        let bar = grid.first_bar + k;
        let x = grid.x(bar as f64);
        let numbered = bar.is_multiple_of(every);
        let top = if numbered {
            grid.top
        } else {
            grid.top + RULER - 4.0
        };
        page.line((x, top), (x, bottom), 0.25, GREY);
        if numbered && k < grid.bars {
            let number = (bar + 1).to_string();
            page.text((x + 2.0, grid.top + 9.0), 7.0, false, GREY, &number);
        }
    }
}

/// The pages of the arrangement, on paper of `(width, height)` with `margin` all round.
pub fn pages(p: &Project, (width, height, margin): (f32, f32, f32)) -> Vec<Page> {
    let room_x = (width - 2.0 * margin - NAMES).max(MIN_BAR);
    let room_y = height - 2.0 * margin - HEADER - RULER;
    let total = bar_count(p);
    // Fewer than 8 bars fill the width; a long song keeps bars readable and uses more pages.
    let per_page = ((room_x / MIN_BAR).floor() as usize)
        .clamp(1, 64)
        .min(total);
    let rows = ((room_y / ROW).floor() as usize).max(1);
    let columns = total.div_ceil(per_page);
    let sheets = p.tracks.len().div_ceil(rows).max(1);
    let count = (columns * sheets).min(MAX_PAGES);
    let mut out = Vec::with_capacity(count);
    for n in 0..count {
        let (sheet, column) = (n / columns, n % columns);
        let mut page = Page::new(width, height);
        header(&mut page, p, margin, (n + 1, count));
        let grid = Grid {
            left: margin,
            top: margin + HEADER,
            bar_width: room_x / per_page as f32,
            first_bar: column * per_page,
            bars: per_page,
        };
        let shown: Vec<&Track> = p.tracks.iter().skip(sheet * rows).take(rows).collect();
        ruler(&mut page, &grid, shown.len());
        for (k, t) in shown.iter().enumerate() {
            let y = grid.top + RULER + k as f32 * ROW;
            page.line((margin, y), (width - margin, y), 0.25, GREY);
            page.fill((margin, y + 4.0), (3.0, ROW - 8.0), light(t.color));
            let indent = f32::from(t.indent) * 6.0;
            let name = pdf::fit(&t.name, 8.0, NAMES - 10.0 - indent);
            page.text((margin + 6.0 + indent, y + 16.0), 8.0, false, BLACK, &name);
            regions(&mut page, p, &grid, t, y);
        }
        let end = grid.top + RULER + shown.len() as f32 * ROW;
        page.line((margin, end), (width - margin, end), 0.25, GREY);
        out.push(page);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_song_with_many_tracks_takes_more_pages_and_names_every_track() {
        let mut p = Project::demo();
        let size = (842.0, 595.0, 34.0);
        let one = pages(&p, size);
        let text = crate::pdf::test_support::check(&crate::pdf::write(&one, "x"));
        for t in &p.tracks {
            let name = pdf::fit(&t.name, 8.0, NAMES - 10.0 - f32::from(t.indent) * 6.0);
            assert!(text.contains(&format!("({name})")), "{name}");
        }
        for _ in 0..60 {
            p.add_track(crate::model::TrackKind::Audio);
        }
        assert!(pages(&p, size).len() > one.len());
        // A tiny page still ends.
        assert!(!pages(&p, (120.0, 100.0, 0.0)).is_empty());
    }
}
