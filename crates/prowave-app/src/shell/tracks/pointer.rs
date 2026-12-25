//! A press in the lanes: what it lands on decides, with the tool in hand, which gesture begins.
//! The gestures themselves are the studio's; this turns the pointer into its beats and rows.

use gpui::{App, Context, Modifiers, MouseButton, MouseDownEvent, Window};
use prowave_document::model::{Project, TrackKind};
use prowave_studio::tracks_area::{self as area, tools, CtxAction, Span, TrackTool};

use super::geometry::{Geo, Hit, Part};
use crate::shell::Shell;

/// How far the pointer goes before a press becomes a drag, in points.
pub(super) const DRAG_FROM: f32 = 3.0;

/// The keys a gesture reads.
#[derive(Clone, Copy, Default)]
pub(in crate::shell) struct Keys {
    pub shift: bool,
    /// Command, or Control elsewhere.
    pub command: bool,
    pub alt: bool,
    /// Control with Shift: the Fade tool reshapes a fade.
    pub reshape: bool,
}

impl Keys {
    pub fn of(m: Modifiers, cx: &App) -> Self {
        Self {
            shift: m.shift,
            command: m.secondary(cx),
            alt: m.alt,
            reshape: m.control && m.shift,
        }
    }
}

/// A gesture in the lanes, from its press to its release.
pub(in crate::shell) struct Gesture {
    pub kind: Kind,
    /// Where the button went down, in the lanes' own points.
    pub from: (f32, f32),
    /// The pointer went further than a click allows.
    pub moved: bool,
    pub tool: TrackTool,
    pub keys: Keys,
    pub clicks: usize,
}

pub(in crate::shell) enum Kind {
    /// On a region, `drag` being what moving the pointer does.
    Region {
        at: (usize, usize),
        part: Part,
        drag: Drag,
    },
    /// On an empty stretch of a lane: a click selects its track.
    Lane(Option<usize>),
    /// The Pointer on empty lanes: a box that selects the regions it touches.
    Rubber(Vec<(usize, usize)>),
    Pencil(usize),
    /// The lower edge of a track: its height.
    Height(usize),
    Marquee,
    Zoom,
    Solo,
    Alternative(usize, usize),
    Toggle(usize, usize),
    /// An automation lane: its track and, for region automation, its region.
    Automation {
        track: usize,
        region: Option<usize>,
    },
    /// A swipe along a take's row.
    Swipe((usize, usize), usize),
}

/// What dragging on a region does.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::shell) enum Drag {
    /// Not decided until the pointer has gone far enough.
    Pending,
    /// The tool only clicks.
    None,
    Move,
    /// Moving copies of the selection.
    Copy((usize, usize)),
    Resize,
    Loop,
    Gain,
    Content,
    Fade,
    Flex {
        marker: usize,
        seconds: f64,
    },
}

/// Where the pointer is along the whole region, as the flex functions read it.
pub(super) fn span(p: &Project, geo: &Geo, (t, r): (usize, usize)) -> Span {
    let full = geo.region(p, t, r);
    Span {
        left: full.x,
        width: full.w,
    }
}

/// Whether `tool` selects, moves, resizes and loops regions.
pub(super) fn points(tool: TrackTool) -> bool {
    matches!(tool, TrackTool::Pointer | TrackTool::Pencil)
}

/// Whether a click with `tool` acts on the region and selects nothing.
fn acts_alone(tool: TrackTool) -> bool {
    !matches!(
        tool,
        TrackTool::Pointer | TrackTool::Pencil | TrackTool::Fade
    )
}

impl Gesture {
    /// Whether a release without a drag selects the region under it.
    pub fn selects(&self) -> bool {
        !acts_alone(self.tool)
    }
}

impl Shell {
    /// The snap grid of the lanes as they are now.
    pub(super) fn grid(&self, geo: &Geo) -> area::Grid {
        let (p, v) = (&self.session.project, &self.session.ui.tracks);
        area::Grid::new(p, v, geo.ppb, geo.beat_of(v.scroll_x))
    }

    /// The tool in hand for a press: the Command-click tool while Command is held.
    fn tool_in_hand(&mut self, command: bool) -> TrackTool {
        let v = &mut self.session.ui.tracks;
        v.tools.swapped = v.tools.command_tool.filter(|_| command);
        v.tools.swapped.unwrap_or(v.tool)
    }

    /// A button went down at (`x`, `y`) of the lanes.
    pub(super) fn lanes_down(
        &mut self,
        event: &MouseDownEvent,
        (x, y): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A rename under way takes its name first.
        self.commit_region_name(window, cx);
        let geo = Geo::new(&self.session);
        let hit = geo.hit(&self.session.project, x, y);
        let keys = Keys::of(event.modifiers, cx);
        match event.button {
            MouseButton::Right if self.automation_right(&geo, (x, y), window, cx) => {}
            MouseButton::Right => self.lanes_menu(&geo, hit, (x, y), event.position, window, cx),
            MouseButton::Left => {
                let tool = self.tool_in_hand(keys.command);
                let gesture = Gesture {
                    kind: Kind::Lane(None),
                    from: (x, y),
                    moved: false,
                    tool,
                    keys,
                    clicks: event.click_count,
                };
                self.press(&geo, hit, gesture, window, cx);
            }
            _ => {}
        }
    }

    fn press(
        &mut self,
        geo: &Geo,
        hit: Hit,
        mut gesture: Gesture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (x, y) = gesture.from;
        // The lanes lie over the regions.
        let lane = self
            .automation_at(geo, (x, y), gesture.tool, window)
            .filter(|_| !matches!(hit, Hit::Edge(_)));
        if let Some(lane) = lane {
            gesture.kind = lane;
            self.tracks.gesture = Some(gesture);
            self.driver.dragging = true;
            self.tick(window, cx);
            return;
        }
        let beat = geo.beat_of(x);
        let snapped = self.grid(geo).snap(beat);
        let tool = gesture.tool;
        let (session, clicks) = (&mut self.session, gesture.clicks);
        let (p, s) = (&mut session.project, &mut session.ui);
        let v = &mut s.tracks;
        gesture.kind = match hit {
            Hit::Edge(i) => {
                if clicks >= 2 {
                    if let Some(track) = p.tracks.get_mut(i) {
                        track.height = 1.0;
                    }
                }
                Kind::Height(i)
            }
            _ if tool == TrackTool::Zoom => Kind::Zoom,
            // The Marquee tool works on time, not on regions.
            _ if tool == TrackTool::Marquee => {
                if let Some(row) = geo.row_at(y) {
                    v.marquee.begin((snapped, row), gesture.keys.shift);
                }
                Kind::Marquee
            }
            Hit::Alternative(t, k) => Kind::Alternative(t, k),
            Hit::TakeToggle(t, r) => Kind::Toggle(t, r),
            Hit::TakeRow(t, r, take) => Kind::Swipe((t, r), take),
            Hit::Region(t, r, part) if tool == TrackTool::Solo => {
                v.spotlight_was = prowave_studio::spotlight::begin(p, (t, r), beat);
                let _ = part;
                Kind::Solo
            }
            Hit::Region(t, r, part) => {
                if tool == TrackTool::Flex {
                    // The marker under the pointer is made here and dragged afterwards.
                    let mut changed = false;
                    let full = span(p, geo, (t, r));
                    tools::flex_marker(p, (t, r), full, x, &mut changed);
                    if changed {
                        p.song_rev += 1;
                    }
                }
                Kind::Region {
                    at: (t, r),
                    part,
                    drag: Drag::Pending,
                }
            }
            Hit::Lane(row) => {
                if clicks >= 2 {
                    if let Some(row) = row {
                        area::add_drummer_region(p, v, row, beat);
                    }
                }
                match row {
                    Some(row) if tool == TrackTool::Pencil && area::pencil_takes(p, row) => {
                        Kind::Pencil(row)
                    }
                    _ if tool == TrackTool::Pointer => {
                        let base = if gesture.keys.shift || gesture.keys.command {
                            v.selection()
                        } else {
                            Vec::new()
                        };
                        Kind::Rubber(base)
                    }
                    _ => Kind::Lane(row),
                }
            }
        };
        self.tracks.gesture = Some(gesture);
        self.driver.dragging = true;
        self.tick(window, cx);
    }

    /// The right button: the menu of the region or of the lane under it.
    fn lanes_menu(
        &mut self,
        geo: &Geo,
        hit: Hit,
        (x, y): (f32, f32),
        at: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (p, v) = (&mut self.session.project, &mut self.session.ui.tracks);
        let items = match hit {
            Hit::Region(t, r, _) | Hit::TakeToggle(t, r) => {
                area::grab_region(p, v, (t, r));
                area::region_menu(p, t, r)
            }
            Hit::TakeRow(..) | Hit::Alternative(..) => return,
            Hit::Edge(_) | Hit::Lane(_) => {
                let bar = area::bar_of(p, geo.beat_of(x));
                area::click_lane(p, v, geo.row_at(y), Some(bar));
                area::lane_menu(p, v.lane_menu)
            }
        };
        self.context_menu(items, at, window, cx);
    }

    /// Runs what was chosen in a right-click menu of the Tracks area.
    pub(in crate::shell) fn run_ctx(
        &mut self,
        action: CtxAction,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        let lanes_w = self.session.ui.tracks.lanes_w;
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        // Show Spectrogram opens its window here: the studio hands it back.
        if let Some(CtxAction::ShowSpectrogram(t, r)) = area::apply_ctx(action, p, s, lanes_w) {
            self.open_spectrogram(t, r);
        }
    }

    /// Whether dragging on region `at` sets fades.
    pub(super) fn fades(&self, gesture: &Gesture, at: (usize, usize)) -> bool {
        gesture.tool == TrackTool::Fade
            && self
                .session
                .project
                .tracks
                .get(at.0)
                .is_some_and(|t| t.kind == TrackKind::Audio)
    }
}
