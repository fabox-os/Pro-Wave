//! A press, a drag and a click on the global tracks' lanes, and their menus. The editing itself
//! is the studio's; this turns the pointer into its beats, bars and speeds.

use gpui::{
    Context, CursorStyle, DispatchPhase, Entity, Hitbox, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Window,
};
use prowave_document::model::Project;
use prowave_studio::arrangement_track::{self as arrangement, Drop};
use prowave_studio::session::Session;
use prowave_studio::tempo_track::{self as tempo, Scale};
use prowave_studio::{chord_track, marker_track, signature_track};
use prowave_ui_kit::Metrics;

use super::{rows, Across, Lane};
use crate::shell::tracks::geometry::Geo;
use crate::shell::tracks::pointer::DRAG_FROM;
use crate::shell::Shell;

/// How far from a tempo point it is still taken.
const POINT_REACH: f32 = 6.0;

/// What is under the pointer on one of the lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum Hit {
    /// A section of the arrangement, and whether its right edge.
    Section(usize, bool),
    Marker(usize),
    Chord(usize, bool),
    /// The signature block that starts at this bar.
    Signature(u32),
    /// A tempo point; the start tempo is 0.
    Tempo(usize),
    Empty,
}

/// A press on a lane until its release.
pub(in crate::shell) struct Gesture {
    pub(super) lane: Lane,
    pub(super) hit: Hit,
    from: (f32, f32),
    moved: bool,
    clicks: usize,
    /// What letting go of a dragged section would do.
    pub(super) drop: Option<Drop>,
    copy: bool,
    /// The bar of the dragged signature change, which moves under the pointer.
    bar: u32,
}

/// Each section with the left and right ends of its block.
pub(super) fn sections(p: &Project, a: Across) -> impl Iterator<Item = (usize, f32, f32)> + '_ {
    let sigs = p.sigs();
    p.arrangement.iter().enumerate().map(move |(i, s)| {
        let x = |bar: u32| a.x_of(sigs.bar_to_beats(f64::from(bar)));
        (i, x(s.start_bar), x(s.end_bar()))
    })
}

/// Each marker with its left end and the next one's.
pub(super) fn markers(p: &Project, a: Across) -> impl Iterator<Item = (usize, f32, f32)> + '_ {
    p.markers.iter().enumerate().map(move |(i, m)| {
        let next = p.markers.get(i + 1);
        (
            i,
            a.x_of(m.beat),
            next.map_or(a.width + 1.0, |n| a.x_of(n.beat)),
        )
    })
}

pub(super) fn chords_across(
    p: &Project,
    a: Across,
) -> impl Iterator<Item = (usize, f32, f32)> + '_ {
    let chords = p.chords.iter().enumerate();
    chords.map(move |(i, c)| (i, a.x_of(c.beat), a.x_of(c.end())))
}

/// Each signature block with its left and right ends.
pub(super) fn signatures(p: &Project, a: Across) -> Vec<(signature_track::Block, f32, f32)> {
    let blocks = signature_track::blocks(p);
    let x = |bar: u32| a.x_of(p.bar_to_beats(f64::from(bar - 1)));
    blocks
        .iter()
        .enumerate()
        .map(|(i, &b)| {
            let end = blocks.get(i + 1).map_or(a.width + 1.0, |n| x(n.bar));
            (b, x(b.bar), end)
        })
        .collect()
}

/// The Tempo lane's scale; the range stays put while one of its points is dragged.
pub(super) fn tempo_scale(shell: &mut Shell, top: f32, height: f32) -> Scale {
    let dragging = shell.session.ui.tracks.global.tempo_drag.is_some();
    let view = &mut shell.session.ui.tracks.global;
    Scale {
        top,
        height,
        range: view.tempo_range(&shell.session.project, dragging),
    }
}

/// The row of `lane` under the ruler: its top and height.
fn row(shell: &Shell, lane: Lane, m: &Metrics) -> Option<(f32, f32)> {
    let mut all = rows(&shell.session.ui, m).into_iter();
    all.find(|r| r.0 == lane).map(|r| (r.1, r.2))
}

fn across(shell: &Shell) -> Across {
    let width = f32::from(shell.tracks.global.view.get().size.width);
    Across::of(shell, width / shell.tracks.point.max(0.01))
}

/// What is at (`x`, `y`) of the canvas, and on which lane.
fn hit(shell: &mut Shell, m: &Metrics, (x, y): (f32, f32)) -> Option<(Lane, Hit)> {
    let (lane, top, height) = rows(&shell.session.ui, m)
        .into_iter()
        .find(|&(_, top, height)| y >= top && y < top + height)?;
    let a = across(shell);
    let scale = (lane == Lane::Tempo).then(|| tempo_scale(shell, top, height));
    let p = &shell.session.project;
    // The blocks leave a margin above and below them, which counts as empty.
    let inside = y >= top + 2.0 && y < top + height - 2.0;
    let found = match lane {
        Lane::Arrangement => sections(p, a)
            .filter(|_| inside)
            .find(|&(_, x0, x1)| x >= x0 + 0.5 && x < x1 - 0.5)
            .map(|(i, x0, x1)| Hit::Section(i, arrangement::on_edge(x0, x1, x))),
        Lane::Marker => markers(p, a)
            .filter(|_| inside)
            .find(|&(_, x0, x1)| x >= x0 && x < x1)
            .map(|(i, ..)| Hit::Marker(i)),
        Lane::Chord => chords_across(p, a)
            .filter(|_| inside)
            .find(|&(_, x0, x1)| x >= x0 && x < x1)
            .map(|(i, x0, x1)| Hit::Chord(i, chord_track::on_edge(x0, x1, x))),
        Lane::Signature => signatures(p, a)
            .into_iter()
            .filter(|_| inside)
            .find(|&(_, x0, x1)| x >= x0 && x < x1)
            .map(|(b, ..)| Hit::Signature(b.bar)),
        Lane::Tempo => scale.and_then(|scale| {
            let points = p.tempo_points();
            let near = |t: &prowave_document::model::TempoPoint| {
                (a.x_of(t.beat) - x).abs() <= POINT_REACH
                    && (scale.y_of(t.bpm) - y).abs() <= POINT_REACH
            };
            points.iter().rposition(near).map(Hit::Tempo)
        }),
        Lane::Movie => None,
    };
    Some((lane, found.unwrap_or(Hit::Empty)))
}

/// The "+" of a header.
pub(super) fn add(session: &mut Session, lane: Lane) {
    let (p, s) = (&mut session.project, &mut session.ui);
    match lane {
        Lane::Arrangement => s.arrangement.add(p, None),
        Lane::Chord => s.chords.add_at_playhead(p),
        Lane::Signature => {
            // At the playhead's bar; on the first bar it opens the song's own signature.
            let bar = p.beats_to_bar(p.position_beats).floor().max(0.0) as u32 + 1;
            signature_track::add_at(p, p.bar_to_beats(f64::from(bar - 1)));
            s.tracks.global.signature_edit = Some(bar);
        }
        Lane::Marker | Lane::Movie | Lane::Tempo => {}
    }
}

impl Shell {
    fn global_down(
        &mut self,
        event: &MouseDownEvent,
        at: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A rename under way takes its name first.
        self.commit_global_name(window, cx);
        self.commit_region_name(window, cx);
        let m = *cx.global::<Metrics>();
        let Some((lane, hit)) = hit(self, &m, at) else {
            return;
        };
        match event.button {
            MouseButton::Right => {
                self.open_global_menu(lane, hit, event.position, window, cx);
            }
            MouseButton::Left => {
                let s = &mut self.session.ui;
                let bar = match hit {
                    Hit::Section(i, _) => {
                        s.arrangement.selected = Some(i);
                        0
                    }
                    Hit::Chord(i, _) => {
                        s.chords.selected = Some(i);
                        0
                    }
                    Hit::Signature(bar) => bar,
                    _ => 0,
                };
                self.tracks.global.gesture = Some(Gesture {
                    lane,
                    hit,
                    from: at,
                    moved: false,
                    clicks: event.click_count,
                    drop: None,
                    copy: false,
                    bar,
                });
                self.driver.dragging = true;
                self.tick(window, cx);
            }
            _ => {}
        }
    }

    fn global_moved(
        &mut self,
        (x, y): (f32, f32),
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut g) = self.tracks.global.gesture.take() else {
            return;
        };
        let m = *cx.global::<Metrics>();
        let first = !g.moved && (x - g.from.0).hypot(y - g.from.1) >= DRAG_FROM;
        g.moved |= first;
        if g.moved {
            if first {
                self.global_drag_begins(&g);
            }
            self.global_drag_to(&mut g, &m, (x, y), modifiers.alt);
        }
        self.tracks.global.gesture = Some(g);
        self.tick(window, cx);
    }

    /// The first move past a click.
    fn global_drag_begins(&mut self, g: &Gesture) {
        let a = across(self);
        let at = a.beat_of(g.from.0);
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        match g.hit {
            Hit::Section(i, edge) => {
                let bar = p.beats_to_bar(at);
                s.arrangement.drag_begins(p, i, bar, edge);
            }
            Hit::Marker(i) => {
                if let Some(marker) = p.markers.get(i) {
                    s.tracks.global.marker_grab = at - marker.beat;
                }
            }
            Hit::Chord(i, edge) => s.chords.drag_begins(p, i, at, edge),
            Hit::Signature(bar) => {
                let start = p.bar_to_beats(f64::from(bar.saturating_sub(1)));
                s.tracks.global.signature_grab = at - start;
            }
            Hit::Tempo(i) => s.tracks.global.tempo_drag = Some(i),
            Hit::Empty => {}
        }
    }

    fn global_drag_to(&mut self, g: &mut Gesture, m: &Metrics, (x, y): (f32, f32), alt: bool) {
        let a = across(self);
        let at = a.beat_of(x);
        let grid = self.grid(&Geo::new(&self.session));
        let snap = |beat| grid.snap(beat);
        let scale = row(self, g.lane, m)
            .filter(|_| g.lane == Lane::Tempo)
            .map(|(top, height)| tempo_scale(self, top, height));
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        match g.hit {
            Hit::Section(..) => {
                g.copy = alt;
                let bar = p.beats_to_bar(at);
                g.drop = s.arrangement.drag_to(p, bar, alt);
            }
            Hit::Marker(i) => {
                let to = (at - s.tracks.global.marker_grab).max(0.0);
                marker_track::move_to(p, i, snap(to));
            }
            Hit::Chord(..) => s.chords.drag_to(p, at, &snap),
            Hit::Signature(_) => {
                let to = at - s.tracks.global.signature_grab;
                g.bar = signature_track::drag_to(p, g.bar, to);
            }
            Hit::Tempo(i) => {
                if let Some(scale) = scale {
                    let points = p.tempo_points();
                    tempo::drag_point(p, &points, i, snap(at), scale.bpm_of(y));
                }
            }
            Hit::Empty => {}
        }
    }

    fn global_up(&mut self, at: (f32, f32), window: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = self.tracks.global.gesture.take() else {
            return;
        };
        let m = *cx.global::<Metrics>();
        if !g.moved {
            self.global_clicked(&g, &m, at);
        }
        self.global_drag_ends(g);
        self.acted(window, cx);
    }

    /// Ends a drag as a release does; also when its lane is taken away under it.
    pub(super) fn global_drag_ends(&mut self, g: Gesture) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        match g.hit {
            Hit::Section(..) => s.arrangement.drag_ends(p, g.drop),
            Hit::Marker(_) if g.moved => p.tidy_markers(),
            Hit::Chord(..) => s.chords.drag_ends(p),
            Hit::Tempo(_) if g.moved => p.tidy_tempo(),
            _ => {}
        }
        s.tracks.global.tempo_drag = None;
        self.driver.dragging = false;
    }

    /// A press let go where it was made: a click, or the second of two.
    fn global_clicked(&mut self, g: &Gesture, m: &Metrics, (x, y): (f32, f32)) {
        let a = across(self);
        let at = a.beat_of(x);
        let snapped = self.grid(&Geo::new(&self.session)).snap(at);
        let scale = row(self, g.lane, m)
            .filter(|_| g.lane == Lane::Tempo)
            .map(|(top, height)| tempo_scale(self, top, height));
        let twice = g.clicks >= 2;
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        match (g.lane, g.hit) {
            (_, Hit::Section(i, _)) if twice => {
                s.arrangement
                    .run(p, &mut s.tracks, arrangement::Action::Rename(i));
            }
            (Lane::Arrangement, Hit::Empty) if twice => {
                let bar = p.beats_to_bar(at).floor().max(0.0) as u32;
                s.arrangement.add(p, Some(bar));
            }
            (Lane::Arrangement, Hit::Empty) => s.arrangement.selected = None,
            (_, Hit::Marker(i)) => {
                let Some(marker) = p.markers.get(i) else {
                    return;
                };
                if twice {
                    s.tracks.global.marker_rename = Some((i, marker.name.clone()));
                }
                p.position_beats = marker.beat;
            }
            (Lane::Marker, Hit::Empty) if twice => {
                let i = p.add_marker(snapped);
                s.tracks.global.marker_rename = Some((i, p.markers[i].name.clone()));
            }
            (_, Hit::Chord(i, _)) => {
                if let Some(chord) = p.chords.get(i) {
                    p.position_beats = chord.beat;
                }
                if twice {
                    s.chords.edit(p, i);
                }
            }
            (Lane::Chord, Hit::Empty) if twice => s.chords.add_at(p, at, snapped),
            (Lane::Chord, Hit::Empty) => s.chords.selected = None,
            (_, Hit::Signature(bar)) if twice => s.tracks.global.signature_edit = Some(bar),
            (Lane::Signature, Hit::Empty) if twice => {
                if let Some(bar) = signature_track::add_at(p, at) {
                    s.tracks.global.signature_edit = Some(bar);
                }
            }
            (_, Hit::Tempo(i)) if twice && i > 0 => tempo::delete(p, i - 1),
            (Lane::Tempo, Hit::Empty) if twice => {
                if let Some(scale) = scale {
                    p.add_tempo_change(snapped, scale.bpm_of(y));
                }
            }
            (Lane::Movie, _) if p.movie.is_none() => s.movie.pick = true,
            (Lane::Movie, _) if twice => s.movie.open_window(),
            (Lane::Movie, _) => p.position_beats = at,
            _ => {}
        }
    }

    /// The shape of the pointer over the lanes: what a press or the drag under way would do.
    pub(super) fn global_cursor(&self) -> CursorStyle {
        if let Some(g) = &self.tracks.global.gesture {
            return match g.hit {
                Hit::Section(_, true) | Hit::Chord(_, true) => CursorStyle::ResizeLeftRight,
                Hit::Section(..) if g.moved && g.copy => CursorStyle::DragCopy,
                Hit::Section(..) if g.moved => CursorStyle::ClosedHand,
                _ => CursorStyle::Arrow,
            };
        }
        match self.tracks.global.hot {
            Some((_, Hit::Section(_, true) | Hit::Chord(_, true))) => CursorStyle::ResizeLeftRight,
            _ => CursorStyle::Arrow,
        }
    }

    /// Notes what the pointer is over, and draws again when that changes.
    fn global_pointer_at(&mut self, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        let m = *cx.global::<Metrics>();
        let hot = at.and_then(|at| hit(self, &m, at));
        if self.tracks.global.hot != hot {
            self.tracks.global.hot = hot;
            cx.notify();
        }
    }

    /// A press beside the global tracks lets go of the chosen section and, unless its editor
    /// is open, the chosen chord.
    pub(super) fn global_let_go(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.session.ui;
        let section = s.arrangement.selected.take().is_some();
        let chord = s.chords.editing.is_none() && s.chords.selected.take().is_some();
        if section || chord {
            cx.notify();
        }
    }
}

/// The points of the canvas under window position `at`.
fn local(at: Point<Pixels>, origin: Point<Pixels>, window: &Window) -> (f32, f32) {
    let point = f32::from(window.rem_size()) / 16.0;
    (
        f32::from(at.x - origin.x) / point,
        f32::from(at.y - origin.y) / point,
    )
}

pub(super) fn listen(
    shell: &Entity<Shell>,
    hitbox: Hitbox,
    origin: Point<Pixels>,
    window: &mut Window,
) {
    let entity = shell.clone();
    let pressed = hitbox.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !pressed.is_hovered(window) {
            return;
        }
        let at = local(event.position, origin, window);
        window.prevent_default();
        entity.update(cx, |shell, cx| shell.global_down(event, at, window, cx));
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let at = local(event.position, origin, window);
        let over = hitbox.is_hovered(window);
        entity.update(cx, |shell, cx| {
            if shell.tracks.global.gesture.is_none() {
                shell.global_pointer_at(over.then_some(at), cx);
            } else if event.pressed_button == Some(MouseButton::Left) {
                shell.global_moved(at, event.modifiers, window, cx);
            } else {
                // Let go outside the window.
                shell.global_up(at, window, cx);
            }
        });
    });
    let entity = shell.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
            return;
        }
        if entity.read(cx).tracks.global.gesture.is_some() {
            let at = local(event.position, origin, window);
            entity.update(cx, |shell, cx| shell.global_up(at, window, cx));
        }
    });
}
