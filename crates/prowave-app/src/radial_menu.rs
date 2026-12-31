//! The radial context menu, modelled on MorningDaw's: a ring of icon segments around a
//! titled centre disc. Hovering a segment that has children either turns the ring into
//! that submenu (at the top level, after a short dwell — the centre disc then says where
//! you are and takes you ``Back to'' the parent), or fans the children out in an arc
//! beyond the segment (deeper levels). Clicking the centre goes back a level (or closes
//! at the top), Escape likewise, a click outside the ring closes it, and clicking an
//! entry chooses it.
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke};

const CENTER_R: f32 = 54.0;
const BAND_R0: f32 = 62.0;
const BAND_R1: f32 = 110.0;
const FAN_R0: f32 = 118.0;
const FAN_R1: f32 = 168.0;
const OUTER: f32 = 178.0;
const ICON_R: f32 = 80.0;
const FAN_ICON_R: f32 = 132.0;
/** How long a top-level segment must be hovered before the ring becomes its submenu. */
const DWELL: f64 = 0.22;

const SEG: Color32 = Color32::from_rgb(0x2e, 0x2e, 0x33);
const SEG_ALT: Color32 = Color32::from_rgb(0x36, 0x36, 0x3b);
const SEG_OFF: Color32 = Color32::from_rgb(0x26, 0x26, 0x2a);
const SEG_HOT: Color32 = Color32::from_rgb(0x3d, 0x3d, 0x44);
const DISC: Color32 = Color32::from_rgb(0x3f, 0x3f, 0x46);
const DISC_HOT: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x52);
const ACCENT: Color32 = Color32::from_rgb(0xe0, 0x8a, 0x3c);
const EDGE: Color32 = Color32::from_rgb(0x15, 0x15, 0x17);
const INK: Color32 = Color32::from_rgb(0xe8, 0xe8, 0xe8);
const INK_DIM: Color32 = Color32::from_rgb(0x7d, 0x7d, 0x82);
const CENTER_BG: Color32 = Color32::from_rgb(0x25, 0x25, 0x29);

/// The little picture in a segment's disc (drawn strokes, no font glyphs).
#[derive(Clone, Copy, PartialEq)]
pub enum RadialIcon {
    /// A filled disc of this colour (colour choices).
    Color(Color32),
    /// A plain filled dot.
    Dot,
    Pencil,
    Trash,
    Palette,
    Grid,
    Folder,
    Doc,
    Copy,
    Plus,
    Link,
    Clock,
    Wave,
    Gear,
    Speaker,
    Mic,
    Music,
    Import,
    Paste,
    Branch,
    Cpu,
    Routing,
    Tag,
}

/// One entry of the ring: a leaf (an action), a submenu (children), or greyed out.
#[derive(Clone)]
pub struct RadialNode<A> {
    pub label: String,
    pub icon: RadialIcon,
    /// What choosing it does; `None` for a submenu or a greyed entry.
    pub action: Option<A>,
    pub enabled: bool,
    pub checked: bool,
    pub children: Vec<RadialNode<A>>,
}

impl<A> RadialNode<A> {
    /// A leaf that does `action` when chosen.
    pub fn leaf(label: String, icon: RadialIcon, action: A) -> Self {
        Self {
            label,
            icon,
            action: Some(action),
            enabled: true,
            checked: false,
            children: Vec::new(),
        }
    }
    /// A leaf that is checked (the current tool, input, bus, ...).
    pub fn ticked(label: String, icon: RadialIcon, action: A, checked: bool) -> Self {
        Self {
            checked,
            ..Self::leaf(label, icon, action)
        }
    }
    /// A leaf with its own enabled and checked state.
    pub fn choice(
        label: String,
        icon: RadialIcon,
        action: A,
        enabled: bool,
        checked: bool,
    ) -> Self {
        Self {
            label,
            icon,
            action: Some(action),
            enabled,
            checked,
            children: Vec::new(),
        }
    }
    /// A submenu: hovering turns the ring into its children.
    pub fn node(label: String, icon: RadialIcon, children: Vec<RadialNode<A>>) -> Self {
        Self {
            label,
            icon,
            action: None,
            enabled: true,
            checked: false,
            children,
        }
    }
    /// A greyed entry that only shows the layout (no action exists for it here).
    pub fn grey(label: String, icon: RadialIcon) -> Self {
        Self {
            label,
            icon,
            action: None,
            enabled: false,
            checked: false,
            children: Vec::new(),
        }
    }
    /// A submenu whose entries are all greyed (it opens, but nothing can be chosen).
    pub fn grey_node(label: String, icon: RadialIcon, children: Vec<RadialNode<A>>) -> Self {
        Self {
            label,
            icon,
            action: None,
            enabled: false,
            checked: false,
            children,
        }
    }
    fn has_children(&self) -> bool {
        !self.children.is_empty()
    }
    fn pickable(&self) -> bool {
        self.enabled && self.action.is_some()
    }
}

/// The whole menu: the centre disc's title and subtitle, and the top-level ring.
#[derive(Clone)]
pub struct RadialMenu<A> {
    pub title: String,
    pub subtitle: String,
    pub children: Vec<RadialNode<A>>,
}

/// An open radial menu: where it opened, the tree, the level path, and the hover.
#[derive(Clone)]
struct RadialRequest<A> {
    at: Pos2,
    born: f64,
    menu: RadialMenu<A>,
    /// Indices from the top level down to the ring now showing.
    path: Vec<usize>,
    hovered: Option<usize>,
    hover_since: f64,
}

fn state_id() -> egui::Id {
    egui::Id::unique("radial_menu_state")
}

/// Opens the radial menu at `at` (replacing any that is open).
pub fn open<A>(ctx: &egui::Context, at: Pos2, menu: RadialMenu<A>)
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
                menu,
                path: Vec::new(),
                hovered: None,
                hover_since: born,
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

/// The children of the level at `path` (the menu's own at the top).
fn level_children<'a, A>(menu: &'a RadialMenu<A>, path: &[usize]) -> &'a [RadialNode<A>] {
    let mut level = &menu.children[..];
    for &i in path {
        match level.get(i) {
            Some(node) => level = &node.children,
            None => return &[],
        }
    }
    level
}

/// (title, subtitle) for the centre disc at `path`.
fn centre_text<A>(req: &RadialRequest<A>) -> (String, String) {
    if req.path.is_empty() {
        return (req.menu.title.clone(), req.menu.subtitle.clone());
    }
    let mut node = &req.menu.children[req.path[0]];
    let mut parent_title = req.menu.title.clone();
    for &i in &req.path[1..] {
        parent_title = node.label.clone();
        node = &node.children[i];
    }
    (node.label.clone(), format!("Back to {}", parent_title))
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

/// The point at `turns` around `c` on radius `r` (turns may leave 0..1; trig copes).
fn point_at(c: Pos2, r: f32, turns: f32) -> Pos2 {
    let a = turns * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    pos2(c.x + r * a.cos(), c.y + r * a.sin())
}

/// One ring segment as a filled polygon with an edge.
fn segment(g: &Painter, c: Pos2, r0: f32, r1: f32, t0: f32, t1: f32, fill: Color32) {
    let steps = 12;
    let mut pts: Vec<Pos2> = Vec::with_capacity(2 * steps + 2);
    for i in 0..=steps {
        pts.push(point_at(c, r1, t0 + (t1 - t0) * i as f32 / steps as f32));
    }
    for i in (0..=steps).rev() {
        pts.push(point_at(c, r0, t0 + (t1 - t0) * i as f32 / steps as f32));
    }
    g.add(Shape::convex_polygon(pts, fill, Stroke::new(1.0, EDGE)));
}

fn label(g: &Painter, text: &str, at: Pos2, max_w: f32, color: Color32, size: f32) {
    if text.is_empty() {
        return;
    }
    let font = FontId::proportional(size);
    let shown = crate::mixer::elide(g, text, &font, max_w);
    g.text(at, Align2::CENTER_CENTER, shown, font, color);
}

/// Draws one little icon centred at `c`, about 14 px across, in `ink`.
fn icon(g: &Painter, icon: RadialIcon, c: Pos2, ink: Color32) {
    let st = Stroke::new(1.6, ink);
    let line = |a: Pos2, b: Pos2| g.line_segment([a, b], st);
    let rect = |min: Pos2, max: Pos2| {
        g.rect_stroke(
            Rect::from_min_max(min, max),
            1.0,
            st,
            egui::StrokeKind::Inside,
        );
    };
    let circle = |r: f32| g.circle_stroke(c, r, st);
    let dot = |at: Pos2, r: f32| g.circle_filled(at, r, ink);
    let v = |dx: f32, dy: f32| pos2(c.x + dx, c.y + dy);
    match icon {
        RadialIcon::Dot => {
            dot(c, 3.0);
        }
        RadialIcon::Color(color) => {
            g.circle_filled(c, 6.5, color);
            g.circle_stroke(c, 6.5, Stroke::new(1.0, EDGE));
        }
        RadialIcon::Pencil => {
            line(v(-4.5, 5.5), v(3.5, -4.5));
            line(v(3.5, -4.5), v(6.0, -6.0));
            line(v(6.0, -6.0), v(-4.5, 5.5));
            line(v(-1.5, 2.5), v(3.0, -2.0));
        }
        RadialIcon::Trash => {
            rect(v(-4.0, -2.0), v(4.0, 6.0));
            line(v(-5.5, -3.5), v(5.5, -3.5));
            line(v(-1.5, -3.5), v(-1.5, -6.0));
            line(v(1.5, -3.5), v(1.5, -6.0));
            line(v(-1.5, 0.0), v(-1.5, 3.5));
            line(v(1.5, 0.0), v(1.5, 3.5));
        }
        RadialIcon::Palette => {
            circle(5.5);
            dot(v(-2.0, -2.0), 1.3);
            dot(v(2.5, -1.0), 1.3);
            dot(v(-1.0, 2.5), 1.3);
        }
        RadialIcon::Grid => {
            for dx in [-4.5f32, 0.5] {
                for dy in [-4.5f32, 0.5] {
                    rect(v(dx, dy), v(dx + 4.0, dy + 4.0));
                }
            }
        }
        RadialIcon::Folder => {
            rect(v(-6.0, -3.0), v(6.0, 5.0));
            line(v(-6.0, -3.0), v(-2.5, -3.0));
            line(v(-2.5, -3.0), v(-1.0, -5.5));
            line(v(-1.0, -5.5), v(6.0, -5.5));
        }
        RadialIcon::Doc => {
            rect(v(-4.0, -6.0), v(4.0, 6.0));
            line(v(4.0, -6.0), v(1.5, -6.0));
            line(v(1.5, -6.0), v(1.5, -3.5));
            line(v(1.5, -3.5), v(4.0, -3.5));
        }
        RadialIcon::Copy => {
            rect(v(-1.0, -5.5), v(6.0, 2.5));
            rect(v(-6.0, -2.5), v(1.0, 5.5));
        }
        RadialIcon::Plus => {
            line(v(-5.0, 0.0), v(5.0, 0.0));
            line(v(0.0, -5.0), v(0.0, 5.0));
        }
        RadialIcon::Link => {
            g.circle_stroke(v(-2.5, 0.0), 3.2, st);
            g.circle_stroke(v(2.5, 0.0), 3.2, st);
        }
        RadialIcon::Clock => {
            circle(5.5);
            line(c, v(0.0, -3.5));
            line(c, v(2.5, 1.5));
        }
        RadialIcon::Wave => {
            for (i, h) in [-3.0f32, 6.0, -5.0, 3.0, -2.0].into_iter().enumerate() {
                let x = -5.0 + i as f32 * 2.5;
                line(v(x, -h / 2.0), v(x, h / 2.0));
            }
        }
        RadialIcon::Gear => {
            circle(3.2);
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::TAU / 6.0;
                line(
                    v(3.2 * a.cos(), 3.2 * a.sin()),
                    v(6.0 * a.cos(), 6.0 * a.sin()),
                );
            }
        }
        RadialIcon::Speaker => {
            g.add(Shape::convex_polygon(
                vec![
                    v(-5.0, -1.5),
                    v(-1.5, -1.5),
                    v(2.5, -5.0),
                    v(2.5, 5.0),
                    v(-1.5, 1.5),
                    v(-5.0, 1.5),
                ],
                Color32::TRANSPARENT,
                st,
            ));
            for r in [3.5f32, 5.5] {
                for i in 0..=4 {
                    let a0 = -0.9 + i as f32 * 0.45;
                    let a1 = -0.9 + (i + 1) as f32 * 0.45;
                    let p = |a: f32| v(1.0 + r * a.cos(), r * a.sin());
                    line(p(a0), p(a1));
                }
            }
        }
        RadialIcon::Mic => {
            rect(v(-2.2, -6.0), v(2.2, 1.0));
            line(v(-4.5, -0.5), v(-4.5, 1.5));
            line(v(-4.5, 1.5), v(4.5, 1.5));
            line(v(4.5, 1.5), v(4.5, -0.5));
            line(v(0.0, 1.5), v(0.0, 5.5));
            line(v(-3.0, 5.5), v(3.0, 5.5));
        }
        RadialIcon::Music => {
            dot(v(-3.0, 3.5), 2.4);
            line(v(-0.8, 3.5), v(-0.8, -5.0));
            line(v(-0.8, -5.0), v(4.5, -3.5));
            line(v(4.5, -3.5), v(4.5, 3.0));
            dot(v(4.5, 3.5), 2.2);
        }
        RadialIcon::Import => {
            line(v(0.0, -6.0), v(0.0, 1.5));
            line(v(-3.0, -1.5), v(0.0, 1.5));
            line(v(3.0, -1.5), v(0.0, 1.5));
            line(v(-5.5, 2.5), v(-5.5, 5.5));
            line(v(-5.5, 5.5), v(5.5, 5.5));
            line(v(5.5, 5.5), v(5.5, 2.5));
        }
        RadialIcon::Paste => {
            rect(v(-4.5, -5.0), v(4.5, 6.0));
            rect(v(-2.0, -6.5), v(2.0, -3.5));
        }
        RadialIcon::Branch => {
            dot(v(0.0, -4.5), 2.0);
            dot(v(-3.5, 4.0), 2.0);
            dot(v(3.5, 4.0), 2.0);
            line(v(0.0, -2.5), v(0.0, 0.5));
            line(v(-3.5, 0.5), v(3.5, 0.5));
            line(v(-3.5, 0.5), v(-3.5, 2.0));
            line(v(3.5, 0.5), v(3.5, 2.0));
        }
        RadialIcon::Cpu => {
            rect(v(-3.5, -3.5), v(3.5, 3.5));
            rect(v(-1.5, -1.5), v(1.5, 1.5));
            for x in [-2.0f32, 0.0, 2.0] {
                line(v(x, -3.5), v(x, -5.5));
                line(v(x, 3.5), v(x, 5.5));
                line(v(-3.5, x), v(-5.5, x));
                line(v(3.5, x), v(5.5, x));
            }
        }
        RadialIcon::Routing => {
            dot(v(-4.5, -3.5), 2.0);
            dot(v(4.5, 0.0), 2.0);
            dot(v(-4.5, 3.5), 2.0);
            line(v(-2.5, -3.0), v(2.5, -0.5));
            line(v(-2.5, 3.0), v(2.5, 0.5));
        }
        RadialIcon::Tag => {
            g.add(Shape::convex_polygon(
                vec![
                    v(-5.5, -3.5),
                    v(1.0, -3.5),
                    v(5.5, 1.0),
                    v(1.0, 5.5),
                    v(-5.5, 5.5),
                ],
                Color32::TRANSPARENT,
                st,
            ));
            dot(v(-2.5, -0.5), 1.4);
        }
    }
}

fn draw<A>(ctx: &egui::Context, req: &mut RadialRequest<A>) -> (Option<A>, bool)
where
    A: Clone + Send + Sync + 'static,
{
    let children = level_children(&req.menu, &req.path).to_vec();
    let n = children.len();
    if n == 0 {
        return (None, true);
    }
    // Keep the whole ring (and a possible fan) on screen.
    let outer = OUTER + 10.0;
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
    let at_top = req.path.is_empty();

    // What is under the pointer: a ring segment, a fan entry, the centre, or nothing.
    #[derive(Clone, Copy, PartialEq)]
    enum Hit {
        Centre,
        Segment(usize),
        Fan(usize),
        Outside,
    }
    let fan_of: Option<usize> = req
        .hovered
        .filter(|&i| children[i].has_children() && children[i].enabled);
    let fan_span = |count: usize, seg_span: f32| -> f32 {
        let want = count as f32 * 0.062;
        want.clamp(seg_span, 0.55)
    };
    let hit = match hover_pos {
        Some(pt) => {
            let d = (pt - center).length();
            let turn = angle_of(center, pt);
            if d <= CENTER_R {
                Hit::Centre
            } else if (BAND_R0..=BAND_R1).contains(&d) {
                Hit::Segment(((turn / step).floor() as usize).min(n - 1))
            } else if (FAN_R0..=FAN_R1).contains(&d) {
                match fan_of {
                    Some(sec) => {
                        let mid = (sec as f32 + 0.5) * step;
                        let span = fan_span(children[sec].children.len(), step);
                        let mut rel = turn - (mid - span / 2.0);
                        if rel < 0.0 {
                            rel += 1.0;
                        }
                        if rel < span {
                            Hit::Fan(((rel / span) * children[sec].children.len() as f32) as usize)
                        } else {
                            Hit::Outside
                        }
                    }
                    None => Hit::Outside,
                }
            } else {
                Hit::Outside
            }
        }
        None => Hit::Outside,
    };

    // Hover tracking for the dwell-descend and the fan preview.
    let band_hover = match hit {
        Hit::Segment(i) => Some(i),
        _ => None,
    };
    if band_hover != req.hovered {
        req.hovered = band_hover;
        req.hover_since = now;
    }
    let dwell_done = req.hovered.is_some_and(|_| now - req.hover_since >= DWELL);
    let mut descend: Option<usize> = None;
    if at_top && dwell_done {
        if let Some(i) = req.hovered {
            if children[i].has_children() && children[i].enabled {
                descend = Some(i);
            }
        }
    }
    if let Some(i) = descend {
        req.path.push(i);
        req.hovered = None;
        req.hover_since = now;
        return (None, false);
    }

    let mut chosen: Option<A> = None;
    let mut close = false;
    if escape {
        if req.path.pop().is_none() {
            close = true;
        }
    } else if primary_pressed && armed {
        match hit {
            Hit::Centre => {
                if req.path.pop().is_none() {
                    close = true;
                }
            }
            Hit::Outside => close = true,
            Hit::Segment(i) => {
                let node = &children[i];
                if node.has_children() && node.enabled {
                    req.path.push(i);
                    req.hovered = None;
                    req.hover_since = now;
                } else if node.pickable() {
                    chosen = node.action.clone();
                }
            }
            Hit::Fan(j) => {
                if let Some(sec) = fan_of {
                    if let Some(node) = children[sec].children.get(j) {
                        if node.pickable() {
                            chosen = node.action.clone();
                        }
                    }
                }
            }
        }
    }

    let fan_sec = fan_of;
    let area_resp = egui::Area::new(egui::Id::unique("radial_menu_area"))
        .fixed_pos(area.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let g = ui.painter_at(rect);
            // A soft disc behind everything so labels stay readable over the tracks.
            g.circle_filled(center, OUTER, Color32::from_black_alpha(120));
            let seg_w = step * std::f32::consts::TAU * BAND_R1;
            for (i, node) in children.iter().enumerate() {
                let targeted = req.hovered == Some(i);
                let fill = if !node.enabled {
                    SEG_OFF
                } else if targeted {
                    SEG_HOT
                } else if i % 2 == 0 {
                    SEG
                } else {
                    SEG_ALT
                };
                segment(
                    &g,
                    center,
                    BAND_R0,
                    BAND_R1,
                    i as f32 * step + 0.003,
                    (i + 1) as f32 * step - 0.003,
                    fill,
                );
                let mid = point_at(center, ICON_R, (i as f32 + 0.5) * step);
                let disc = g.circle_filled(mid, 13.5, if targeted { DISC_HOT } else { DISC });
                let _ = disc;
                if targeted && node.enabled {
                    g.circle_stroke(mid, 13.5, Stroke::new(2.0, ACCENT));
                }
                if node.has_children() && node.enabled {
                    // A chevron tick toward the outside: more lives here.
                    let tip = point_at(center, BAND_R1 - 5.0, (i as f32 + 0.5) * step);
                    let dir = (tip - center).normalized();
                    let side = vec2(-dir.y, dir.x);
                    g.line_segment(
                        [tip - dir * 4.0 + side * 3.0, tip + dir * 2.0],
                        Stroke::new(1.6, INK_DIM),
                    );
                    g.line_segment(
                        [tip - dir * 4.0 - side * 3.0, tip + dir * 2.0],
                        Stroke::new(1.6, INK_DIM),
                    );
                }
                let ink = if node.enabled { INK } else { INK_DIM };
                icon(&g, node.icon, mid, ink);
                if node.checked {
                    let at = point_at(center, ICON_R, (i as f32 + 0.5) * step) + vec2(10.0, -10.0);
                    g.circle_filled(at, 3.2, ACCENT);
                }
                let lp = point_at(center, BAND_R1 - 9.0, (i as f32 + 0.5) * step);
                label(&g, &node.label, lp, seg_w - 18.0, ink, 11.0);
            }
            // The fan beyond the hovered segment (deeper levels, and the top-level preview).
            if let Some(sec_idx) = fan_sec {
                let items = &children[sec_idx].children;
                if !items.is_empty() {
                    let mid_turn = (sec_idx as f32 + 0.5) * step;
                    let span = fan_span(items.len(), step);
                    let start = mid_turn - span / 2.0;
                    let istep = span / items.len() as f32;
                    let fan_hot = match hit {
                        Hit::Fan(j) => Some(j),
                        _ => None,
                    };
                    for (j, item) in items.iter().enumerate() {
                        let t0 = start + j as f32 * istep + 0.003;
                        let t1 = start + (j + 1) as f32 * istep - 0.003;
                        let fill = if !item.enabled {
                            SEG_OFF
                        } else if fan_hot == Some(j) {
                            SEG_HOT
                        } else {
                            SEG_ALT
                        };
                        segment(&g, center, FAN_R0, FAN_R1, t0, t1, fill);
                        let mid = point_at(center, FAN_ICON_R, start + (j as f32 + 0.5) * istep);
                        g.circle_filled(
                            mid,
                            12.0,
                            if fan_hot == Some(j) { DISC_HOT } else { DISC },
                        );
                        if fan_hot == Some(j) && item.enabled {
                            g.circle_stroke(mid, 12.0, Stroke::new(2.0, ACCENT));
                        }
                        let ink = if item.enabled { INK } else { INK_DIM };
                        icon(&g, item.icon, mid, ink);
                        if item.checked {
                            g.circle_filled(mid + vec2(9.0, -9.0), 3.0, ACCENT);
                        }
                        let lp = point_at(center, FAN_R1 - 9.0, start + (j as f32 + 0.5) * istep);
                        label(
                            &g,
                            &item.label,
                            lp,
                            istep * std::f32::consts::TAU * FAN_R1 - 16.0,
                            ink,
                            10.5,
                        );
                    }
                }
            }
            // The centre disc.
            g.circle_filled(center, CENTER_R, CENTER_BG);
            g.circle_stroke(center, CENTER_R, Stroke::new(1.2, EDGE));
            let (title, subtitle) = centre_text(req);
            label(
                &g,
                &title,
                center + vec2(0.0, -6.0),
                CENTER_R * 2.0 - 14.0,
                INK,
                13.0,
            );
            if !subtitle.is_empty() {
                label(
                    &g,
                    &subtitle,
                    center + vec2(0.0, 9.0),
                    CENTER_R * 2.0 - 18.0,
                    INK_DIM,
                    10.0,
                );
            }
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
        assert!(angle_of(c, pos2(100.0, 20.0)).abs() < 0.01, "top");
        assert!(
            (angle_of(c, pos2(180.0, 100.0)) - 0.25).abs() < 0.01,
            "right"
        );
        assert!(
            (angle_of(c, pos2(100.0, 180.0)) - 0.5).abs() < 0.01,
            "bottom"
        );
        assert!((angle_of(c, pos2(20.0, 100.0)) - 0.75).abs() < 0.01, "left");
        let top = point_at(c, 80.0, 0.0);
        assert!((top - pos2(100.0, 20.0)).length() < 0.5);
    }

    #[test]
    fn centre_text_names_the_level_and_the_way_back() {
        let menu = RadialMenu {
            title: "TRACK".to_string(),
            subtitle: "drum set".to_string(),
            children: vec![
                RadialNode::leaf("Rename".into(), RadialIcon::Pencil, 1),
                RadialNode::node(
                    "Organize".to_string(),
                    RadialIcon::Branch,
                    vec![
                        RadialNode::leaf("Group".into(), RadialIcon::Folder, 2),
                        RadialNode::node(
                            "Track Settings".to_string(),
                            RadialIcon::Gear,
                            vec![RadialNode::grey("Copy".into(), RadialIcon::Copy)],
                        ),
                    ],
                ),
            ],
        };
        let req = RadialRequest {
            at: pos2(0.0, 0.0),
            born: 0.0,
            menu,
            path: vec![],
            hovered: None,
            hover_since: 0.0,
        };
        assert_eq!(
            centre_text(&req),
            ("TRACK".to_string(), "drum set".to_string())
        );
        let req2 = RadialRequest {
            path: vec![1],
            ..req.clone()
        };
        assert_eq!(
            centre_text(&req2),
            ("Organize".to_string(), "Back to TRACK".to_string())
        );
        let req3 = RadialRequest {
            path: vec![1, 1],
            ..req
        };
        assert_eq!(
            centre_text(&req3),
            ("Track Settings".to_string(), "Back to Organize".to_string())
        );
        // The levels resolve.
        let menu2 = RadialMenu {
            title: "T".into(),
            subtitle: String::new(),
            children: vec![RadialNode::node(
                "Sub".to_string(),
                RadialIcon::Pencil,
                vec![RadialNode::leaf("Leaf".into(), RadialIcon::Pencil, 7)],
            )],
        };
        assert_eq!(level_children(&menu2, &[]).len(), 1);
        assert_eq!(level_children(&menu2, &[0])[0].label, "Leaf");
        assert!(level_children(&menu2, &[9]).is_empty());
    }
}
