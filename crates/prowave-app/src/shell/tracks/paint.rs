//! The lanes, painted: track backgrounds and grid, the regions with what is over them, the
//! tools' boxes and the playhead.

use prowave_document::model::{Project, TrackKind};
use prowave_studio::mixer::edit;
use prowave_studio::session::Session;
use prowave_studio::tracks_area::{offset_fits, stack_band, track_below, RegionState, WAVE_ZOOM};
use prowave_ui_kit::Theme;

use super::geometry::Geo;
use super::{region, take, Overlay};
use crate::shell::canvas::{alpha, Area, Canvas, WHITE};

/// What the lanes are drawn with.
pub(super) struct Scene<'a> {
    pub session: &'a Session,
    pub theme: Theme,
    pub geo: &'a Geo,
    pub overlay: &'a Overlay,
}

pub(super) fn lanes(c: &mut Canvas, scene: &Scene) {
    let (p, geo) = (&scene.session.project, scene.geo);
    let seen = c.seen();
    backgrounds(c, scene, seen);
    if scene.session.ui.view.grid {
        grid(c, scene, seen);
    }
    bands(c, scene, seen);
    let visible = |t: usize| {
        let (top, height) = geo.rows[t];
        height > 0.0 && top + height >= seen.y && top <= seen.bottom()
    };
    for t in (0..p.tracks.len()).filter(|&t| visible(t)) {
        take::alternatives(c, p, geo, t);
    }
    regions(c, scene, seen);
    super::automation::paint(c, scene, seen);
    overlays(c, scene, seen);
    playhead(c, scene, seen);
}

fn backgrounds(c: &mut Canvas, scene: &Scene, seen: Area) {
    let (p, geo, t) = (&scene.session.project, scene.geo, scene.theme);
    let v = &scene.session.ui.tracks;
    c.rect(seen, t.grid);
    for (i, &(top, height)) in geo.rows.iter().enumerate() {
        if height <= 0.0 || top + height < seen.y || top > seen.bottom() {
            continue;
        }
        let row = Area::new(seen.x, top, seen.w, height);
        if v.track_selected(p, i) {
            c.rect(row, t.lane_selected);
        }
        if p.tracks[i].kind == TrackKind::Folder {
            c.rect(row, alpha(WHITE, 0.04));
        }
        c.rect(Area::new(seen.x, top + height - 1.0, seen.w, 1.0), t.split);
    }
}

/// A stack's lane shows a band over the span its tracks use, named at both ends. It lies over
/// the grid, as the regions do.
fn bands(c: &mut Canvas, scene: &Scene, seen: Area) {
    let (p, geo, t) = (&scene.session.project, scene.geo, scene.theme);
    for (i, &(top, height)) in geo.rows.iter().enumerate() {
        if height <= 0.0 || !p.tracks[i].is_stack_parent() {
            continue;
        }
        let Some((from, to)) = stack_band(p, i) else {
            continue;
        };
        let x = geo.x_of(from);
        let band = Area::new(x, top + 3.0, geo.x_of(to) - x, height - 7.0);
        if band.intersect(&seen).empty() {
            continue;
        }
        let name = p.tracks[i].name.as_str();
        c.layer(|c| {
            c.round(band, 3.0, t.stack_band);
            let y = band.y + band.h / 2.0;
            let left = band.x.max(seen.x);
            let right = band.right().min(seen.right());
            c.text(left + 5.0, y, 11.0, WHITE, name);
            c.text_right(right - 5.0, y, 11.0, WHITE, name);
        });
    }
}

fn grid(c: &mut Canvas, scene: &Scene, seen: Area) {
    let (p, geo, t) = (&scene.session.project, scene.geo, scene.theme);
    let bars = p.bars_in(geo.beat_of(seen.x), geo.beat_of(seen.right()));
    for bar in &bars {
        let start = geo.x_of(bar.start);
        let beat = bar.unit as f32 * geo.ppb;
        // Beat lines where they are far enough apart to tell.
        let beats = if beat >= 14.0 { bar.num } else { 1 };
        for i in 0..beats {
            let x = start + f32::from(i) * beat;
            if x >= seen.x - 1.0 && x <= seen.right() {
                let color = if i == 0 { t.grid_line } else { t.grid_beat };
                c.rect(Area::new(x, seen.y, 1.0, seen.h), color);
            }
        }
    }
}

/// The regions recording is filling.
fn recording(session: &Session) -> Vec<(usize, usize)> {
    session
        .ui
        .rec
        .target()
        .into_iter()
        .chain(session.ui.audio_rec.regions())
        .collect()
}

fn regions(c: &mut Canvas, scene: &Scene, seen: Area) {
    let (p, geo) = (&scene.session.project, scene.geo);
    let v = &scene.session.ui.tracks;
    let taking = recording(scene.session);
    // Regions dragged to other tracks are drawn there, above the rest.
    let across = v.row_offset != 0 && offset_fits(p, &v.group_drag, v.row_offset);
    let carried = |t: usize, r: usize| across && v.group_drag.iter().any(|g| (g.0, g.1) == (t, r));
    let wave = v.tools.wave_factor(WAVE_ZOOM);
    let draw = |c: &mut Canvas, (t, r): (usize, usize), area: Area| {
        let region = &p.tracks[t].regions[r];
        let selected = v.is_selected(t, r);
        let silenced = edit::silenced_by_solo(p, t);
        c.layer(|c| {
            region::repeats(c, p, geo, (t, r), area);
            if region.folder.is_some() {
                take::folder(c, p, geo, (t, r), area, selected, silenced);
            } else {
                let drawn = region::Drawn {
                    state: RegionState {
                        selected,
                        recording: taking.contains(&(t, r)),
                        silenced,
                    },
                    wave,
                    area,
                };
                region::region(c, p, geo, (t, r), drawn);
            }
        });
    };
    for (t, track) in p.tracks.iter().enumerate() {
        let (top, height) = geo.rows[t];
        if height <= 0.0 || top + height < seen.y || top > seen.bottom() {
            continue;
        }
        for r in 0..track.regions.len() {
            if carried(t, r) {
                continue;
            }
            let area = geo.region(p, t, r);
            if shows(p, geo, (t, r), area, seen) {
                draw(c, (t, r), area);
            }
        }
    }
    if across {
        for &(t, r, _) in &v.group_drag {
            let Some(to) = track_below(p, t, v.row_offset) else {
                continue;
            };
            let mut area = geo.region(p, t, r);
            area.y = geo.rows[to].0 + 1.0;
            area.h = geo.base_height(p, to) - 2.0;
            draw(c, (t, r), area);
        }
    }
}

/// Whether any of the region or of its loop's repeats shows.
fn shows(p: &Project, geo: &Geo, (t, r): (usize, usize), area: Area, seen: Area) -> bool {
    let end = geo
        .x_of(p.region_loop_end_beats(&p.tracks[t].regions[r]))
        .max(area.right());
    area.x <= seen.right() && end >= seen.x
}

/// The marquee, the rubber band, the Zoom tool's box, where a dragged file would land and the
/// value of a drag.
fn overlays(c: &mut Canvas, scene: &Scene, seen: Area) {
    let (p, geo) = (&scene.session.project, scene.geo);
    let v = &scene.session.ui.tracks;
    let blue = |a: f32| gpui::Rgba {
        r: 110.0 / 255.0,
        g: 170.0 / 255.0,
        b: 1.0,
        a,
    };
    c.layer(|c| {
        if let Some(range) = v.marquee.active() {
            let last = range.last.min(geo.rows.len().saturating_sub(1));
            if let (Some(&(top, _)), Some(&(low, height))) =
                (geo.rows.get(range.first), geo.rows.get(last))
            {
                let x = geo.x_of(range.start);
                let area = Area::new(x, top, geo.x_of(range.end) - x, low + height - top);
                c.rect(area, blue(0.16));
                c.outline(area, 0.0, 1.5, blue(1.0));
            }
        }
        if let Some(band) = scene.overlay.band {
            c.rect(band, alpha(WHITE, 0.08));
            c.outline(band, 0.0, 1.0, alpha(WHITE, 0.8));
        }
        if let Some((beat, row)) = scene.overlay.drop {
            let (top, height) = row
                .and_then(|i| geo.rows.get(i).copied())
                .unwrap_or((geo.height(), 40.0));
            let x = geo.x_of(beat);
            let width = (seen.right() - x).min(120.0);
            c.outline(Area::new(x, top, width, height), 3.0, 1.5, WHITE);
        }
        if let Some((x, y, text)) = &scene.overlay.readout {
            let width = c.width_of(text, 11.0) + 12.0;
            let area = Area::new(*x + 12.0, *y - 24.0, width, 18.0);
            c.round(area, 3.0, scene.theme.drag_label);
            c.text(area.x + 6.0, area.y + 9.0, 11.0, WHITE, text);
        }
    });
    let _ = p;
}

fn playhead(c: &mut Canvas, scene: &Scene, seen: Area) {
    let (p, geo, t) = (&scene.session.project, scene.geo, scene.theme);
    let x = geo.x_of(p.position_beats);
    if x >= seen.x - 2.0 && x <= seen.right() + 2.0 {
        let color = if p.recording { t.record } else { t.playhead };
        c.layer(|c| c.rect(Area::new(x - 0.5, seen.y, 1.0, seen.h), color));
    }
}
