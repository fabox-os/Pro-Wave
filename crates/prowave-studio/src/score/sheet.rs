//! One frame of the Score Editor: what is drawn in view and what the pointer can hit. Only the
//! lanes, systems, notes and signs in view are made into marks.
use super::glyphs;
use super::lanes::{lanes, Lane};
use super::layout::{Item, EPS};
use super::marks::{Align, Ink, Mark, Marks};
use super::pointer::{Head, Row, Targets};
use super::signs::{self, Measure};
use super::systems::{lead, page_size, page_systems, signature_w, Frame, System};
use super::view::{
    bar_lines, written, Project, ScoreView, Staves, Written, HEAD, LANE_H, PAGE_GAP,
};
use super::{fifths, BAR_GAP, CLEF_W, SPACE};
use crate::i18n::tr;
use crate::piano_roll::Area;
use crate::score_engrave::shapes;

/// What one frame shows.
pub struct Sheet {
    /// In the order they are painted.
    pub marks: Vec<Mark>,
    pub targets: Targets,
    /// The part right of the clefs, where the clipped marks show.
    pub score: Area,
    /// Where the key and time signature end. They do not scroll, so what is left of this has
    /// scrolled under them. In page view it is the left of `score`.
    pub clear: f32,
    /// In page view the pages in view; otherwise the stretch of each system the region covers.
    pub papers: Vec<Area>,
}

/// How far the score reaches and how much of it shows, for the scrollbars.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extent {
    pub view_w: f32,
    pub content_w: f32,
    pub view_h: f32,
    pub content_h: f32,
}

/// What the region `ri` of track `ti` needs to be placed in `body`.
struct Placed {
    frame: Frame,
    bars: Vec<f32>,
    len_beats: f64,
}

fn placed(p: &Project, v: &ScoreView, (ti, ri): (usize, usize), body: Area) -> Placed {
    let region = &p.tracks[ti].regions[ri];
    let (origin, len_beats) = (p.region_start_beats(region), p.region_len_beats(region));
    Placed {
        frame: Frame {
            body,
            beat_px: v.beat_px,
            fifths: fifths(p.key),
            lanes: lanes(p, ti, ri),
            origin,
        },
        bars: bar_lines(p, origin, len_beats),
        len_beats,
    }
}

fn extent_of(p: &Project, at: &Placed) -> Extent {
    let f = &at.frame;
    let body = f.body;
    if p.extras.score.page_view {
        let (_, pages) = page_systems(f, &at.bars, 0.0);
        let (page_h, _) = page_size(f.lanes.len());
        return Extent {
            view_w: body.w,
            content_w: body.w,
            view_h: body.h,
            content_h: pages as f32 * (page_h + PAGE_GAP),
        };
    }
    Extent {
        view_w: body.w - CLEF_W - lead(f.fifths),
        content_w: at.len_beats as f32 * f.beat_px + 40.0,
        view_h: body.h,
        content_h: f.lanes.len() as f32 * LANE_H,
    }
}

/// How far the score of the region reaches in `body`.
pub fn extent(p: &Project, v: &ScoreView, at: (usize, usize), body: Area) -> Extent {
    extent_of(p, &placed(p, v, at, body))
}

/// Keeps the scroll within reach, and the playhead in view while the transport runs.
fn keep(p: &Project, v: &mut ScoreView, at: &Placed) {
    let e = extent_of(p, at);
    let playhead = (p.position_beats - at.frame.origin) as f32;
    // While the transport plays or records, the staff follows the playhead (issue 150), as the
    // Piano Roll does: see `piano_roll::follow_scroll`.
    let playing = (p.playing || p.recording) && (0.0..=at.len_beats as f32).contains(&playhead);
    if p.extras.score.page_view {
        v.pages = page_systems(&at.frame, &at.bars, 0.0).1;
    } else {
        if playing {
            v.scroll_x =
                crate::piano_roll::follow_scroll(v.scroll_x, e.view_w, playhead * v.beat_px);
        }
        v.scroll_x = v.scroll_x.clamp(0.0, (e.content_w - e.view_w).max(0.0));
    }
    v.scroll_y = v.scroll_y.clamp(0.0, (e.content_h - e.view_h).max(0.0));
}

/// Makes the frame of the region `(ti, ri)` in `body`: its scroll kept in reach, its notation
/// laid out if it changed. `measure` sizes a text.
pub fn compose(
    p: &Project,
    v: &mut ScoreView,
    region: (usize, usize),
    body: Area,
    measure: &mut Measure<'_>,
) -> Sheet {
    let at = placed(p, v, region, body);
    keep(p, v, &at);
    let Placed {
        frame,
        bars,
        len_beats,
    } = at;
    let page_view = p.extras.score.page_view;
    let playhead = (p.position_beats - frame.origin) as f32;
    let mut m = Marks::default();
    let mut papers = Vec::new();
    let systems = if page_view {
        let (page_h, _) = page_size(frame.lanes.len());
        for page in 0..v.pages {
            let top = body.y + page as f32 * (page_h + PAGE_GAP) - v.scroll_y;
            if top <= body.bottom() && top + page_h >= body.y {
                papers.push(Area::new(body.x, top, body.w, page_h));
            }
        }
        if p.extras.score.page_rulers {
            glyphs::page_rulers(&mut m, body, v.pages, page_h, v.scroll_y);
        }
        page_systems(&frame, &bars, v.scroll_y).0
    } else {
        let left = body.x + CLEF_W;
        vec![System {
            top: body.y - v.scroll_y,
            from: 0.0,
            to: len_beats as f32 + EPS * 4.0,
            left,
            x0: left + lead(frame.fifths) - v.scroll_x,
            scroll: true,
        }]
    };
    let score = Area::new(body.x + CLEF_W, body.y, body.w - CLEF_W, body.h);
    let notation: Vec<_> = frame
        .lanes
        .iter()
        .map(|&lane| written(p, v, lane, frame.fifths))
        .collect();
    v.cache.retain(|c| frame.lanes.contains(&c.0));
    let mut targets = Targets {
        heads: Vec::new(),
        rows: Vec::new(),
        signs: Vec::new(),
        beat_px: frame.beat_px,
    };
    let height = frame.lanes.len() as f32 * LANE_H;
    for sys in &systems {
        if sys.top > body.bottom() || sys.top + height < body.y {
            continue;
        }
        if !page_view {
            let from = frame.x_of(sys, 0.0) - BAR_GAP;
            let to = frame.x_of(sys, len_beats as f32) - BAR_GAP;
            let shown = (from.max(body.x), to.min(body.right()));
            papers.push(Area::new(shown.0, sys.top, shown.1 - shown.0, height));
        }
        let mut first_top = None;
        for (k, (&lane, written)) in frame.lanes.iter().zip(&notation).enumerate() {
            let top = frame.lane_top(sys, k);
            if top > body.bottom() || top + LANE_H < body.y {
                continue;
            }
            let lay = Staves::at(top);
            glyphs::staves(&mut m, p, &frame, sys, &lay, &bars);
            if p.extras.score.instrument_names && frame.lanes.len() + usize::from(page_view) > 1 {
                m.clipped = false;
                let at = (body.x + 8.0, lay.treble_bottom - 4.0 * SPACE - 12.0);
                let name = p.tracks[lane.ti].name.clone();
                m.text(at, Align::LeftCenter, 11.0, name, Ink::Note);
            }
            m.clipped = true;
            let one = OneLane {
                p,
                f: &frame,
                sys,
                lay,
                lane,
                written,
            };
            one.draw(&mut m, measure, &mut targets);
            targets.rows.push(Row {
                rect: Area::new(score.x, top, score.w, LANE_H),
                region: (lane.ti, lane.ri),
                x0: frame.x_of(sys, frame.offset(p, lane)),
                to: sys.to - frame.offset(p, lane),
                lay,
            });
            first_top.get_or_insert(lay.treble_bottom - 4.0 * SPACE);
        }
        m.clipped = true;
        if let Some(top) = first_top {
            chords(&mut m, p, &frame, sys, len_beats, top - 28.0);
        }
        if playhead >= sys.from && playhead < sys.to {
            let x = frame.x_of(sys, playhead);
            m.line(
                (x, sys.top + HEAD - 20.0),
                (x, sys.top + height - 20.0),
                1.0,
                Ink::Playhead,
            );
        }
    }
    m.clipped = false;
    m.text(
        (body.right() - 10.0, body.bottom() - 10.0),
        Align::RightBottom,
        11.0,
        tr("Click to add or select a note, right-click a note to delete it").to_string(),
        Ink::Dim,
    );
    let clear = match systems.first() {
        Some(sys) if sys.scroll => sys.left + signature_w(frame.fifths),
        _ => score.x,
    };
    Sheet {
        marks: m.list,
        targets,
        score,
        clear,
        papers,
    }
}

/// The names of the Chord track's chords over a system, at height `y`.
fn chords(m: &mut Marks, p: &Project, f: &Frame, sys: &System, len_beats: f64, y: f32) {
    let origin = f.origin + f64::from(sys.from);
    let len = f64::from((sys.to - sys.from).min(len_beats as f32));
    for c in &p.chords {
        if c.end() <= origin + 1e-6 || c.beat >= origin + len - 1e-6 {
            continue;
        }
        let x = f.x_of(sys, (c.beat - origin).max(0.0) as f32 + sys.from);
        // A name starting far left of the view cannot reach into it.
        if x > f.body.right() || x < f.body.x - 200.0 {
            continue;
        }
        let name = c.name(p.spells_flats());
        m.text((x, y), Align::LeftCenter, 13.0, name, Ink::Chord);
    }
}

/// One lane of one system.
struct OneLane<'a> {
    p: &'a Project,
    f: &'a Frame,
    sys: &'a System,
    lay: Staves,
    lane: Lane,
    written: &'a Written,
}

impl OneLane<'_> {
    fn draw(&self, m: &mut Marks, measure: &mut Measure<'_>, targets: &mut Targets) {
        let Self {
            p,
            f,
            sys,
            lay,
            lane,
            written,
        } = *self;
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
                    glyphs::accidental(m, &lay, x_of(n.at), n);
                    if let Some(next) = n.tie_to {
                        glyphs::tie(m, &lay, x_of(n.at), x_of(next), n);
                    }
                    let dx = f32::from(n.score.dx);
                    let at = (
                        x_of(n.at) + dx,
                        lay.y(n.staff, n.step) - f32::from(n.score.dy),
                    );
                    targets.heads.push(Head {
                        region: (lane.ti, lane.ri),
                        note: n.note,
                        at,
                        x0: f.x_of(sys, sys.from + offset),
                        from: sys.from,
                    });
                }
                Item::Rest(r) => glyphs::rest(m, &lay, x_of(r.at), r),
            }
        }
        let y_of = |staff, step| lay.y(staff, step);
        for shape in shapes(&written.engraving, (from - pad, to), x_of, y_of, SPACE) {
            glyphs::shape(m, shape);
        }
        if lane.voice.unwrap_or(0) == 0 {
            let region = &p.tracks[lane.ti].regions[lane.ri];
            let (at, shown): (Vec<_>, Vec<_>) = region
                .extra
                .signs
                .iter()
                .enumerate()
                .filter(|(_, s)| s.beat >= from - pad - EPS && s.beat <= to)
                .unzip();
            let rects = signs::show(m, measure, &lay, visible, &shown, &x_of);
            targets.signs.extend(
                rects
                    .into_iter()
                    .zip(at)
                    .map(|(r, i)| (r, (lane.ti, lane.ri), i)),
            );
        }
    }
}
