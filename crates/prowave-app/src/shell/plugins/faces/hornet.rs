//! The Hornet Compressor's faceplate, as the egui app draws it: the logo and fold chevron, the
//! compression curve with the threshold and a segmented gain reduction meter, and seven dials in
//! three groups. Ratio steps through its five settings and Stereo Link is a switch: a click
//! flips it. Bypass and Reset are the window's header.

use gpui::{AnyElement, IntoElement, ParentElement, Rgba};
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_engine::hornet::{idx, static_out_db};
use prowave_studio::hornet_ui::{
    dial_norm, metered, sensitivity, settle, threshold, turn_of, Turn, DIALS, DIAL_Y, GROUPS,
    SEGMENTS,
};
use prowave_ui_kit::{hex, Knob, Pad, PadEvent, Taper, Theme};

use super::super::face::Face;
use super::super::{graph, Act};
use super::stage::{arc, centred, disc, dot, hit, place, tint, Grid};
use crate::shell::canvas::{Area, Canvas};

const GRID: Grid = Grid {
    s: 0.625,
    from: (0.0, 0.0),
    to: (1024.0, 725.0),
};
/// The design height of the title row and the breadcrumb, which stay when it is folded.
const FOLDED: f32 = 148.0;
/// The height in points of the folded faceplate.
pub(crate) const FOLDED_H: f32 = FOLDED * GRID.s;
const KNOB: f32 = 59.0;
const RING: f32 = KNOB * 0.43;

const AMBER: u32 = 0xf5b042;
const BODY: u32 = 0x15171b;
const PANEL: u32 = 0x1a1c21;
const EDGE: u32 = 0x2c2f36;
const EDGE_LIGHT: u32 = 0x444850;
const TEXT: u32 = 0xeeece6;
const SOFT: u32 = 0xb4b8c0;
const FAINT: u32 = 0x6d727c;

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    GRID.size()
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let folded = face.memory.folded;
    let params = face
        .values
        .insert
        .kind
        .clamp_params(face.values.insert.params);
    let title = format!(
        "{}  •  {}",
        face.strip.to_uppercase(),
        face.values.insert.label().to_uppercase()
    );
    let effect = face.values.insert.label().to_uppercase();
    let reduction = face.reduction;
    let dials: Vec<Shown> = DIALS
        .iter()
        .map(|d| {
            let value = face.values.value(d.param);
            Shown {
                at: GRID.at(d.x, DIAL_Y),
                label: d.label,
                value: face.text(d.param, value),
                free: face.values.free(d.param),
            }
        })
        .collect();
    let paint = move |c: &mut Canvas, a: Area, _: Theme| {
        body(c, a, &title, &effect, folded);
        if folded {
            return;
        }
        curve(c, &params, reduction);
        groups(c);
        for dial in &dials {
            under(c, dial);
        }
        let hairline = Area::new(a.x + 12.0, GRID.y(676.0), a.w - 24.0, 1.0);
        c.rect(hairline, hex(0x202227));
        link_icon(c, GRID.at(37.0, 700.0));
        c.text(
            GRID.x(58.0),
            GRID.y(700.0),
            8.6,
            hex(FAINT),
            "DRAG A KNOB TO ADJUST  ·  DOUBLE-CLICK TO RESET",
        );
    };
    let fold_label = if folded { tr("Show") } else { tr("Hide") };
    let fold = hit(
        face,
        "fold",
        GRID.span(66.0, 14.0, 104.0, 62.0),
        fold_label,
        false,
        face.remember(|m| m.folded = !m.folded),
    );
    let mut over: Vec<AnyElement> = vec![fold.into_any_element()];
    if !folded {
        for d in &DIALS {
            let at = GRID.at(d.x, DIAL_Y);
            over.push(dial(face, d.param, at));
            over.extend(dot(face, d.param, (at.0 - 24.0, at.1 - 22.0), hex(AMBER)));
        }
    }
    let size = (GRID.size().0, if folded { FOLDED_H } else { GRID.size().1 });
    graph::graph(face.id("plate"), size, paint, over).into_any_element()
}

/// The knob of a dial. A stepped one turns in whole steps; Stereo Link is flipped by a click
/// and set by a drag up or down.
fn dial(face: &Face, param: usize, at: (f32, f32)) -> AnyElement {
    let info = face.info(param);
    let turn = turn_of(param);
    let taper = Taper::mapped(
        move |v| dial_norm(turn, info, v),
        move |n| {
            let value = match turn {
                Turn::Steps => info.min + n * (info.max - info.min + 1.0) - 0.5,
                _ => info.from_norm(n),
            };
            settle(turn, info, value)
        },
    );
    let value = face.values.value(param);
    let free = face.values.free(param);
    let kind = face.values.insert.kind;
    let mut knob = Knob::new(face.id(format!("knob{param}")), value, taper)
        .arc(hex(AMBER))
        .cap(hex(0x3b3e46), hex(0x1e2025))
        .pointer(hex(AMBER))
        .size(KNOB)
        .travel(1.0 / sensitivity(turn, false))
        .default_value(info.default)
        .disabled(!free)
        .label(info.name)
        .format(move |v| prowave_studio::fx_ui::param_text(kind, info, v))
        .on_edit(face.edit(param));
    if turn != Turn::Smooth {
        knob = knob.step(1.0);
    }
    let mut cell = place(at, (KNOB, KNOB), knob);
    if param == idx::LINK {
        let (flip, to) = (
            face.act(Act::Set(param, f32::from(u8::from(value < 0.5)))),
            [0.0, 1.0].map(|v| face.act(Act::Set(param, v))),
        );
        let link =
            Pad::new(face.id("link-pad"))
                .disabled(!free)
                .on_event(move |event, window, cx| match *event {
                    PadEvent::Up { dragged: false, .. } => flip(window, cx),
                    PadEvent::Drag { from, at } => {
                        let on = from.1 > at.1;
                        if on != (value >= 0.5) && from.1 != at.1 {
                            to[usize::from(on)](window, cx);
                        }
                    }
                    _ => {}
                });
        cell = cell.child(link);
    }
    cell.into_any_element()
}

/// What is painted of one dial.
struct Shown {
    at: (f32, f32),
    label: &'static str,
    value: String,
    free: bool,
}

/// A dial's label, shadow and figure.
fn under(c: &mut Canvas, dial: &Shown) {
    let (x, y) = dial.at;
    let ink = |color| hex(if dial.free { color } else { FAINT });
    centred(c, (x, GRID.y(504.0)), 9.2, ink(SOFT), dial.label);
    disc(c, (x, y + 1.5), RING + 1.0, tint(0, 110));
    arc(c, dial.at, RING, (-225.0, 45.0), 3.2, hex(0x2c2a26));
    centred(c, (x, GRID.y(624.0)), 10.8, ink(TEXT), &dial.value);
}

/// The body, the title row with its logo and chevron, and the breadcrumb.
fn body(c: &mut Canvas, a: Area, title: &str, effect: &str, folded: bool) {
    c.framed(a, 9.0, hex(BODY), hex(EDGE_LIGHT));
    let bar = GRID.span(0.0, 0.0, 1024.0, 72.0);
    c.corners(bar.shrunk(1.0, 1.0), [8.0, 8.0, 0.0, 0.0], hex(0x1b1d22));
    c.rect(Area::new(bar.x, bar.bottom() - 1.0, bar.w, 1.0), hex(EDGE));
    logo(c, GRID.at(47.0, 40.0), 15.0);
    let (x, y) = GRID.at(85.0, 38.0);
    let chevron = if folded {
        [(x - 3.0, y - 5.0), (x + 3.5, y), (x - 3.0, y + 5.0)]
    } else {
        [(x - 5.0, y - 3.0), (x, y + 3.5), (x + 5.0, y - 3.0)]
    };
    c.line(&chevron, 1.6, hex(SOFT));
    centred(c, GRID.at(512.0, 38.0), 16.0, hex(TEXT), title);
    let crumb = GRID.span(28.0, 92.0, 333.0, 126.0);
    c.framed(crumb, crumb.h / 2.0, hex(PANEL), hex(EDGE_LIGHT));
    let mut x = crumb.x + 11.0;
    let y = crumb.y + crumb.h / 2.0;
    for (text, color) in [("DYNAMICS", AMBER), ("//", FAINT), (effect, 0xd4d7dc)] {
        x += c.text(x, y, 9.4, hex(color), text) + 6.0;
    }
}

/// The logo: a triangle with a smaller solid one inside it.
fn logo(c: &mut Canvas, (x, y): (f32, f32), r: f32) {
    let corners = |k: f32| -> Vec<(f32, f32)> {
        (0..4)
            .map(|i| {
                let a = (-90.0 + 120.0 * (i % 3) as f32).to_radians();
                (x + a.cos() * r * k, y + a.sin() * r * k + r * 0.12)
            })
            .collect()
    };
    c.line(&corners(1.0), 7.0, tint(AMBER, 22));
    c.line(&corners(1.0), 4.5, tint(AMBER, 48));
    c.line(&corners(1.0), 2.2, hex(AMBER));
    c.polygon(&corners(0.46), tint(AMBER, 200));
}

/// A small chain link before the footer's text.
fn link_icon(c: &mut Canvas, (x, y): (f32, f32)) {
    for dx in [-3.2, 3.2] {
        let ring = Area::new(x + dx - 4.0, y - 2.5, 8.0, 5.0);
        c.outline(ring, 2.5, 1.3, hex(FAINT));
    }
}

/// The curve panel: the transfer curve, the threshold marker and the gain reduction meter.
fn curve(c: &mut Canvas, params: &[f32; prowave_engine::MAX_FX_PARAMS], reduction: f32) {
    c.framed(
        GRID.span(28.0, 145.0, 996.0, 400.0),
        11.0,
        hex(0x0f1014),
        hex(EDGE),
    );
    let plot = GRID.span(46.0, 162.0, 895.0, 380.0);
    let grid = hex(0x24272d);
    c.outline(plot, 2.0, 1.0, grid);
    let quarters = [0.25, 0.5, 0.75];
    graph::grid(c, plot, &quarters, &quarters, grid);
    // The unity line, faint.
    c.line(
        &[(plot.x, plot.bottom()), (plot.right(), plot.y)],
        1.0,
        hex(0x3a3d44),
    );
    let span = 60.0;
    let part = |db: f32| (db.clamp(-span, 0.0) + span) / span;
    let points = graph::curve(plot, 160, |t| {
        1.0 - part(static_out_db(-span + span * t, params))
    });
    let mut area = points.clone();
    area.extend([(plot.right(), plot.bottom()), (plot.x, plot.bottom())]);
    c.shaded(&area, tint(AMBER, 58), tint(AMBER, 6));
    c.line(&points, 8.0, tint(AMBER, 18));
    c.line(&points, 5.0, tint(AMBER, 40));
    c.line(&points, 2.2, hex(AMBER));
    // The threshold.
    let level = threshold(params[idx::INPUT]);
    let x = plot.x + plot.w * part(level);
    c.rect(Area::new(x - 0.8, plot.y, 1.6, plot.h), hex(AMBER));
    let label = format!("{level:.0} dB");
    let width = 11.0 + label.len() as f32 * 5.2;
    let mut tag = Area::new(x + 6.0, plot.y + 6.0, width, 17.0);
    if tag.right() > plot.right() - 2.0 {
        tag.x -= width + 12.0;
    }
    c.framed(tag, 5.0, hex(0x332916), hex(0x7a5c26));
    centred(
        c,
        (tag.x + tag.w / 2.0, tag.y + tag.h / 2.0),
        9.2,
        hex(AMBER),
        &label,
    );
    meter(c, reduction);
}

/// Eighteen segments, 24 dB at the top, lit from the bottom.
fn meter(c: &mut Canvas, reduction: f32) {
    centred(c, GRID.at(943.0, 172.0), 9.0, hex(FAINT), "GR");
    let (gr, lit) = metered(reduction);
    for i in 0..SEGMENTS {
        let bottom = 355.0 - i as f32 * 9.4;
        let segment = GRID.span(930.0, bottom - 6.6, 958.0, bottom);
        let color = if i < lit {
            blend(0xe2582a, AMBER, i as f32 / (lit.max(2) - 1) as f32)
        } else {
            hex(0x2a2d33)
        };
        c.round(segment, 1.0, color);
    }
    let text = format!("+{gr:.1} dB");
    centred(c, GRID.at(944.0, 376.0), 9.8, hex(AMBER), &text);
}

/// The colour `t` of the way from `from` to `to`.
fn blend(from: u32, to: u32, t: f32) -> Rgba {
    let (a, b) = (hex(from), hex(to));
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: 1.0,
    }
}

/// The three groups, each with a tab carrying its title.
fn groups(c: &mut Canvas) {
    for (title, x0, x1, t0, t1) in GROUPS {
        let body = GRID.span(x0, 470.0, x1, 653.0);
        c.framed(body, 11.0, hex(PANEL), hex(EDGE));
        // The tab: a trapezoid sitting on the body's top edge.
        let (top, bottom) = (GRID.y(424.0), GRID.y(474.0));
        let slope = 18.0 * GRID.s;
        let (l, r) = (GRID.x(t0), GRID.x(t1));
        let tab = [
            (l - slope, bottom),
            (l + 2.0, top + 3.0),
            (l + 6.0, top),
            (r - 6.0, top),
            (r - 2.0, top + 3.0),
            (r + slope, bottom),
        ];
        c.polygon(&tab, hex(PANEL));
        c.line(&tab, 1.0, hex(EDGE));
        // Hide the body's top edge under the tab.
        c.rect(
            Area::new(
                l - slope + 1.0,
                bottom - 0.75,
                r - l + 2.0 * slope - 2.0,
                1.5,
            ),
            hex(PANEL),
        );
        let middle = ((l + r) / 2.0, (top + bottom) / 2.0 - 1.0);
        centred(c, middle, 11.2, hex(TEXT), title);
    }
}
