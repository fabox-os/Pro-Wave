//! The score pages of File > Print: the notes of one track on a grand staff, several systems to
//! a page. The notation is the Score editor's (`score::layout`), drawn for paper.
use crate::model::{Note, Project};
use crate::pdf::{self, Page, BLACK, GREY};
use crate::score::{self, Accidental, Item, NoteItem, RestItem, Staff, BASS_CLEF, TREBLE_CLEF};

/// Distance between two staff lines, in points.
const SPACE: f32 = 6.0;
const HALF: f32 = SPACE / 2.0;
const HEADER: f32 = 48.0;
/// From the top of a system to the bottom line of its treble staff, of its bass staff, and its
/// whole height.
const TREBLE: f32 = 54.0;
const BASS: f32 = 114.0;
const SYSTEM: f32 = 150.0;
/// The room a bar is given at least.
const MIN_BAR: f32 = 130.0;
/// Bars past this are not printed.
const MAX_BARS: usize = 2000;

/// The notes of track `t` from the start of the song, as the regions play them.
fn notes(p: &Project, t: usize) -> Vec<Note> {
    let Some(track) = p.tracks.get(t) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for r in track.regions.iter().filter(|r| !r.params.mute) {
        let start = p.region_start_beats(r);
        let len = (p.region_end_beats(r) - start) as f32;
        all.extend(r.notes.iter().filter(|n| n.start < len).map(|n| Note {
            start: start as f32 + n.start,
            len: n.len.min(len - n.start),
            ..*n
        }));
    }
    all
}

/// Whether track `t` has notes to print.
pub(crate) fn has_notes(p: &Project, t: usize) -> bool {
    !notes(p, t).is_empty()
}

fn bottom_step(staff: Staff) -> i32 {
    match staff {
        Staff::Treble => 37, // E4
        Staff::Bass => 25,   // G2
    }
}

/// One line of the score on a page.
struct System<'a> {
    page: &'a mut Page,
    left: f32,
    right: f32,
    top: f32,
}

impl System<'_> {
    fn y(&self, staff: Staff, step: i32) -> f32 {
        let bottom = self.top
            + match staff {
                Staff::Treble => TREBLE,
                Staff::Bass => BASS,
            };
        bottom - (step - bottom_step(staff)) as f32 * HALF
    }

    fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32) {
        self.page.line(from, to, width, BLACK);
    }

    fn dot(&mut self, at: (f32, f32), r: f32) {
        self.page.ellipse(at, (r, r), 0.0, true);
    }

    /// The staves, the clefs and the key signature.
    fn frame(&mut self, fifths: i8) {
        for staff in [Staff::Treble, Staff::Bass] {
            let bottom = bottom_step(staff);
            for k in 0..5 {
                let y = self.y(staff, bottom + 2 * k);
                self.page.line((self.left, y), (self.right, y), 0.5, GREY);
            }
            let x = self.left + 16.0;
            let (curves, step, dot) = match staff {
                Staff::Treble => (&TREBLE_CLEF[..], 39, TREBLE_CLEF[0][0]),
                Staff::Bass => (&BASS_CLEF[..], 33, (-0.7, 0.0)),
            };
            let at = (x, self.y(staff, step));
            let place = |(dx, dy): (f32, f32)| (at.0 + dx * SPACE, at.1 + dy * SPACE);
            for points in curves {
                self.page.curve(points.map(place), 1.1, BLACK);
            }
            self.dot(place(dot), if staff == Staff::Treble { 1.3 } else { 3.2 });
            if staff == Staff::Bass {
                for dy in [-0.65, 0.65] {
                    self.dot(place((2.45, dy)), 1.3);
                }
            }
            for (i, step) in score::signature_steps(fifths, staff)
                .into_iter()
                .enumerate()
            {
                let at = (self.left + 36.0 + i as f32 * 6.0, self.y(staff, step));
                if fifths > 0 {
                    self.accidental(at, Accidental::Sharp);
                } else {
                    self.accidental(at, Accidental::Flat);
                }
            }
        }
        let top = self.y(Staff::Treble, bottom_step(Staff::Treble) + 8);
        let bottom = self.y(Staff::Bass, bottom_step(Staff::Bass));
        self.line((self.left, top), (self.left, bottom), 1.0);
    }

    fn bar_line(&mut self, x: f32) {
        for staff in [Staff::Treble, Staff::Bass] {
            let bottom = bottom_step(staff);
            let (a, b) = (self.y(staff, bottom), self.y(staff, bottom + 8));
            self.line((x, a), (x, b), 0.7);
        }
    }

    fn time_signature(&mut self, x: f32, (num, den): (u8, u8)) {
        for staff in [Staff::Treble, Staff::Bass] {
            let bottom = bottom_step(staff);
            for (value, step) in [(num, bottom + 5), (den, bottom + 1)] {
                let at = (x, self.y(staff, step) + 4.0);
                self.page.text(at, 11.0, true, BLACK, &value.to_string());
            }
        }
    }

    fn accidental(&mut self, (x, y): (f32, f32), which: Accidental) {
        match which {
            Accidental::Sharp => {
                for dx in [-1.2, 1.2] {
                    self.line((x + dx, y - 4.0), (x + dx, y + 4.0), 0.7);
                }
                for dy in [-1.2, 1.2] {
                    self.line((x - 2.7, y + dy + 0.7), (x + 2.7, y + dy - 0.7), 1.3);
                }
            }
            Accidental::Flat => {
                self.line((x - 1.5, y - 8.0), (x - 1.5, y + 3.0), 0.7);
                self.page.curve(
                    [
                        (x - 1.5, y - 0.5),
                        (x + 2.0, y - 3.0),
                        (x + 4.0, y),
                        (x - 1.5, y + 3.0),
                    ],
                    1.0,
                    BLACK,
                );
            }
            Accidental::Natural => {
                self.line((x - 1.5, y - 6.0), (x - 1.5, y + 2.5), 0.7);
                self.line((x + 1.5, y - 2.5), (x + 1.5, y + 6.0), 0.7);
                for dy in [-2.0, 2.0] {
                    self.line((x - 1.5, y + dy + 0.5), (x + 1.5, y + dy - 0.5), 1.3);
                }
            }
        }
    }

    fn note(&mut self, x: f32, n: &NoteItem) {
        let y = self.y(n.staff, n.step);
        let bottom = bottom_step(n.staff);
        // Ledger lines above or below the staff.
        let below = (n.step..bottom).filter(|s| (bottom - s) % 2 == 0);
        let above = (bottom + 9..=n.step).filter(|s| (s - bottom - 8) % 2 == 0);
        for step in below.chain(above) {
            let ly = self.y(n.staff, step);
            self.line((x - 6.0, ly), (x + 6.0, ly), 0.5);
        }
        self.page.ellipse((x, y), (3.6, 2.7), 0.35, n.value < 2.0);
        if let Some(a) = n.accidental {
            self.accidental((x - 8.5, y), a);
        }
        if [0.75, 1.5, 3.0].iter().any(|d| (n.value - d).abs() < 1e-3) {
            self.dot((x + 6.0, y - 1.5), 1.0);
        }
        if n.value >= 4.0 {
            return;
        }
        // The stem goes up for notes below the middle line of their staff.
        let up = n.step < bottom + 4;
        let way = if up { -1.0 } else { 1.0 };
        let sx = x - way * 3.3;
        let end = y + way * 3.4 * SPACE;
        self.line((sx, y), (sx, end), 0.7);
        let flags = if n.value <= 0.375 {
            2
        } else {
            u8::from(n.value <= 0.75)
        };
        for f in 0..flags {
            let at = end - way * f32::from(f) * 3.5;
            self.line((sx, at), (sx + 5.0, at - way * 7.0), 1.1);
        }
    }

    fn rest(&mut self, x: f32, r: &RestItem) {
        let bottom = bottom_step(r.staff);
        let line = |s: &Self, k: i32| s.y(r.staff, bottom + 2 * k);
        let v = r.value;
        if v >= 4.0 - 1e-3 {
            let y = line(self, 3);
            self.page.fill((x - 3.5, y), (7.0, HALF), BLACK);
        } else if v >= 2.0 - 1e-3 {
            let y = line(self, 2) - HALF;
            self.page.fill((x - 3.5, y), (7.0, HALF), BLACK);
        } else if v >= 1.0 - 1e-3 {
            let top = line(self, 3);
            let zig = [
                (-1.5, 0.0),
                (2.0, 0.55),
                (-2.0, 1.1),
                (2.0, 1.7),
                (-0.5, 2.2),
                (-2.0, 2.0),
                (0.7, 2.6),
            ];
            for pair in zig.windows(2) {
                let [a, b] = [pair[0], pair[1]].map(|(dx, dy)| (x + dx, top + dy * SPACE));
                self.line(a, b, 1.0);
            }
        } else {
            let flags = if v <= 0.25 + 1e-3 { 2 } else { 1 };
            let top = line(self, 3) - 0.7;
            let low = top + SPACE * (1.5 + 0.8 * (flags - 1) as f32);
            self.line((x + 2.0, top), (x - 1.3, low), 0.9);
            for f in 0..flags {
                let f = f as f32;
                self.dot((x - 1.7 - f, top + 2.0 + f * 4.0), 1.3);
            }
        }
    }

    fn tie(&mut self, from: f32, to: f32, n: &NoteItem) {
        let y = self.y(n.staff, n.step);
        let dy: f32 = if n.step < bottom_step(n.staff) + 4 {
            4.0
        } else {
            -4.0
        };
        let (a, b) = (from + 4.0, to - 4.0);
        if b <= a {
            return;
        }
        let sag = y + dy * 2.0;
        let start = y + dy * 0.6;
        self.page.curve(
            [
                (a, start),
                (a + (b - a) * 0.25, sag),
                (a + (b - a) * 0.75, sag),
                (b, start),
            ],
            0.8,
            BLACK,
        );
    }
}

/// The score pages of track `t`, on paper of `(width, height)` with `margin` all round; none when
/// it has no notes.
pub(crate) fn pages(p: &Project, t: usize, (width, height, margin): (f32, f32, f32)) -> Vec<Page> {
    let notes = notes(p, t);
    if notes.is_empty() {
        return Vec::new();
    }
    let end = notes
        .iter()
        .map(|n| f64::from(n.start + n.len))
        .fold(0.0, f64::max);
    let bars = ((p.beats_to_bar(end) - 1e-6).ceil().max(1.0) as usize).min(MAX_BARS);
    let starts: Vec<f32> = (0..=bars)
        .map(|b| p.bar_to_beats(b as f64) as f32)
        .collect();
    let fifths = score::fifths(p.key);
    let items = score::layout(&notes, &starts, fifths);

    // Clefs, key and time signature at the start of each system.
    let lead = 42.0 + f32::from(fifths.unsigned_abs()) * 6.0 + 16.0;
    let room = (width - 2.0 * margin - lead).max(60.0);
    let per_system = ((room / MIN_BAR).floor() as usize).clamp(1, 8);
    let bar_width = room / per_system as f32;
    let per_page = (((height - 2.0 * margin - HEADER) / SYSTEM).floor() as usize).max(1);
    let systems = bars.div_ceil(per_system);
    let count = systems.div_ceil(per_page);
    let name = p.tracks.get(t).map_or("", |t| t.name.as_str());

    let mut out = Vec::with_capacity(count);
    for n in 0..count {
        let mut page = Page::new(width, height);
        page.text((margin, margin + 16.0), 16.0, true, BLACK, &p.name);
        let line = format!("{name}    {:.1} bpm", p.tempo);
        page.text((margin, margin + 30.0), 9.0, false, GREY, &line);
        let number = format!("{}/{count}", n + 1);
        let x = width - margin - pdf::text_width(&number, 9.0);
        page.text((x, margin + 30.0), 9.0, false, GREY, &number);
        for (row, system) in (n * per_page..systems).take(per_page).enumerate() {
            let first = system * per_system;
            let last = (first + per_system).min(bars);
            let shown = last - first;
            let mut s = System {
                page: &mut page,
                left: margin,
                right: margin + lead + shown as f32 * bar_width,
                top: margin + HEADER + row as f32 * SYSTEM,
            };
            s.frame(fifths);
            let top = s.y(Staff::Treble, 45) - 8.0;
            s.page
                .text((margin, top), 7.0, false, GREY, &(first + 1).to_string());
            for bar in first..last {
                let x = margin + lead + (bar - first) as f32 * bar_width;
                let sig = p.signature_of_bar(bar as u32);
                let changed = bar > 0 && p.signature_of_bar(bar as u32 - 1) != sig;
                if bar == 0 {
                    s.time_signature(x - 12.0, sig);
                } else if changed {
                    s.time_signature(x + 2.0, sig);
                }
                s.bar_line(x + bar_width);
            }
            // The x of a position in the bar it is in, past a signature written there.
            let x_of = |beat: f32| {
                let bar = starts
                    .partition_point(|b| *b <= beat + 1e-4)
                    .saturating_sub(1)
                    .clamp(first, last.saturating_sub(1));
                let (a, b) = (starts[bar], starts[bar + 1]);
                let inset = if bar > 0
                    && p.signature_of_bar(bar as u32 - 1) != p.signature_of_bar(bar as u32)
                {
                    24.0
                } else {
                    11.0
                };
                let part = ((beat - a) / (b - a).max(1e-3)).clamp(0.0, 1.0);
                margin
                    + lead
                    + (bar - first) as f32 * bar_width
                    + inset
                    + part * (bar_width - inset - 4.0)
            };
            let (from, to) = (starts[first], starts[last]);
            let lo = items.partition_point(|it| it.at() < from - 1e-4);
            for it in items[lo..].iter().take_while(|it| it.at() < to - 1e-4) {
                match it {
                    Item::Note(note) => {
                        s.note(x_of(note.at), note);
                        if let Some(next) = note.tie_to {
                            let end = if next < to { x_of(next) } else { s.right };
                            s.tie(x_of(note.at), end, note);
                        }
                    }
                    // A rest for a whole bar is written in its middle.
                    Item::Rest(rest) if rest.value >= 4.0 => {
                        let bar = starts.partition_point(|b| *b <= rest.at + 1e-4) - 1;
                        let x = margin + lead + (bar - first) as f32 * bar_width;
                        s.rest(x + bar_width / 2.0, rest);
                    }
                    Item::Rest(rest) => s.rest(x_of(rest.at), rest),
                }
            }
        }
        out.push(page);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Region;

    fn song() -> Project {
        let mut p = Project::empty();
        let note = |start, len, pitch| Note {
            start,
            len,
            pitch,
            vel: 100,
            art: 0,
            chan: 0,
        };
        p.tracks[0].regions = vec![Region {
            name: "r".into(),
            start_bar: 1.0,
            len_bars: 40.0,
            notes: vec![
                note(0.0, 1.0, 61),
                note(1.0, 6.0, 40),
                note(8.0, 0.25, 96),
                note(9.5, 0.75, 67),
                note(150.0, 2.0, 60),
            ],
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: Default::default(),
            auto: Default::default(),
            generated: None,
            aria: None,
        }];
        p
    }

    #[test]
    fn a_track_with_notes_is_written_on_as_many_pages_as_it_takes() {
        let p = song();
        assert!(has_notes(&p, 0));
        let pages = pages(&p, 0, (595.0, 842.0, 34.0));
        assert!(pages.len() > 1, "38 bars do not fit on one upright page");
        let text = crate::pdf::tests::check(&crate::pdf::write(&pages, "score"));
        // Note heads and clefs are curves.
        assert!(text.matches(" c S").count() > 10);
        assert!(!text.contains("NaN"));
    }

    #[test]
    fn no_notes_no_pages() {
        let p = Project::empty();
        assert!(!has_notes(&p, 0));
        assert!(pages(&p, 0, (595.0, 842.0, 34.0)).is_empty());
        assert!(pages(&p, 99, (595.0, 842.0, 34.0)).is_empty());
    }
}
