//! The radial context menu: a ring menu at the pointer with sections, and the hovered
//! section's entries fanning out in an outer arc. Replaces (when the choice is on, see
//! `radial_prefs`) the classic right-click500 menus of the Tracks area and the Piano Roll:
//! the same actions, one click nearer the pointer. The centre of the ring, a click outside
//! it, or Escape closes it without choosing.
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke};

const HOLE_R: f32 = 30.0;
const INNER_R0: f32 = 62.0;
const INNER_R1: f32 = 104.0;
const OUTER_R0: f32 = 112.0;
const OUTER_R1: f32 = 160.0;
const LABEL_R: f32 = (INNER_R0 + INNER_R1) / 2.0;
const ITEM_R: f32 = (OUTER_R0 + OUTER_R1) / 2.0;

const SEG: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x30);
const SEG_ALT: Color32 = Color32::from_rgb(0x33, 0x33, 0x38);
const SEG_HOT: Color32 = Color32::from_rgb(0x2f, 0x6f, 0xd8);
const SEG_HOT_ITEM: Color32 = Color32::from_rgb(0x3d, 0x84, 0xe8);
const EDGE: Color32 = Color32::from_rgb(0x16, 0x16, 0x18);
const INK: Color32 = Color32::from_rgb(0xe8, 0xe8, 0xe8);
const INK_DIM: Color32 = Color32::from_rgb(0x8a, 0x8a, 0x8e);

/// One entry of a section.
#[derive(Clone)]
pub struct RadialItem<A> {
    pub label: String,
    pub action: A,
    pub enabled: bool,
    pub checked: bool,
}

/// A named group around the ring.
#[derive(Clone)]
pub struct RadialSection<A> {
    pub label: String,
    pub items: Vec<RadialItem<A>>,
}

/// An open radial menu: where it opened, its sections, and what is hovered.
#[derive(Clone)]
struct RadialRequest<A> {
    at: Pos2,
    born: f64,
    sections: Vec<RadialSection<A>>,
    hovered: Option<usize>,
}

fn state_id() -> egui::Id {
    egui::Id::unique("radial_menu_state")
}

/// Opens the radial menu at `at` with `sections` (replacing any that is open).
pub fn open<A>(ctx: &egui::Context, at: Pos2, sections: Vec<RadialSection<A>>)
where
    A: Clone + Send + Sync + 'static,
{
    let born = ctx.input(|i| i.time);
    ctx.data_mut(|d| {
        d.insert_temp(
            state_id(),
            RadialRequest {
                at,
                born,
                sections,
                hovered: None,
            },
        );
    });
}

/// Draws the open radial menu (if any) and returns the chosen action, once. Call every
/// frame, before the caller runs the actions it may hold.
pub fn show<A>(ctx: &egui::Context) -> Option<A>
where
    A: Clone + Send + Sync + 'static,
{
    let mut req: RadialRequest<A> = ctx.data(|d| d.get_temp(state_id()))?;
    let (chosen, close) = draw(ctx, &mut req);
    ctx.data_mut(|d| {
        if close || chosen.is_some() {
            d.remove::<RadialRequest<A>>(state_id());
        } else {
            d.insert_temp(state_id(), req);
        }
    });
    chosen
}

/// The angle of `pt` around `c`, from the top, clockwise, in turns.
fn angle_of(c: Pos2, pt: Pos2) -> f32 {
    let v = pt - c;
    let rad = v.y.atan2(v.x) + std::f32::consts::FRAC_PI_2;
    let rad = if rad < 0.0 {
        rad + std::f32::consts::TAU
    } else {
        rad
    };
    rad / std::f32::consts::TAU
}

/// The point at `turns` around `c` on radius `r`.
fn point_at(c: Pos2, r: f32, turns: f32) -> Pos2 {
    let a = turns * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    pos2(c.x + r * a.cos(), c.y + r * a.sin())
}

/// One ring segment as a filled polygon with an edge.
fn segment(g: &Painter, c: Pos2, r0: f32, r1: f32, t0: f32, t1: f32, fill: Color32) {
    let steps = 10;
    let mut pts: Vec<Pos2> = Vec::with_capacity(2 * steps + 2);
    for i in 0..=steps {
        pts.push(point_at(c, r1, t0 + (t1 - t0) * i as f32 / steps as f32));
    }
    for i in (0..=steps).rev() {
        pts.push(point_at(c, r0, t0 + (t1 - t0) * i as f32 / steps as f32));
    }
    g.add(Shape::convex_polygon(pts, fill, Stroke::new(1.0, EDGE)));
}

fn label(g: &Painter, text: &str, at: Pos2, max_w: f32, color: Color32, bold: bool) {
    let font = if bold {
        FontId::proportional(12.0)
    } else {
        FontId::proportional(11.0)
    };
    let shown = crate::mixer::elide(g, text, &font, max_w);
    g.text(at, Align2::CENTER_CENTER, shown, font, color);
}

fn draw<A>(ctx: &egui::Context, req: &mut RadialRequest<A>) -> (Option<A>, bool)
where
    A: Clone + Send + Sync + 'static,
{
    let n = req.sections.len();
    if n == 0 {
        return (None, true);
    }
    // Keep the whole ring on screen.
    let outer = OUTER_R1 + 8.0;
    let screen = ctx.content_rect();
    let center = pos2(
        req.at.x.clamp(
            screen.left() + outer,
            (screen.right() - outer).max(screen.left() + outer),
        ),
        req.at.y.clamp(
            screen.top() + outer,
            (screen.bottom() - outer).max(screen.top() + outer),
        ),
    );
    let size = vec2(outer * 2.0, outer * 2.0);
    let area = Rect::from_min_size(center - vec2(outer, outer), size);
    let mut chosen: Option<A> = None;
    let mut close = false;

    let (hover_pos, primary_pressed, escape, now) = ctx.input(|i| {
        (
            i.pointer.hover_pos(),
            i.pointer.primary_pressed(),
            i.key_pressed(egui::Key::Escape),
            i.time,
        )
    });
    // The click that opened the menu (or a Ctrl-click on macOS) must not also choose.
    let armed = now > req.born + 0.12;

    let step = 1.0 / n as f32;
    let (mut hov_section, mut hov_item) = (None::<usize>, None::<usize>);
    if let Some(pt) = hover_pos {
        let d = (pt - center).length();
        let turn = angle_of(center, pt);
        let idx = ((turn / step).floor() as usize).min(n - 1);
        if (INNER_R0..=INNER_R1).contains(&d) {
            hov_section = Some(idx);
        } else if d > OUTER_R0 && d <= OUTER_R1 {
            if let Some(sec) = req.hovered {
                let count = req.sections[sec].items.len().max(1);
                let within = ((turn - sec as f32 * step) / step).clamp(0.0, 0.999);
                hov_item = Some((within * count as f32) as usize);
                hov_section = Some(sec);
            }
        }
    }
    if hov_section.is_some() {
        req.hovered = hov_section;
    }
    let hot = hov_section.or(req.hovered);

    if escape {
        close = true;
    }
    if primary_pressed && armed {
        if let (Some(sec), Some(item)) = (hov_section, hov_item) {
            let entry = &req.sections[sec].items[item];
            if entry.enabled {
                chosen = Some(entry.action.clone());
            }
        } else if hover_pos.is_some_and(|pt| {
            let d = (pt - center).length();
            d < HOLE_R || d > OUTER_R1
        }) {
            close = true;
        }
    }

    let area_resp = egui::Area::new(egui::Id::unique("radial_menu_area"))
        .fixed_pos(area.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let g = ui.painter_at(rect);
            // Sections.
            for (i, sec) in req.sections.iter().enumerate() {
                let t0 = i as f32 * step + 0.004;
                let t1 = (i + 1) as f32 * step - 0.004;
                let targeted = hot == Some(i);
                let any_enabled = sec.items.iter().any(|it| it.enabled);
                let fill = if targeted {
                    SEG_HOT
                } else if !any_enabled {
                    Color32::from_rgb(0x24, 0x24, 0x28)
                } else if i % 2 == 0 {
                    SEG
                } else {
                    SEG_ALT
                };
                segment(&g, center, INNER_R0, INNER_R1, t0, t1, fill);
                let mid = point_at(center, LABEL_R, (i as f32 + 0.5) * step);
                label(
                    &g,
                    &sec.label,
                    mid,
                    step * std::f32::consts::TAU * LABEL_R - 14.0,
                    if any_enabled { INK } else { INK_DIM },
                    targeted,
                );
            }
            // The hovered section's entries, in the outer arc.
            if let Some(sec_idx) = hot {
                let sec = &req.sections[sec_idx];
                let items = &sec.items;
                if !items.is_empty() {
                    // A soft disc behind the fan so labels stay readable over the tracks.
                    g.circle_filled(center, OUTER_R1 + 4.0, Color32::from_black_alpha(110));
                    for (i, sec) in req.sections.iter().enumerate() {
                        let t0 = i as f32 * step + 0.004;
                        let t1 = (i + 1) as f32 * step - 0.004;
                        let fill = if i == sec_idx { SEG_HOT } else { SEG };
                        segment(&g, center, INNER_R0, INNER_R1, t0, t1, fill);
                        let mid = point_at(center, LABEL_R, (i as f32 + 0.5) * step);
                        label(
                            &g,
                            &sec.label,
                            mid,
                            step * std::f32::consts::TAU * LABEL_R - 14.0,
                            INK,
                            i == sec_idx,
                        );
                    }
                    let istep = step / items.len() as f32;
                    for (j, item) in items.iter().enumerate() {
                        let t0 = sec_idx as f32 * step + j as f32 * istep + 0.004;
                        let t1 = (j + 1) as f32 * istep + sec_idx as f32 * step - 0.004;
                        let fill = if hov_item == Some(j) && item.enabled {
                            SEG_HOT_ITEM
                        } else if item.enabled {
                            SEG_ALT
                        } else {
                            Color32::from_rgb(0x24, 0x24, 0x28)
                        };
                        segment(&g, center, OUTER_R0, OUTER_R1, t0, t1, fill);
                        let mid = point_at(
                            center,
                            ITEM_R,
                            sec_idx as f32 * step + (j as f32 + 0.5) * istep,
                        );
                        let ink = if item.enabled { INK } else { INK_DIM };
                        label(
                            &g,
                            &item.label,
                            mid,
                            istep * std::f32::consts::TAU * ITEM_R - 12.0,
                            ink,
                            hov_item == Some(j),
                        );
                        if item.checked {
                            let dot = point_at(
                                center,
                                OUTER_R0 + 9.0,
                                sec_idx as f32 * step + (j as f32 + 0.5) * istep,
                            );
                            g.circle_filled(dot, 3.0, INK);
                        }
                    }
                }
            }
            // The hole.
            g.circle_filled(center, HOLE_R, Color32::from_rgb(0x22, 0x22, 0x26));
            g.circle_stroke(center, HOLE_R, Stroke::new(1.0, EDGE));
        });
    let _ = area_resp;
    (chosen, close)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_run_clockwise_from_the_top() {
        let c = pos2(100.0, 100.0);
        assert!((angle_of(c, pos2(100.0, 20.0))).abs() < 0.01, "top");
        assert!(
            (angle_of(c, pos2(180.0, 100.0)) - 0.25).abs() < 0.01,
            "right"
        );
        assert!(
            (angle_of(c, pos2(100.0, 180.0)) - 0.5).abs() < 0.01,
            "bottom"
        );
        assert!((angle_of(c, pos2(20.0, 100.0)) - 0.75).abs() < 0.01, "left");
        // A point due top maps back to the top of the ring.
        let top = point_at(c, 80.0, 0.0);
        assert!((top - pos2(100.0, 20.0)).length() < 0.5);
    }
}
