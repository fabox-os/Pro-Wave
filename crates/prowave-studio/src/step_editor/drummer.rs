//! What the Drummer Editor's controls and pad do with a Drummer region, and where its lanes
//! show what it plays.
use crate::model::{Generator, Project, TrackKind};
use crate::pattern::{part_of, parts, DrumStyle, DrummerParams};
use crate::piano_roll::Area;

/// The settings of the Drummer region `(ti, ri)`.
pub fn drummer_of(p: &Project, (ti, ri): (usize, usize)) -> Option<DrummerParams> {
    let region = p.tracks.get(ti)?.regions.get(ri)?;
    match region.generated.as_ref().map(|g| &g.source) {
        Some(Generator::Drummer(d)) => Some(d.clone()),
        _ => None,
    }
}

/// Gives the region the settings `d` and makes its notes again.
pub fn commit(p: &mut Project, (ti, ri): (usize, usize), mut d: DrummerParams) {
    d.tidy();
    let region = p.tracks.get_mut(ti).and_then(|t| t.regions.get_mut(ri));
    if let Some(g) = region.and_then(|r| r.generated.as_mut()) {
        g.source = Generator::Drummer(d);
    }
    p.regenerate(ti, ri);
}

/// The style menu: a style brings its own swing.
pub fn set_style(d: &mut DrummerParams, style: DrumStyle) {
    d.style = style;
    d.swing = style.default_swing();
}

/// New Variation.
pub fn new_variation(d: &mut DrummerParams) {
    d.seed = d.seed.wrapping_add(1);
}

/// A piece of the kit switched on or off.
pub fn toggle_part(d: &mut DrummerParams, part: u8) {
    d.parts ^= part;
}

/// The names of the tracks a Drummer on track `ti` can follow.
pub fn followable(p: &Project, ti: usize) -> Vec<String> {
    p.tracks
        .iter()
        .enumerate()
        .filter(|(i, t)| *i != ti && t.kind.has_regions() && t.kind != TrackKind::Audio)
        .map(|(_, t)| t.name.clone())
        .collect()
}

/// The busyness (across) and loudness (up) of a point of the pad, `x` and `y` being its
/// distances from the pad's left and top edges in parts of its size.
pub fn pad_values(x: f32, y: f32) -> (u8, u8) {
    let x = x.clamp(0.0, 1.0);
    let y = 1.0 - y.clamp(0.0, 1.0);
    ((x * 100.0).round() as u8, (y * 100.0).round() as u8)
}

/// Sets the pad to the point `(x, y)`, as [`pad_values`] takes it. Returns whether it moved.
pub fn set_pad(d: &mut DrummerParams, x: f32, y: f32) -> bool {
    let (c, l) = pad_values(x, y);
    if (c, l) == (d.complexity, d.loudness) {
        return false;
    }
    (d.complexity, d.loudness) = (c, l);
    true
}

/// The lanes of what a Drummer plays, one for each piece of the kit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lanes {
    /// Each piece and the lane it has.
    pub lanes: Vec<(u8, Area)>,
    /// The bar lines, from the top of the first lane to the bottom of the last.
    pub bars: Vec<f32>,
    /// The notes in view, with their velocities.
    pub notes: Vec<(Area, u8)>,
    pub playhead: Option<f32>,
    pub bottom: f32,
}

/// The lanes of region `(ti, ri)` in `area`, their names taking `name_w` of it.
pub fn lanes(p: &Project, (ti, ri): (usize, usize), area: Area, name_w: f32) -> Lanes {
    let region = &p.tracks[ti].regions[ri];
    let origin = p.region_start_beats(region);
    let len_beats = p.region_len_beats(region);
    let lane_h = ((area.h - 12.0) / parts::LIST.len() as f32).clamp(18.0, 40.0);
    let grid_left = area.x + name_w;
    let beat_px = ((area.right() - grid_left - 12.0) / len_beats.max(1.0) as f32).max(1.0);
    let lanes = parts::LIST
        .into_iter()
        .enumerate()
        .map(|(i, part)| {
            let at = Area::new(
                area.x,
                area.y + i as f32 * lane_h,
                area.w - 8.0,
                lane_h - 2.0,
            );
            (part, at)
        })
        .collect();
    let bars = p
        .bars_in(origin, origin + len_beats)
        .iter()
        .map(|bar| grid_left + ((bar.start - origin) as f32) * beat_px)
        .collect();
    let notes = region
        .notes
        .iter()
        .filter_map(|n| {
            let i = parts::LIST
                .into_iter()
                .position(|x| x == part_of(n.pitch))?;
            let x = grid_left + n.start * beat_px;
            if x > area.right() || x < grid_left - 8.0 {
                return None;
            }
            let bottom = area.y + i as f32 * lane_h + lane_h - 4.0;
            let h = ((lane_h - 6.0) * f32::from(n.vel) / 127.0).max(3.0);
            let w = (n.len * beat_px).clamp(2.0, 6.0);
            Some((Area::new(x, bottom - h, w, h), n.vel))
        })
        .collect();
    let now = p.position_beats - origin;
    let playhead = (now >= 0.0 && now < len_beats).then_some(grid_left + now as f32 * beat_px);
    Lanes {
        lanes,
        bars,
        notes,
        playhead,
        bottom: area.y + lane_h * 6.0,
    }
}
