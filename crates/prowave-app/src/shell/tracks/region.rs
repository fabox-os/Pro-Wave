//! A region as the lanes draw it: body and name bar, notes or waveform, Flex markers, fades,
//! outline, and the repeats of a loop.

use gpui::Rgba;
use prowave_document::model::{Generator, Project, Region, TrackKind};
use prowave_engine::FadeCurve;
use prowave_studio::flex_edit;
use prowave_studio::tracks_area::{
    base_color, fake_level, fake_seed, note_step, pitch_range, region_colors, waveform_column,
    RegionColors, RegionState,
};

use super::geometry::Geo;
use crate::shell::canvas::{alpha, colour, Area, Canvas, BLACK, WHITE};

/// The corners of a region.
const ROUND: f32 = 3.0;
/// The outline of a selected region.
const SELECTED_EDGE: Rgba = Rgba {
    r: 176.0 / 255.0,
    g: 200.0 / 255.0,
    b: 72.0 / 255.0,
    a: 1.0,
};
/// The text of a region's name, in points.
const NAME: f32 = 10.5;

/// What the lanes know about a region besides the region itself.
#[derive(Clone, Copy)]
pub(super) struct Drawn {
    pub state: RegionState,
    /// How much taller than usual waveforms are drawn.
    pub wave: f32,
    /// Where the region is drawn: a region dragged to another track is shown there.
    pub area: Area,
}

/// Paints region `r` of track `t`.
pub(super) fn region(c: &mut Canvas, p: &Project, geo: &Geo, (t, r): (usize, usize), d: Drawn) {
    let track = &p.tracks[t];
    let region = &track.regions[r];
    let full = d.area;
    let seen = c.seen();
    if full.intersect(&seen).empty() {
        return;
    }
    let base = base_color(track, region.params.mute, region.params.color);
    let colors = region_colors(base, d.state);
    c.round(full, ROUND, colour(colors.body));
    let head_h = 14.0f32.min(full.h * 0.4);
    let head = Area::new(full.x, full.y, full.w, head_h);
    c.corners(head, [ROUND, ROUND, 0.0, 0.0], colour(colors.head));
    name_bar(c, region, head, &colors);
    let inner = Area::new(
        full.x,
        head.bottom() + 2.0,
        full.w,
        full.bottom() - head.bottom() - 4.0,
    );
    flex_marks(c, region, inner, full);
    contents(c, p, geo, (t, r), inner, &colors, d);
    if region.audio.is_some() || track.kind == TrackKind::Audio {
        fades(c, region, inner, full, p.effective_fades(t, r), geo.ppb);
    }
    border(c, full, d.state);
}

fn name_bar(c: &mut Canvas, region: &Region, head: Area, colors: &RegionColors) {
    let ink = colour(colors.name);
    let mark = region
        .audio
        .as_ref()
        .and_then(|a| a.flex.as_ref())
        .filter(|_| head.w > 90.0)
        .map(|f| {
            let mode = flex_edit::mode_label(f.mode);
            if f.pitch.is_empty() {
                mode.to_string()
            } else {
                format!("{mode} ♪")
            }
        });
    if let Some(generated) = &region.generated {
        if head.w > 44.0 {
            generated_mark(
                c,
                head,
                matches!(generated.source, Generator::Drummer(_)),
                ink,
            );
        }
    }
    if head.w > 8.0 && head.h > 4.0 {
        c.clip(head, |c| {
            let y = head.y + head.h / 2.0;
            c.text(head.x + 5.0, y, NAME, ink, &region.name);
            if let Some(mark) = mark {
                c.text_right(head.right() - 5.0, y, 9.5, ink, &mark);
            }
        });
    }
}

/// A small mark at the right of a region's header that tells a Drummer region (a drum with
/// its sticks) from a Pattern region (a grid of steps).
fn generated_mark(c: &mut Canvas, head: Area, drummer: bool, ink: Rgba) {
    let (x, y) = (head.right() - 10.0, head.y + head.h / 2.0);
    if drummer {
        c.outline(Area::new(x - 4.0, y - 0.75, 8.0, 4.5), 1.0, 1.0, ink);
        c.line(&[(x - 4.0, y - 2.0), (x - 1.0, y - 4.5)], 1.0, ink);
        c.line(&[(x + 4.0, y - 2.0), (x + 1.0, y - 4.5)], 1.0, ink);
    } else {
        for row in 0..2 {
            for col in 0..3 {
                let (cx, cy) = (x + col as f32 * 3.6 - 3.6, y + row as f32 * 3.6 - 1.8);
                c.round(Area::new(cx - 1.3, cy - 1.3, 2.6, 2.6), 0.5, ink);
            }
        }
    }
}

/// A Flex edit's markers over the waveform, placed on the result's length as the pointer is
/// mapped to it.
fn flex_marks(c: &mut Canvas, region: &Region, inner: Area, full: Area) {
    let Some(a) = region.audio.as_ref() else {
        return;
    };
    let Some(f) = &a.flex else {
        return;
    };
    let (from, secs) = flex_edit::shown_span(a);
    let ink = Rgba {
        r: 1.0,
        g: 0.69,
        b: 0.19,
        a: 0.7,
    };
    for m in &f.markers {
        let x = full.x + ((m.dst - from) / secs) as f32 * full.w;
        if x > inner.x && x < inner.right() {
            c.rect(Area::new(x - 0.5, inner.y, 1.0, inner.h), ink);
        }
    }
}

fn contents(
    c: &mut Canvas,
    p: &Project,
    geo: &Geo,
    (t, r): (usize, usize),
    inner: Area,
    colors: &RegionColors,
    d: Drawn,
) {
    let track = &p.tracks[t];
    let region = &track.regions[r];
    if inner.h <= 0.0 {
        return;
    }
    let ink = colour(colors.ink);
    let full = d.area;
    // A sung region (Aria) shows its notes, not the waveform of the voice made from them.
    let sung = track.kind == TrackKind::Aria;
    let recorded = region
        .audio
        .as_ref()
        .filter(|_| !sung)
        .and_then(|a| Some((a, a.peaks.get()?)));
    if let Some((a, peaks)) = recorded {
        let gain = 10f32.powf(region.params.gain_db / 20.0) * d.wave;
        // A piece of a split draws only the part of the file it plays.
        let part = a.peaks_part(peaks);
        peak_columns(
            c,
            inner,
            (full.x, full.w),
            part,
            gain,
            region.params.reverse,
            ink,
        );
    } else if region.audio.is_some() && !sung {
        c.rect(
            Area::new(inner.x, inner.y + inner.h / 2.0 - 0.5, inner.w, 1.0),
            ink,
        );
    } else if track.kind == TrackKind::Audio {
        pseudo_waveform(c, inner, full.x, geo.ppb, ink, fake_seed(t, r));
    } else {
        notes(c, region, inner, full.x, geo.ppb, ink);
    }
}

fn notes(c: &mut Canvas, region: &Region, inner: Area, x0: f32, ppb: f32, ink: Rgba) {
    if region.notes.is_empty() {
        return;
    }
    let (step, mid) = note_step(inner.h, pitch_range(&region.notes));
    let seen = c.seen();
    let (left, right) = (inner.x.max(seen.x), inner.right().min(seen.right()));
    for n in &region.notes {
        let nx = x0 + n.start * ppb;
        if nx > right || nx + n.len * ppb < left {
            continue;
        }
        let ny = inner.y + inner.h / 2.0 - (f32::from(n.pitch) - mid) * step;
        let from = nx.max(inner.x);
        let to = (nx + (n.len * ppb).max(2.0)).min(inner.right());
        c.rect(Area::new(from, ny - 0.75, to - from, 1.5), ink);
    }
}

/// The waveform of a recording: one column a point, only where it shows. `x0` and `full_w` are
/// where the whole part that `peaks` covers lies.
pub(super) fn peak_columns(
    c: &mut Canvas,
    body: Area,
    (x0, full_w): (f32, f32),
    peaks: &[(f32, f32)],
    gain: f32,
    reverse: bool,
    ink: Rgba,
) {
    if peaks.is_empty() || full_w <= 0.0 {
        return;
    }
    let mid = body.y + body.h / 2.0;
    let half = body.h * 0.48;
    let seen = c.seen();
    let mut x = body.x.max(seen.x - 1.0).floor().max(body.x.floor());
    let right = body.right().min(seen.right() + 1.0);
    while x < right {
        let part = ((x - x0) / full_w, (x + 1.0 - x0) / full_w);
        let Some((lo, hi)) = waveform_column(peaks, part, gain, reverse) else {
            break;
        };
        let (top, bottom) = (mid - hi * half, mid - lo * half);
        c.rect(Area::new(x, top, 1.0, (bottom - top).max(0.5)), ink);
        x += 1.0;
    }
}

/// Demo audio tracks without a file get a stable pseudo-waveform.
fn pseudo_waveform(c: &mut Canvas, rect: Area, x0: f32, ppb: f32, ink: Rgba, seed: u32) {
    let mid = rect.y + rect.h / 2.0;
    let seen = c.seen();
    // Start on the same 2-point grid as the region's left edge, so columns do not shimmer.
    let left = rect.x.max(seen.x - 2.0);
    let mut x = x0 + ((left - x0) / 2.0).floor().max(0.0) * 2.0;
    let right = rect.right().min(seen.right() + 1.0);
    while x < right {
        let h = fake_level(seed, (x - x0) / ppb.max(1e-3)) * rect.h * 0.45;
        c.rect(Area::new(x, mid - h, 1.0, 2.0 * h), ink);
        x += 2.0;
    }
}

/// Shades what the region's fades take away: from the region's start up to where the fade in
/// ends, and down to the region's end for the fade out, with the curve's line.
fn fades(
    c: &mut Canvas,
    region: &Region,
    inner: Area,
    full: Area,
    (fin, fout): (f32, f32),
    ppb: f32,
) {
    if fin <= 0.0 && fout <= 0.0 {
        return;
    }
    let shade = alpha(BLACK, 0.43);
    let line = alpha(WHITE, 0.86);
    let curve = |x: f32| match region.params.fade_curve {
        FadeCurve::Linear => x,
        FadeCurve::EqualPower => (x * std::f32::consts::FRAC_PI_2).sin(),
        FadeCurve::SCurve => x * x * (3.0 - 2.0 * x),
    };
    c.clip(full, |c| {
        // `x0` where the fade is silent, `x1` where it reaches full level.
        let mut fade = |x0: f32, x1: f32| {
            const STEPS: usize = 16;
            let points: Vec<(f32, f32)> = (0..=STEPS)
                .map(|k| {
                    let t = k as f32 / STEPS as f32;
                    (x0 + (x1 - x0) * t, inner.bottom() - curve(t) * inner.h)
                })
                .collect();
            let mut area = points.clone();
            area.push((x1, inner.y));
            area.push((x0, inner.y));
            c.polygon(&area, shade);
            c.line(&points, 1.2, line);
        };
        if fin > 0.0 {
            fade(full.x, full.x + fin * ppb);
        }
        if fout > 0.0 {
            fade(full.right(), full.right() - fout * ppb);
        }
    });
}

fn border(c: &mut Canvas, full: Area, state: RegionState) {
    let border = if state.recording {
        Rgba {
            r: 120.0 / 255.0,
            g: 22.0 / 255.0,
            b: 22.0 / 255.0,
            a: 1.0,
        }
    } else if state.selected {
        SELECTED_EDGE
    } else if state.silenced {
        Rgba {
            r: 68.0 / 255.0,
            g: 68.0 / 255.0,
            b: 68.0 / 255.0,
            a: 1.0,
        }
    } else {
        alpha(BLACK, 0.43)
    };
    if state.selected && !state.recording {
        // Logic outlines a selected region in yellow-green with a dark line around it.
        let around = Area::new(full.x - 1.0, full.y - 1.0, full.w + 2.0, full.h + 2.0);
        c.outline(around, ROUND + 1.0, 1.0, alpha(BLACK, 0.86));
    }
    c.outline(full, ROUND, 1.0, border);
}

/// The shading of a loop's repeats and a mark where each repeat begins: a seam down the
/// region's height with a notch at the top.
pub(super) fn repeats(c: &mut Canvas, p: &Project, geo: &Geo, (t, r): (usize, usize), full: Area) {
    let region = &p.tracks[t].regions[r];
    let repeats = p.loop_repeats(region);
    if repeats.is_empty() {
        return;
    }
    let from = geo.x_of(p.region_end_beats(region));
    let to = geo.x_of(p.region_loop_end_beats(region));
    let shade = Area::new(from, full.y, to - from, full.h);
    c.round(shade, 2.0, alpha(WHITE, 0.055));
    let ink = alpha(WHITE, 0.94);
    let seen = c.seen();
    for &(start, _) in &repeats {
        let x = geo.x_of(start);
        if x + 6.0 < seen.x || x > seen.right() {
            continue;
        }
        c.rect(Area::new(x - 0.75, full.y, 1.5, full.h), ink);
        c.polygon(&[(x, full.y), (x + 5.0, full.y), (x, full.y + 5.0)], ink);
    }
    c.outline(shade, 2.0, 1.0, alpha(WHITE, 0.24));
}
