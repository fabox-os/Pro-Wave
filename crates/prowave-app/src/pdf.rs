//! A small PDF writer for File > Print: pages of lines, curves, boxes and text in Helvetica,
//! the font every PDF reader has. Text is written in the Windows-1252 set; other characters
//! come out as `?`. Positions are in points from the top left of the page.
use std::fmt::Write;

/// Red, green and blue, 0..=255.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Rgb(pub u8, pub u8, pub u8);

pub(crate) const BLACK: Rgb = Rgb(0, 0, 0);
pub(crate) const GREY: Rgb = Rgb(0x90, 0x90, 0x90);

pub(crate) struct Page {
    pub width: f32,
    pub height: f32,
    ops: String,
}

/// A number as PDF writes it (never "NaN" or an exponent).
fn n(v: f32) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    format!("{:.2}", v.clamp(-32_000.0, 32_000.0))
}

fn colour(c: Rgb) -> String {
    let part = |v: u8| n(f32::from(v) / 255.0);
    format!("{} {} {}", part(c.0), part(c.1), part(c.2))
}

/// The byte of `c` in Windows-1252.
fn win_ansi(c: char) -> u8 {
    match c {
        ' '..='~' | '\u{a0}'..='\u{ff}' => c as u8,
        '€' => 0x80,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '…' => 0x85,
        'Œ' => 0x8c,
        'œ' => 0x9c,
        _ => b'?',
    }
}

/// `text` as a PDF literal string.
fn literal(text: &str) -> String {
    let mut out = String::from("(");
    for c in text.chars() {
        match win_ansi(c) {
            b @ (b'(' | b')' | b'\\') => {
                out.push('\\');
                out.push(b as char);
            }
            b @ b' '..=b'~' => out.push(b as char),
            b => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out.push(')');
    out
}

/// About how wide `text` is at `size` (Helvetica averages just over half the size a letter).
pub(crate) fn text_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.55
}

/// `text` cut short, with "…", so that it fits in `width`.
pub(crate) fn fit(text: &str, size: f32, width: f32) -> String {
    let room = (width / (size * 0.55)).floor().max(0.0) as usize;
    if text.chars().count() <= room {
        return text.to_string();
    }
    if room < 2 {
        return String::new();
    }
    text.chars().take(room - 1).chain(['…']).collect()
}

impl Page {
    pub(crate) fn new(width: f32, height: f32) -> Self {
        Self {
            width,
            height,
            ops: String::new(),
        }
    }

    fn point(&self, (x, y): (f32, f32)) -> String {
        format!("{} {}", n(x), n(self.height - y))
    }

    pub(crate) fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, c: Rgb) {
        let (a, b) = (self.point(from), self.point(to));
        let _ = writeln!(self.ops, "{} RG {} w {a} m {b} l S", colour(c), n(width));
    }

    /// A box with its top left corner at `at`, filled.
    pub(crate) fn fill(&mut self, at: (f32, f32), size: (f32, f32), c: Rgb) {
        let low = self.point((at.0, at.1 + size.1));
        let _ = writeln!(
            self.ops,
            "{} rg {low} {} {} re f",
            colour(c),
            n(size.0),
            n(size.1)
        );
    }

    /// The outline of a box.
    pub(crate) fn outline(&mut self, at: (f32, f32), size: (f32, f32), width: f32, c: Rgb) {
        let low = self.point((at.0, at.1 + size.1));
        let _ = writeln!(
            self.ops,
            "{} RG {} w {low} {} {} re S",
            colour(c),
            n(width),
            n(size.0),
            n(size.1)
        );
    }

    /// A cubic Bézier curve, stroked.
    pub(crate) fn curve(&mut self, p: [(f32, f32); 4], width: f32, c: Rgb) {
        let [a, b, d, e] = p.map(|q| self.point(q));
        let _ = writeln!(
            self.ops,
            "{} RG {} w 1 J {a} m {b} {d} {e} c S",
            colour(c),
            n(width)
        );
    }

    /// An ellipse tilted by `tilt` radians: a note head (filled or not) or a dot.
    pub(crate) fn ellipse(
        &mut self,
        centre: (f32, f32),
        radii: (f32, f32),
        tilt: f32,
        filled: bool,
    ) {
        // Four Bézier quarters.
        const K: f32 = 0.5523;
        let (sin, cos) = tilt.sin_cos();
        let at = |x: f32, y: f32| {
            let (x, y) = (x * radii.0, y * radii.1);
            (centre.0 + x * cos + y * sin, centre.1 - x * sin + y * cos)
        };
        let quarters = [
            [(1.0, K), (K, 1.0), (0.0, 1.0)],
            [(-K, 1.0), (-1.0, K), (-1.0, 0.0)],
            [(-1.0, -K), (-K, -1.0), (0.0, -1.0)],
            [(K, -1.0), (1.0, -K), (1.0, 0.0)],
        ];
        let mut path = format!("{} m", self.point(at(1.0, 0.0)));
        for q in quarters {
            let [a, b, c] = q.map(|(x, y)| self.point(at(x, y)));
            let _ = write!(path, " {a} {b} {c} c");
        }
        let paint = if filled { "0 0 0 rg" } else { "0 0 0 RG 0.9 w" };
        let _ = writeln!(
            self.ops,
            "{paint} {path} {}",
            if filled { "f" } else { "s" }
        );
    }

    /// `text` with its baseline starting at `at`.
    pub(crate) fn text(&mut self, at: (f32, f32), size: f32, bold: bool, c: Rgb, text: &str) {
        let font = if bold { "F2" } else { "F1" };
        let _ = writeln!(
            self.ops,
            "{} rg BT /{font} {} Tf {} Td {} Tj ET",
            colour(c),
            n(size),
            self.point(at),
            literal(text)
        );
    }
}

/// The PDF file of `pages`, with `title` as the document's title.
pub(crate) fn write(pages: &[Page], title: &str) -> Vec<u8> {
    // Objects: 1 catalog, 2 page tree, 3 and 4 fonts, 5 information, then each page and its
    // content.
    let mut objects: Vec<String> = Vec::new();
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 6 + 2 * i))
        .collect();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objects.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        pages.len()
    ));
    for font in ["Helvetica", "Helvetica-Bold"] {
        objects.push(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /{font} /Encoding /WinAnsiEncoding >>"
        ));
    }
    objects.push(format!(
        "<< /Title {} /Producer (Pro Wave) >>",
        literal(title)
    ));
    for (i, page) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents {} 0 R \
             /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> >>",
            n(page.width),
            n(page.height),
            7 + 2 * i
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            page.ops.len(),
            page.ops
        ));
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let table = out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        let _ = writeln!(tail, "{offset:010} 00000 n ");
    }
    let _ = write!(
        tail,
        "trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{table}\n%%EOF\n",
        objects.len() + 1
    );
    out.extend_from_slice(tail.as_bytes());
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    /// Checks the cross-reference table points at the objects, and returns the text.
    pub(crate) fn check(pdf: &[u8]) -> String {
        let text = String::from_utf8_lossy(pdf).into_owned();
        assert!(pdf.starts_with(b"%PDF-1.4") && text.ends_with("%%EOF\n"));
        let table: usize = text
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(pdf[table..].starts_with(b"xref"));
        let mut lines = std::str::from_utf8(&pdf[table..]).unwrap().lines().skip(1);
        let count: usize = lines
            .next()
            .unwrap()
            .split(' ')
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        for (i, line) in lines.skip(1).take(count - 1).enumerate() {
            let at: usize = line[..10].parse().unwrap();
            let head = format!("{} 0 obj", i + 1);
            assert!(pdf[at..].starts_with(head.as_bytes()), "object {}", i + 1);
        }
        text
    }

    #[test]
    fn a_document_has_its_pages_and_a_table_that_points_at_them() {
        let mut page = Page::new(595.0, 842.0);
        page.text((10.0, 20.0), 12.0, true, BLACK, "Été (v\\2) – 日本");
        page.line((0.0, 0.0), (10.0, f32::NAN), 1.0, GREY);
        page.ellipse((50.0, 50.0), (4.0, 3.0), 0.4, true);
        page.curve([(0.0, 0.0), (1.0, 1.0), (2.0, 1.0), (3.0, 0.0)], 1.0, BLACK);
        let pdf = write(&[page, Page::new(10.0, 10.0)], "Song");
        let text = check(&pdf);
        assert!(text.contains("/Count 2"));
        assert!(text.contains(r"(\311t\351 \(v\\2\) \226 ??)"), "{text}");
        assert!(!text.contains("NaN"));
    }

    #[test]
    fn long_text_is_cut_to_the_room_there_is() {
        assert_eq!(fit("Drums", 10.0, 100.0), "Drums");
        assert_eq!(fit("A very long track name", 10.0, 33.0), "A ver…");
        assert_eq!(fit("Drums", 10.0, 2.0), "");
    }
}
