//! Take folders and inactive track alternatives, as the lanes draw them.

use gpui::Rgba;
use prowave_document::i18n::trf;
use prowave_document::model::{Project, TakeFolder};
use prowave_studio::tracks_area::{
    base_color, note_step, pitch_range, region_colors, RegionState, FOLDER_HEAD_H, FOLDER_YELLOW,
};

use super::geometry::Geo;
use super::region::peak_columns;
use crate::shell::canvas::{alpha, colour, Area, Canvas, BLACK, WHITE};

const ROUND: f32 = 4.0;
/// The outline of a selected folder.
const SELECTED_EDGE: Rgba = Rgba {
    r: 176.0 / 255.0,
    g: 200.0 / 255.0,
    b: 72.0 / 255.0,
    a: 1.0,
};

fn grey(level: u8) -> Rgba {
    let v = f32::from(level) / 255.0;
    Rgba {
        r: v,
        g: v,
        b: v,
        a: 1.0,
    }
}

/// Notes as short lines, from `x0` (where the region starts) within `inner`.
fn note_lines<'a>(
    c: &mut Canvas,
    inner: Area,
    x0: f32,
    ppb: f32,
    notes: impl Iterator<Item = &'a prowave_document::model::Note>,
    range: (f32, f32),
    ink: Rgba,
) {
    let (step, mid) = note_step(inner.h, range);
    for n in notes {
        let nx = x0 + n.start * ppb;
        let ny = inner.y + inner.h / 2.0 - (f32::from(n.pitch) - mid) * step;
        let from = nx.max(inner.x);
        let to = (nx + (n.len * ppb).max(2.0)).min(inner.right());
        if to > from {
            c.rect(Area::new(from, ny - 0.75, to - from, 1.5), ink);
        }
    }
}

/// The sound of audio take `take` between the folder's beats `range`, inside `body`. `whole`
/// is where the folder starts and how wide it is.
fn take_wave(
    c: &mut Canvas,
    body: Area,
    (x0, width): (f32, f32),
    folder: &TakeFolder,
    take: usize,
    range: (f32, f32),
    ink: Rgba,
) {
    let audio = folder.takes.get(take).and_then(|t| t.audio.as_ref());
    let Some(peaks) = audio.and_then(|a| a.peaks.get()) else {
        return;
    };
    let px = width / folder.len.max(1e-3);
    let from = (x0 + range.0 * px).max(body.x);
    let to = (x0 + range.1 * px).min(body.right());
    if to > from {
        let part = Area::new(from, body.y, to - from, body.h);
        peak_columns(c, part, (x0, width), peaks, 1.0, false, ink);
    }
}

/// A take folder as Logic draws it: a yellow header with the name and a triangle, and under it
/// the comp, the stretches of the takes that play, side by side with thin lines between.
/// Opened, a row for each take follows, the stretches the comp uses lit in the region colour.
pub(super) fn folder(
    c: &mut Canvas,
    p: &Project,
    geo: &Geo,
    (t, r): (usize, usize),
    full: Area,
    selected: bool,
    silenced: bool,
) {
    let track = &p.tracks[t];
    let region = &track.regions[r];
    let Some(folder) = &region.folder else {
        return;
    };
    let ppb = geo.ppb;
    let base = base_color(track, region.params.mute, region.params.color);
    let state = RegionState {
        // A silenced folder is not lit by being selected.
        selected: selected && !silenced,
        recording: false,
        silenced,
    };
    let colors = region_colors(base, state);
    let (fill, ink) = (colour(colors.body), colour(colors.ink));
    let head_h = FOLDER_HEAD_H.min(full.h * 0.4);
    let body = Area::new(full.x, full.y + head_h, full.w, full.h - head_h);
    // The comp: one block per stretch, rounded at the ends of the folder only.
    let last = folder.comp.len().saturating_sub(1);
    for (i, seg) in folder.comp.iter().enumerate() {
        let x0 = (full.x + seg.start * ppb).max(full.x);
        let x1 = (full.x + seg.end * ppb).min(full.right());
        if x1 <= x0 {
            continue;
        }
        let radius = [
            0.0,
            0.0,
            if i == last { ROUND } else { 0.0 },
            if i == 0 { ROUND } else { 0.0 },
        ];
        c.corners(Area::new(x0, body.y, x1 - x0, body.h), radius, fill);
    }
    // The header.
    let head = Area::new(full.x, full.y, full.w, head_h);
    let head_fill = if silenced {
        grey(0x70)
    } else {
        colour(FOLDER_YELLOW)
    };
    c.corners(head, [ROUND, ROUND, 0.0, 0.0], head_fill);
    let dark = Rgba {
        r: 40.0 / 255.0,
        g: 30.0 / 255.0,
        b: 0.0,
        a: 1.0,
    };
    // The triangle: pointing right when closed, down when opened.
    let (cx, cy) = (full.x + 8.0, head.y + head.h / 2.0);
    let triangle = if folder.open {
        [(cx - 3.5, cy - 2.0), (cx + 3.5, cy - 2.0), (cx, cy + 3.0)]
    } else {
        [(cx - 2.0, cy - 3.5), (cx - 2.0, cy + 3.5), (cx + 3.0, cy)]
    };
    c.polygon(&triangle, dark);
    c.clip(head, |c| {
        c.text(head.x + 16.0, cy, 10.5, dark, &region.name);
    });
    // Where one stretch gives way to the next: a notch in the header and a line below it.
    for seg in folder.comp.iter().skip(1) {
        let x = full.x + seg.start * ppb;
        if x <= full.x || x >= full.right() {
            continue;
        }
        c.rect(Area::new(x - 0.5, head.bottom() - 4.0, 1.0, 4.0), dark);
        c.rect(Area::new(x - 0.5, body.y, 1.0, body.h), alpha(BLACK, 0.59));
    }
    // What the comp plays.
    let range = pitch_range(&region.notes);
    let inner = Area::new(body.x, body.y + 2.0, body.w, body.h - 4.0);
    note_lines(c, inner, full.x, ppb, region.notes.iter(), range, ink);
    // Audio takes: each stretch of the comp shows its take's sound.
    let whole = (full.x, folder.len * ppb);
    for seg in &folder.comp {
        take_wave(c, inner, whole, folder, seg.take, (seg.start, seg.end), ink);
    }
    let border = if selected {
        SELECTED_EDGE
    } else {
        alpha(BLACK, 0.43)
    };
    c.outline(full, ROUND, 1.0, border);
    if !folder.open {
        return;
    }
    // The takes, newest on top.
    for (k, take) in folder.takes.iter().enumerate() {
        let row = Geo::take_row(full, folder.takes.len(), k);
        c.round(row, 3.0, grey(0x3a));
        let row_inner = Area::new(row.x, row.y + 2.0, row.w, row.h - 4.0);
        let range = pitch_range(&take.notes);
        // The stretches of this take that the comp plays are lit.
        for seg in folder.comp.iter().filter(|s| s.take == k) {
            let x0 = (full.x + seg.start * ppb).max(full.x);
            let x1 = (full.x + seg.end * ppb).min(full.right());
            if x1 > x0 {
                c.round(Area::new(x0, row.y, x1 - x0, row.h), 3.0, fill);
            }
        }
        let used = |start: f32| {
            folder
                .comp
                .iter()
                .any(|s| s.take == k && start >= s.start && start < s.end)
        };
        let lit = take.notes.iter().filter(|n| used(n.start));
        note_lines(c, row_inner, full.x, ppb, lit, range, ink);
        let unlit = take.notes.iter().filter(|n| !used(n.start));
        note_lines(c, row_inner, full.x, ppb, unlit, range, grey(0x86));
        take_wave(
            c,
            row_inner,
            whole,
            folder,
            k,
            (0.0, folder.len),
            grey(0x86),
        );
        for seg in folder.comp.iter().filter(|s| s.take == k) {
            take_wave(c, row_inner, whole, folder, k, (seg.start, seg.end), ink);
        }
        let name = trf("Take {}", &[&(k + 1)]);
        c.text(row.x + 5.0, row.y + 7.0, 9.5, alpha(WHITE, 0.78), &name);
    }
}

/// The lanes of track `t`'s inactive alternatives, at the bottom of its row.
pub(super) fn alternatives(c: &mut Canvas, p: &Project, geo: &Geo, t: usize) {
    let track = &p.tracks[t];
    if !track.extra.show_alternatives {
        return;
    }
    let seen = c.seen();
    for (k, version) in track.extra.alternatives.iter().enumerate() {
        let lane = geo.alternative(p, t, k, seen.right());
        if lane.intersect(&seen).empty() {
            continue;
        }
        c.rect(lane, alpha(BLACK, 0.24));
        for r in &version.regions {
            let start = p.region_start_beats(r);
            let x = geo.x_of(start);
            let width = geo.x_of(start + p.region_len_beats(r)) - x;
            let full = Area::new(x, lane.y + 2.0, width, lane.h - 3.0);
            if full.intersect(&seen).empty() {
                continue;
            }
            c.round(full, 3.0, alpha(colour(track.color), 0.45));
            c.outline(full, 3.0, 1.0, grey(0x70));
            note_lines(
                c,
                full,
                full.x,
                geo.ppb,
                r.notes.iter(),
                (36.0, 96.0),
                WHITE,
            );
        }
        let name = trf("Alternative {}", &[&version.name]);
        c.text(seen.x + 6.0, lane.y + lane.h / 2.0, 11.0, grey(0xd0), &name);
    }
}
