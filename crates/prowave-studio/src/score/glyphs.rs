//! The Score's glyphs: accidentals, rests, ties, clefs, staves and page rulers.
use super::layout::{signature_steps, Accidental, NoteItem, RestItem, EPS};
use super::marks::{Align, Ink, Marks, Shape};
use super::systems::{Frame, System, BASS_CLEF, TREBLE_CLEF};
use super::view::{Project, Staves, RULER_H};
use super::{Staff, BAR_GAP, HALF, SPACE};
use crate::i18n::trf;
use crate::model::Forced;
use crate::piano_roll::Area;
use crate::score_engrave::{bottom_step, Prim};

pub fn accidental(m: &mut Marks, lay: &Staves, x: f32, n: &NoteItem) {
    let y = lay.y(n.staff, n.step);
    match n.accidental {
        Some(Accidental::Sharp) => sharp(m, (x - 13.0, y)),
        Some(Accidental::Flat) => flat(m, (x - 12.0, y)),
        Some(Accidental::Natural) => natural(m, (x - 12.0, y)),
        None => {}
    }
}

/// A shape of the engraving.
pub fn shape(m: &mut Marks, shape: Prim) {
    match shape {
        Prim::Head { at, filled } => m.add(
            Shape::Oval {
                at,
                rx: 5.6,
                ry: 4.2,
                stroke: (!filled).then_some(1.6),
            },
            Ink::Note,
        ),
        Prim::Ledger { from, to } => m.line(from, to, 1.0, Ink::Staff),
        Prim::Stem { from, to } => m.line(from, to, 1.2, Ink::Note),
        Prim::Flag { from, to } => m.line(from, to, 1.6, Ink::Note),
        Prim::Beam {
            from,
            to,
            thickness,
        } => m.line(from, to, thickness, Ink::Note),
        Prim::Dot { at } => m.dot(at, 1.6),
    }
}

/// A curved line between two notes of the same pitch.
pub fn tie(m: &mut Marks, lay: &Staves, x0: f32, x1: f32, n: &NoteItem) {
    let y = lay.y(n.staff, n.step);
    // Opposite the stem, so it stays clear of it.
    let below = match n.score.tie {
        Forced::Up => false,
        Forced::Down => true,
        Forced::Auto => n.step < bottom_step(n.staff) + 4,
    };
    let dy = if below { 6.0 } else { -6.0 };
    let (a, b) = ((x0 + 6.0, y + dy * 0.6), (x1 - 6.0, y + dy * 0.6));
    if b.0 <= a.0 {
        return;
    }
    let sag = dy * 1.4;
    m.curve(
        [
            a,
            (a.0 + (b.0 - a.0) * 0.25, a.1 + sag),
            (a.0 + (b.0 - a.0) * 0.75, a.1 + sag),
            b,
        ],
        1.3,
    );
}

pub fn rest(m: &mut Marks, lay: &Staves, x: f32, r: &RestItem) {
    let bottom = bottom_step(r.staff);
    let line = |k: i32| lay.y(r.staff, bottom + 2 * k); // line 0 (bottom) .. 4 (top)
    let v = r.value;
    if v >= 4.0 - 1e-3 {
        // A whole rest hangs from the fourth line.
        m.add(
            Shape::Rect(Area::new(x - 5.0, line(3), 10.0, HALF)),
            Ink::Note,
        );
    } else if v >= 2.0 - 1e-3 {
        // A half rest sits on the middle line.
        m.add(
            Shape::Rect(Area::new(x - 5.0, line(2) - HALF, 10.0, HALF)),
            Ink::Note,
        );
    } else if v >= 1.0 - 1e-3 {
        // A quarter rest: a zigzag down the middle of the staff.
        let top = line(3);
        let points = [
            (x - 2.0, top),
            (x + 3.0, top + SPACE * 0.55),
            (x - 3.0, top + SPACE * 1.1),
            (x + 3.0, top + SPACE * 1.7),
            (x - 1.0, top + SPACE * 2.2),
            (x - 3.0, top + SPACE * 2.0),
            (x + 1.0, top + SPACE * 2.6),
        ];
        m.add(
            Shape::Polyline {
                points: points.to_vec(),
                width: 1.6,
            },
            Ink::Note,
        );
    } else {
        // Eighth and sixteenth rests: a slanted stroke with a dot for each flag.
        let flags = if v <= 0.25 + 1e-3 { 2 } else { 1 };
        let top = line(3) - 1.0;
        m.line(
            (x + 3.0, top),
            (x - 2.0, top + SPACE * (1.5 + 0.8 * (flags - 1) as f32)),
            1.3,
            Ink::Note,
        );
        for f in 0..flags {
            m.dot((x - 2.5 - f as f32 * 1.5, top + 3.0 + f as f32 * 6.0), 1.9);
        }
    }
}

/// A sharp sign centred at `(x, y)`.
pub fn sharp(m: &mut Marks, (x, y): (f32, f32)) {
    for dx in [-1.8, 1.8] {
        m.line((x + dx, y - 6.0), (x + dx, y + 6.0), 1.1, Ink::Note);
    }
    for dy in [-1.8, 1.8] {
        m.line(
            (x - 4.0, y + dy + 1.0),
            (x + 4.0, y + dy - 1.0),
            2.0,
            Ink::Note,
        );
    }
}

/// A flat sign centred at `(x, y)`: a stem and a belly.
pub fn flat(m: &mut Marks, (x, y): (f32, f32)) {
    m.line((x - 2.0, y - 7.0), (x - 2.0, y + 3.5), 1.2, Ink::Note);
    m.curve(
        [
            (x - 2.0, y + 3.5),
            (x + 5.5, y + 0.5),
            (x + 4.5, y - 4.5),
            (x - 2.0, y - 1.0),
        ],
        1.2,
    );
}

/// A natural sign centred at `(x, y)`.
pub fn natural(m: &mut Marks, (x, y): (f32, f32)) {
    m.line((x - 2.5, y - 7.0), (x - 2.5, y + 3.0), 1.1, Ink::Note);
    m.line((x + 2.5, y - 3.0), (x + 2.5, y + 7.0), 1.1, Ink::Note);
    m.line((x - 2.5, y + 3.0), (x + 2.5, y + 1.5), 2.0, Ink::Note);
    m.line((x - 2.5, y - 1.5), (x + 2.5, y - 3.0), 2.0, Ink::Note);
}

/// The treble clef, curled round the G line, which is where `at` is.
pub fn treble_clef(m: &mut Marks, at: (f32, f32)) {
    let p = |(x, y): (f32, f32)| (at.0 + x * SPACE, at.1 + y * SPACE);
    for points in TREBLE_CLEF {
        m.curve(points.map(p), 1.8);
    }
    m.dot(p(TREBLE_CLEF[0][0]), 1.8);
}

/// The bass clef, with its dot on the F line, which is where `at` is.
pub fn bass_clef(m: &mut Marks, at: (f32, f32)) {
    let p = |(x, y): (f32, f32)| (at.0 + x * SPACE, at.1 + y * SPACE);
    m.dot(p((-0.7, 0.0)), 0.62 * SPACE);
    for points in BASS_CLEF {
        m.curve(points.map(p), 1.9);
    }
    for dy in [-0.65, 0.65] {
        m.dot(p((2.45, dy)), 0.28 * SPACE);
    }
}

/// A thin ruler at the head of each page in view, with its number.
pub fn page_rulers(m: &mut Marks, body: Area, pages: usize, page_h: f32, scroll_y: f32) {
    for page in 0..pages {
        let top = body.y + page as f32 * (page_h + super::view::PAGE_GAP) - scroll_y;
        if top > body.bottom() || top + RULER_H < body.y {
            continue;
        }
        let ruler = Area::new(body.x, top, body.w, RULER_H);
        m.add(Shape::Rect(ruler), Ink::Ruler);
        let mut x = ruler.x + 10.0;
        let mut k = 0;
        while x < ruler.right() {
            let h = if k % 5 == 0 { 7.0 } else { 3.5 };
            m.line(
                (x, ruler.bottom() - h),
                (x, ruler.bottom()),
                1.0,
                Ink::RulerTick,
            );
            x += 10.0;
            k += 1;
        }
        m.text(
            (ruler.right() - 8.0, ruler.y + RULER_H / 2.0),
            Align::RightCenter,
            10.0,
            trf("Page {} of {}", &[&(page + 1), &pages]),
            Ink::RulerText,
        );
    }
}

/// The staves of one lane of one system with their clefs, signatures and bar lines.
pub fn staves(m: &mut Marks, p: &Project, f: &Frame, sys: &System, lay: &Staves, bars: &[f32]) {
    m.clipped = false;
    let right = if sys.scroll {
        f.body.right()
    } else {
        (f.x_of(sys, sys.to) - BAR_GAP + 2.0).min(f.body.right())
    };
    let first = p.beats_to_bar(f.origin).floor().max(0.0) as u32;
    let bar = bars
        .partition_point(|b| *b <= sys.from + EPS)
        .saturating_sub(1);
    let (num, den) = p.signature_of_bar(first + bar as u32);
    for (staff, bottom) in [
        (Staff::Treble, lay.treble_bottom),
        (Staff::Bass, lay.bass_bottom),
    ] {
        for k in 0..5 {
            let y = bottom - k as f32 * SPACE;
            m.line((f.body.x + 6.0, y), (right, y), 1.0, Ink::Staff);
        }
        match staff {
            Staff::Treble => treble_clef(m, (f.body.x + 24.0, lay.y(staff, 39))),
            Staff::Bass => bass_clef(m, (f.body.x + 24.0, lay.y(staff, 33))),
        }
        // The signatures do not scroll: they stay at the left of the staff.
        let sig_x = sys.left + 6.0;
        for (i, step) in signature_steps(f.fifths, staff).into_iter().enumerate() {
            let at = (sig_x + i as f32 * 9.0, lay.y(staff, step));
            if f.fifths > 0 {
                sharp(m, at);
            } else {
                flat(m, at);
            }
        }
        let tx = sig_x + f.fifths.unsigned_abs() as f32 * 9.0 + 12.0;
        for (text, y) in [
            (num.to_string(), bottom - 3.0 * SPACE),
            (den.to_string(), bottom - SPACE),
        ] {
            m.text((tx, y), Align::Center, 17.0, text, Ink::Note);
        }
    }
    m.line(
        (f.body.x + 6.0, lay.treble_bottom - 4.0 * SPACE),
        (f.body.x + 6.0, lay.bass_bottom),
        2.0,
        Ink::Staff,
    );
    m.clipped = true;
    for (i, &b) in bars.iter().enumerate().take(bars.len().saturating_sub(1)) {
        if b < sys.from - EPS || b > sys.to - EPS {
            continue;
        }
        // A bar line stands clear of the notes of its first beat.
        let x = f.x_of(sys, b) - BAR_GAP;
        if x < sys.left - 2.0 || x > f.body.right() + 2.0 {
            continue;
        }
        for (top, bottom) in [
            (lay.treble_bottom - 4.0 * SPACE, lay.treble_bottom),
            (lay.bass_bottom - 4.0 * SPACE, lay.bass_bottom),
        ] {
            m.line((x, top), (x, bottom), 1.0, Ink::Staff);
        }
        m.text(
            (x + 3.0, lay.treble_bottom - 4.0 * SPACE - 14.0),
            Align::LeftCenter,
            10.0,
            format!("{}", i + 1),
            Ink::Dim,
        );
    }
}
