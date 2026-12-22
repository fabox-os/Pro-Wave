//! The Score Editor on screen: the staves, the pages and the pointer.
use super::draw::*;
use super::lanes::{lane_notes, lanes, Lane};
use super::layout::*;
use super::systems::*;
use super::{fifths, key_label, Staff, KEYS};
use super::{CLEF_W, HALF, INK, PAPER, SPACE, STRIP_H};
use crate::i18n::tr;
use crate::model::Project;
use crate::score_engrave::{beat_groups, bottom_step, engrave, shapes, Engraving};
use crate::widgets::TEXT_DIM;
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Ui};
use std::sync::Arc;

/// The height of a lane (a grand staff with its room above and below) under another.
pub(super) const LANE_H: f32 = 200.0;
/// The space above the treble staff of a lane.
const HEAD: f32 = 40.0;
/// The size of a page in page view, and the gap between pages.
pub(crate) const PAGE_H: f32 = 842.0;
pub(crate) const PAGE_GAP: f32 = 24.0;
pub(super) const RULER_H: f32 = 16.0;

/// Where the staves are: the y of the bottom line of each.
#[derive(Clone, Copy)]
pub(crate) struct Staves {
    pub(crate) treble_bottom: f32,
    pub(crate) bass_bottom: f32,
}

impl Staves {
    fn at(top: f32) -> Self {
        let treble_bottom = top + HEAD + 4.0 * SPACE;
        Self {
            treble_bottom,
            bass_bottom: treble_bottom + 70.0 + 4.0 * SPACE,
        }
    }

    pub(crate) fn y(&self, staff: Staff, step: i32) -> f32 {
        let bottom = match staff {
            Staff::Treble => self.treble_bottom,
            Staff::Bass => self.bass_bottom,
        };
        bottom - (step - bottom_step(staff)) as f32 * HALF
    }

    /// The staff and step a point is nearest to.
    pub(crate) fn step_at(&self, y: f32) -> (Staff, i32) {
        // Between the staves the lower one of the two owns the middle.
        let middle = (self.treble_bottom + self.bass_bottom - 4.0 * SPACE) / 2.0;
        let staff = if y < middle {
            Staff::Treble
        } else {
            Staff::Bass
        };
        let bottom = match staff {
            Staff::Treble => self.treble_bottom,
            Staff::Bass => self.bass_bottom,
        };
        (
            staff,
            bottom_step(staff) + ((bottom - y) / HALF).round() as i32,
        )
    }
}

/// What the editor remembers between frames.
pub struct ScoreView {
    pub beat_px: f32,
    scroll_x: f32,
    pub(crate) scroll_y: f32,
    /// The layout of each lane on show, and what it was made from.
    cache: Vec<(Lane, u64, Arc<Written>)>,
    /// The note whose length is being edited, in region `.0`.
    pub(crate) selected: Option<((usize, usize), usize)>,
    /// The pages of the last page view drawn.
    pub(crate) pages: usize,
}

/// The written notes and rests of a lane and how they are engraved. The items name the notes
/// by their index in the region.
struct Written {
    items: Vec<Item>,
    engraving: Engraving,
}

impl Default for ScoreView {
    fn default() -> Self {
        Self {
            beat_px: 56.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            cache: Vec::new(),
            selected: None,
            pages: 1,
        }
    }
}

/// The start of every bar of the region and, last, its end, in beats from its start.
fn bar_lines(p: &Project, origin: f64, len: f64) -> Vec<f32> {
    let mut v: Vec<f32> = vec![0.0];
    v.extend(
        p.bars_in(origin, origin + len)
            .into_iter()
            .map(|b| (b.start - origin) as f32)
            .filter(|s| *s > EPS && f64::from(*s) < len - 1e-6),
    );
    v.push(len as f32);
    v
}

/// The notation of a lane, laid out again only when something changed.
fn written(p: &Project, view: &mut ScoreView, lane: Lane, fifths: i8) -> Arc<Written> {
    let region = &p.tracks[lane.ti].regions[lane.ri];
    let origin = p.region_start_beats(region);
    let bars = bar_lines(p, origin, p.region_len_beats(region));
    let first = p.beats_to_bar(origin).floor().max(0.0) as u32;
    let groups = beat_groups(&bars, |i| p.signature_of_bar(first + i as u32));
    let (notes, index) = lane_notes(p, lane);
    let print = fingerprint(&notes, &bars, fifths) ^ groups.len() as u64 ^ index.len() as u64;
    if let Some((_, seen, written)) = view.cache.iter().find(|c| c.0 == lane) {
        if *seen == print {
            return written.clone();
        }
    }
    let mut items = layout(&notes, &bars, fifths);
    let engraving = engrave(&items, &bars, &groups);
    for item in &mut items {
        if let Item::Note(n) = item {
            n.note = index.get(n.note).copied().unwrap_or(0);
        }
    }
    let written = Arc::new(Written { items, engraving });
    view.cache.retain(|c| c.0 != lane);
    view.cache.push((lane, print, written.clone()));
    written
}

/// A note head on screen.
struct Head {
    lane: Lane,
    note: usize,
    at: Pos2,
    system: System,
}

/// Everything drawn that the pointer can hit.
#[derive(Default)]
struct Hits {
    heads: Vec<Head>,
    /// A lane of a system, with its staves.
    rows: Vec<(Rect, Lane, System, Staves)>,
    /// A sign of a region, by index.
    signs: Vec<(Rect, Lane, usize)>,
}

#[allow(clippy::too_many_arguments)] // one lane of one system
fn draw_lane(
    gs: &Painter,
    p: &Project,
    f: &Frame,
    sys: &System,
    lay: Staves,
    lane: Lane,
    written: &Written,
    hits: &mut Hits,
) {
    let offset = f.offset(p, lane);
    let x_of = |beat: f32| f.x_of(sys, beat + offset);
    let beat_at = |x: f32| f.beat_at(sys, x) - offset;
    // Only the items of this system in view are drawn (the layout is sorted by position).
    let from = (beat_at(sys.left - 24.0)).max(sys.from - offset);
    let to = (beat_at(f.body.right() + 24.0)).min(sys.to - offset - 2.0 * EPS);
    let items = &written.items;
    let pad = if sys.scroll { 4.0 } else { 0.0 };
    let lo = items.partition_point(|it| it.at() < from - pad - EPS);
    let hi = items.partition_point(|it| it.at() <= to);
    let visible = &items[lo..hi.max(lo)];
    for it in visible {
        match it {
            Item::Note(n) => {
                draw_accidental(gs, &lay, x_of(n.at), n);
                if let Some(next) = n.tie_to {
                    draw_tie(gs, &lay, x_of(n.at), x_of(next), n);
                }
                let dx = f32::from(n.score.dx);
                let at = pos2(
                    x_of(n.at) + dx,
                    lay.y(n.staff, n.step) - f32::from(n.score.dy),
                );
                hits.heads.push(Head {
                    lane,
                    note: n.note,
                    at,
                    system: *sys,
                });
            }
            Item::Rest(r) => draw_rest(gs, &lay, x_of(r.at), r),
        }
    }
    let y_of = |staff, step| lay.y(staff, step);
    for shape in shapes(&written.engraving, (from - pad, to), x_of, y_of, SPACE) {
        draw_shape(gs, shape);
    }
    if lane.voice.unwrap_or(0) == 0 {
        let region = &p.tracks[lane.ti].regions[lane.ri];
        let signs: Vec<_> = region
            .extra
            .signs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.beat >= from - pad - EPS && s.beat <= to)
            .collect();
        let shown: Vec<_> = signs.iter().map(|(_, s)| (*s).clone()).collect();
        let rects = super::signs::show(gs, &lay, visible, &shown, &x_of);
        hits.signs
            .extend(rects.into_iter().zip(signs).map(|(r, (i, _))| (r, lane, i)));
    }
}

/// The strip above the staves: the key, the length of the selected note and the layout.
fn strip_ui(ui: &mut Ui, p: &mut Project, s: &mut UiState, strip: Rect, lanes: &[Lane]) {
    let mut key = p.key;
    let selected = s.score.selected.filter(|(at, i)| {
        lanes.iter().any(|l| (l.ti, l.ri) == *at) && *i < p.tracks[at.0].regions[at.1].notes.len()
    });
    let mut resized = false;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(strip.shrink2(vec2(10.0, 2.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.label(tr("Key:"));
            egui::ComboBox::from_id_salt("score_key")
                .selected_text(key_label(key))
                .width(120.0)
                .show_ui(ui, |ui| {
                    for (name, _) in KEYS {
                        if ui.selectable_label(key == name, key_label(name)).clicked() {
                            key = name;
                        }
                    }
                });
            if let Some(((t, r), i)) = selected {
                ui.add_space(12.0);
                let note = &mut p.tracks[t].regions[r].notes[i];
                resized = crate::score_edit::length_popup(ui, note);
            }
            ui.add_space(12.0);
            let settings = &mut p.extras.score;
            ui.menu_button(tr("Layout"), |ui| {
                ui.checkbox(&mut settings.page_view, tr("Page View"));
                ui.checkbox(&mut settings.page_rulers, tr("Page Rulers"));
                ui.checkbox(&mut settings.instrument_names, tr("Instrument Names"));
                ui.checkbox(&mut settings.explode_polyphony, tr("Explode Polyphony"));
                ui.checkbox(&mut settings.explode_folders, tr("Explode Folders"));
            });
        },
    );
    if resized {
        p.song_rev += 1;
    }
    if key != p.key {
        p.key = key;
        p.song_rev += 1;
    }
}

/// Draws the score of the (not generated) region `ri` of track `ti` in `body`.
pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize, ri: usize, body: Rect) {
    let g = ui.painter_at(body);
    g.rect_filled(body, 0.0, PAPER);
    let lanes = lanes(p, ti, ri);
    let strip = Rect::from_min_size(body.min, vec2(body.width(), STRIP_H));
    strip_ui(ui, p, s, strip, &lanes);
    let fifths = fifths(p.key);
    let body = Rect::from_min_max(pos2(body.left(), strip.bottom()), body.max);
    stop_heard(ui, s);
    let region = &p.tracks[ti].regions[ri];
    let (origin, len_beats) = (p.region_start_beats(region), p.region_len_beats(region));
    let bars = bar_lines(p, origin, len_beats);
    let page_view = p.extras.score.page_view;
    let v = &mut s.score;
    if ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| body.contains(pt))
    {
        let (d, m) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers));
        if m.command && d.y != 0.0 {
            v.beat_px = (v.beat_px * (1.0 + d.y * 0.003)).clamp(20.0, 200.0);
        } else if page_view {
            v.scroll_y -= d.x + d.y;
        } else if lanes.len() > 1 {
            v.scroll_y -= d.y;
            v.scroll_x -= d.x;
        } else {
            v.scroll_x -= d.x + d.y;
        }
    }
    let mut frame = Frame {
        body,
        beat_px: v.beat_px,
        fifths,
        lanes,
        origin,
    };
    let lead = lead(fifths);
    // While the transport plays or records, the staff follows the playhead (issue 150), as the
    // Piano Roll does: see `piano_roll::follow_scroll`.
    let playhead = (p.position_beats - origin) as f32;
    let playing = (p.playing || p.recording) && (0.0..=len_beats as f32).contains(&playhead);
    let systems = if page_view {
        let (_, pages) = page_systems(&frame, &bars, 0.0);
        let height = frame.lanes.len().max(1) as f32 * LANE_H;
        let per_page = (((PAGE_H - RULER_H) / height) as usize).max(1);
        let page_h = (RULER_H + per_page as f32 * height).max(PAGE_H);
        let total = pages as f32 * (page_h + PAGE_GAP);
        v.pages = pages;
        v.scroll_y = v.scroll_y.clamp(0.0, (total - body.height()).max(0.0));
        if p.extras.score.page_rulers {
            page_rulers(&g, body, pages, page_h, v.scroll_y);
        }
        page_systems(&frame, &bars, v.scroll_y).0
    } else {
        if playing {
            v.scroll_x = crate::piano_roll::follow_scroll(
                v.scroll_x,
                body.width() - CLEF_W - lead,
                playhead * v.beat_px,
            );
        }
        let max_x = (len_beats as f32 * v.beat_px + 40.0 - (body.width() - CLEF_W - lead)).max(0.0);
        v.scroll_x = v.scroll_x.clamp(0.0, max_x);
        let tall = frame.lanes.len() as f32 * LANE_H;
        v.scroll_y = v.scroll_y.clamp(0.0, (tall - body.height()).max(0.0));
        let left = body.left() + CLEF_W;
        vec![System {
            top: body.top() - v.scroll_y,
            from: 0.0,
            to: len_beats as f32 + EPS * 4.0,
            left,
            x0: left + lead - v.scroll_x,
            scroll: true,
        }]
    };
    frame.beat_px = v.beat_px;
    let score = Rect::from_min_max(pos2(body.left() + CLEF_W, body.top()), body.max);
    let gs = ui.painter_at(score);
    let written: Vec<_> = frame
        .lanes
        .iter()
        .map(|&lane| written(p, &mut s.score, lane, fifths))
        .collect();
    s.score.cache.retain(|c| frame.lanes.contains(&c.0));
    let mut hits = Hits::default();
    for sys in &systems {
        for (k, (&lane, written)) in frame.lanes.iter().zip(&written).enumerate() {
            let top = frame.lane_top(sys, k);
            if top > body.bottom() || top + LANE_H < body.top() {
                continue;
            }
            let lay = Staves::at(top);
            draw_staves(&g, &gs, p, &frame, sys, &lay, &bars);
            if p.extras.score.instrument_names && frame.lanes.len() + usize::from(page_view) > 1 {
                let name = &p.tracks[lane.ti].name;
                let at = pos2(body.left() + 8.0, lay.treble_bottom - 4.0 * SPACE - 12.0);
                g.text(
                    at,
                    Align2::LEFT_CENTER,
                    name,
                    FontId::proportional(11.0),
                    INK,
                );
            }
            draw_lane(&gs, p, &frame, sys, lay, lane, written, &mut hits);
            let row =
                Rect::from_min_max(pos2(score.left(), top), pos2(score.right(), top + LANE_H));
            hits.rows.push((row, lane, *sys, lay));
        }
        if let Some(first) = hits.rows.iter().find(|r| r.2.top == sys.top) {
            crate::chord_track::draw_symbols(
                &gs,
                p,
                origin + f64::from(sys.from),
                f64::from((sys.to - sys.from).min(len_beats as f32)),
                |b| frame.x_of(sys, b + sys.from),
                first.3.treble_bottom - 4.0 * SPACE - 28.0,
            );
        }
        if playhead >= sys.from && playhead < sys.to {
            let x = frame.x_of(sys, playhead);
            let bottom = sys.top + frame.lanes.len() as f32 * LANE_H - 20.0;
            gs.line_segment(
                [pos2(x, sys.top + HEAD - 20.0), pos2(x, bottom)],
                Stroke::new(1.0, Color32::from_rgb(0xff, 0xd0, 0x40)),
            );
        }
    }
    g.text(
        pos2(body.right() - 10.0, body.bottom() - 10.0),
        Align2::RIGHT_BOTTOM,
        tr("Click to add or select a note, right-click a note to delete it"),
        FontId::proportional(11.0),
        TEXT_DIM,
    );
    super::pointer::edit(ui, p, s, (ti, ri), score, &hits.into_targets(&frame, p));
}

/// A note just added stops sounding after a moment.
fn stop_heard(ui: &mut Ui, s: &mut UiState) {
    if let Some((pitch, until)) = s.score_heard {
        if ui.input(|i| i.time) >= until {
            s.audition.push(crate::piano_roll::Audition::Off { pitch });
            s.score_heard = None;
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}

impl Hits {
    fn into_targets(self, f: &Frame, p: &Project) -> super::pointer::Targets {
        use super::pointer::{NoteTarget, RowTarget, Targets};
        let beat_px = f.beat_px;
        let heads = self
            .heads
            .into_iter()
            .map(|h| NoteTarget {
                region: (h.lane.ti, h.lane.ri),
                note: h.note,
                at: h.at,
                x0: f.x_of(&h.system, h.system.from + f.offset(p, h.lane)),
                from: h.system.from,
            })
            .collect();
        let rows = self
            .rows
            .into_iter()
            .map(|(rect, lane, sys, lay)| RowTarget {
                rect,
                region: (lane.ti, lane.ri),
                x0: f.x_of(&sys, f.offset(p, lane)),
                to: sys.to - f.offset(p, lane),
                lay,
            })
            .collect();
        let signs = self
            .signs
            .into_iter()
            .map(|(r, lane, i)| (r, (lane.ti, lane.ri), i))
            .collect();
        Targets {
            heads,
            rows,
            signs,
            beat_px,
        }
    }
}
