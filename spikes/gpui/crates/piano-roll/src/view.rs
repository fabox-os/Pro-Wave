//! Piano roll window: keyboard column, ruler, note grid and velocity lane over one `Roll`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    canvas, div, point, px, rgb, Bounds, Context, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Point, Render, ScrollEvent, Size, Styled, Window,
};
use prowave_gpui_kit::theme::*;

use crate::demo::demo_roll;
use crate::grid::View;
use crate::model::*;

pub const KEYS_W: f32 = 52.0;
pub const RULER_H: f32 = 22.0;
pub const VEL_H: f32 = 78.0;
const ROW_H: f32 = 14.0;
const EDGE_PX: f32 = 7.0;
const BPM: f32 = 120.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Pointer,
    Pencil,
}

enum Drag {
    Move {
        originals: Vec<Note>,
        tick: f32,
        pitch: i32,
    },
    Resize {
        id: u32,
    },
    Velocity {
        id: u32,
    },
}

pub struct PianoRollView {
    roll: Roll,
    focus: FocusHandle,
    tool: Tool,
    scroll_tick: f32,
    top_pitch: u8,
    px_per_beat: f32,
    grid: Rc<Cell<Bounds<Pixels>>>,
    lane: Rc<Cell<Bounds<Pixels>>>,
    drag: Option<Drag>,
    playing: bool,
    playhead: f32,
    held_key: Option<u8>,
}

fn px_f(p: Pixels) -> f32 {
    f32::from(p)
}

impl PianoRollView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            if this.update(cx, |v, cx| v.tick(cx)).is_err() {
                break;
            }
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let empty = Bounds {
            origin: point(px(0.), px(0.)),
            size: Size {
                width: px(1.),
                height: px(1.),
            },
        };
        Self {
            roll: demo_roll(),
            focus,
            tool: Tool::Pencil,
            scroll_tick: 0.0,
            top_pitch: 76,
            px_per_beat: 62.0,
            grid: Rc::new(Cell::new(empty)),
            lane: Rc::new(Cell::new(empty)),
            drag: None,
            playing: false,
            playhead: 0.0,
            held_key: None,
        }
    }

    fn ppt(&self) -> f32 {
        self.px_per_beat / PPQ as f32
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.playing {
            self.playhead += BPM / 60.0 * PPQ as f32 * 0.016;
            if self.playhead >= self.roll.length_ticks as f32 {
                self.playhead = 0.0;
            }
            cx.notify();
        }
    }

    /// Window position to (tick, pitch) in the grid, or `None` outside it.
    fn locate(&self, pos: Point<Pixels>) -> (f32, i32) {
        let b = self.grid.get();
        let (x, y) = (px_f(pos.x - b.origin.x), px_f(pos.y - b.origin.y));
        let tick = (self.scroll_tick + x / self.ppt()).max(0.0);
        (tick, self.top_pitch as i32 - (y / ROW_H).floor() as i32)
    }

    fn grid_down(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let (tick, pitch) = self.locate(ev.position);
        if !(0..=127).contains(&pitch) {
            return;
        }
        let pitch = pitch as u8;
        let edge = (EDGE_PX / self.ppt()) as u32;
        let hit = self.roll.hit(pitch, tick as u32, edge);
        if ev.button == MouseButton::Right {
            if let Some((id, _)) = hit {
                self.roll.delete(id);
            }
            return cx.notify();
        }
        match hit {
            Some((id, zone)) => {
                if ev.modifiers.shift {
                    self.roll.toggle_select(id);
                } else if !self.roll.is_selected(id) {
                    self.roll.select_only(id);
                }
                self.drag = Some(if zone == Zone::RightEdge {
                    Drag::Resize { id }
                } else {
                    let originals = self
                        .roll
                        .notes
                        .iter()
                        .filter(|n| self.roll.is_selected(n.id))
                        .copied()
                        .collect();
                    Drag::Move {
                        originals,
                        tick,
                        pitch: pitch as i32,
                    }
                });
            }
            None if self.tool == Tool::Pencil || ev.click_count >= 2 => {
                let id = self.roll.add_at(pitch, tick as u32);
                self.drag = Some(Drag::Resize { id });
            }
            None => self.roll.selected.clear(),
        }
        cx.notify();
    }

    fn lane_down(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let b = self.lane.get();
        let x = px_f(ev.position.x - b.origin.x);
        let slack = 5.0 / self.ppt();
        let tick = self.scroll_tick + x / self.ppt();
        let nearest = self
            .roll
            .notes
            .iter()
            .filter(|n| (n.start as f32 - tick).abs() <= slack)
            .min_by(|a, b| {
                (a.start as f32 - tick)
                    .abs()
                    .total_cmp(&(b.start as f32 - tick).abs())
            });
        if let Some(n) = nearest {
            self.drag = Some(Drag::Velocity { id: n.id });
            self.set_velocity_from(ev.position, n.id);
            cx.notify();
        }
    }

    fn set_velocity_from(&mut self, pos: Point<Pixels>, id: u32) {
        let b = self.lane.get();
        let frac = 1.0 - px_f(pos.y - b.origin.y) / px_f(b.size.height);
        self.roll
            .set_velocity(id, (frac.clamp(0.0, 1.0) * 127.0).round() as u8);
    }

    fn drag_to(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let (tick, pitch) = self.locate(ev.position);
        match &self.drag {
            Some(Drag::Move {
                originals,
                tick: t0,
                pitch: p0,
            }) => {
                let originals = originals.clone();
                self.roll
                    .move_from(&originals, (tick - t0) as i64, pitch - p0);
            }
            Some(Drag::Resize { id }) => self.roll.resize_to(*id, tick as u32),
            Some(Drag::Velocity { id }) => {
                let id = *id;
                self.set_velocity_from(ev.position, id);
            }
            None => return,
        }
        cx.notify();
    }

    fn key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        match k.key.as_str() {
            "space" => self.playing = !self.playing,
            "delete" | "backspace" => self.roll.delete_selected(),
            "escape" => self.roll.selected.clear(),
            "a" if k.modifiers.control || k.modifiers.platform => self.roll.select_all(),
            _ => return,
        }
        cx.notify();
    }

    fn wheel(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        let d = ev.delta.pixel_delta(px(16.));
        if ev.modifiers.control || ev.modifiers.platform {
            self.px_per_beat = (self.px_per_beat * (1.0 + px_f(d.y) * 0.004)).clamp(24.0, 240.0);
        } else {
            self.scroll_tick = (self.scroll_tick - px_f(d.x) / self.ppt())
                .clamp(0.0, self.roll.length_ticks as f32);
            let rows = (px_f(d.y) / ROW_H).round() as i32;
            self.top_pitch = (self.top_pitch as i32 + rows).clamp(30, 127) as u8;
        }
        cx.notify();
    }

    fn snapshot(&self) -> View {
        View {
            notes: self.roll.notes.clone(),
            selected: self.roll.selected.clone(),
            scroll_tick: self.scroll_tick,
            top_pitch: self.top_pitch,
            px_per_tick: self.ppt(),
            row_h: ROW_H,
            playhead: self.playhead,
            snap: self.roll.snap,
            length_ticks: self.roll.length_ticks,
        }
    }

    fn keyboard(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lit: Vec<u8> = if self.playing {
            self.roll
                .sounding_at(self.playhead as u32)
                .map(|n| n.pitch)
                .collect()
        } else {
            vec![]
        };
        let mut col = div()
            .w(px(KEYS_W))
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(0x20_2020));
        for row in 0..40u8 {
            let Some(pitch) = self.top_pitch.checked_sub(row) else {
                break;
            };
            let on = lit.contains(&pitch) || self.held_key == Some(pitch);
            let black = is_black(pitch);
            let base = if black { 0x20_2020 } else { 0xee_eeee };
            let label = if pitch % 12 == 0 {
                note_name(pitch)
            } else {
                String::new()
            };
            col = col.child(
                div()
                    .id(("key", pitch as usize))
                    .h(px(ROW_H))
                    .w(px(if black { KEYS_W * 0.62 } else { KEYS_W }))
                    .flex_none()
                    .pr(px(3.))
                    .flex()
                    .items_center()
                    .justify_end()
                    .text_size(px(8.5))
                    .text_color(rgb(0x30_3030))
                    .bg(rgb(if on { 0x7e_d67a } else { base }))
                    .border_b_1()
                    .border_color(rgb(0x14_1414))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.held_key = Some(pitch);
                            cx.notify();
                        }),
                    )
                    .child(label),
            );
        }
        col
    }

    fn ruler(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar_labels = div()
            .relative()
            .h_full()
            .flex_1()
            .overflow_hidden()
            .bg(rgb(0x30_3030));
        for bar in 0..(self.roll.length_ticks / BAR_TICKS) {
            let x = (bar * BAR_TICKS) as f32 * self.ppt() - self.scroll_tick * self.ppt();
            bar_labels = bar_labels.child(
                div()
                    .absolute()
                    .left(px(x + 3.))
                    .top(px(4.))
                    .text_size(px(9.5))
                    .text_color(rgb(TEXT_DIM))
                    .child(format!("{}", bar + 1)),
            );
        }
        let ppt = self.ppt();
        bar_labels.id("ruler").cursor_pointer().on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                let b = this.grid.get();
                let x = px_f(ev.position.x - b.origin.x);
                this.playhead =
                    (this.scroll_tick + x / ppt).clamp(0.0, this.roll.length_ticks as f32);
                cx.notify();
            }),
        )
    }
}

impl Render for PianoRollView {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = self.snapshot();
        let (grid_cell, lane_cell) = (self.grid.clone(), self.lane.clone());
        let (grid_view, lane_view) = (snap.clone(), snap);
        let tool_btn = |label: &'static str, tool: Tool, this: &Self, cx: &mut Context<Self>| {
            div()
                .id(label)
                .px(px(8.))
                .h(px(18.))
                .flex()
                .items_center()
                .rounded(px(3.))
                .text_size(px(10.))
                .cursor_pointer()
                .bg(rgb(if this.tool == tool { PLUGIN_BLUE } else { SLOT }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |t, _, _, cx| {
                        t.tool = tool;
                        cx.notify();
                    }),
                )
                .child(label)
        };
        let toolbar = div()
            .h(px(28.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .bg(rgb(TOOLBAR_BG))
            .child(tool_btn("Pointer", Tool::Pointer, self, cx))
            .child(tool_btn("Pencil", Tool::Pencil, self, cx))
            .child(div().ml(px(14.)).text_size(px(10.)).text_color(rgb(TEXT_DIM)).child("Snap: 1/16"))
            .child(div().ml(px(14.)).text_size(px(10.)).text_color(rgb(TEXT_DIM)).child(format!(
                "{} notes, {} selected   |   Space play, drag to move, drag right edge to resize, right-click delete",
                self.roll.notes.len(),
                self.roll.selected.len()
            )));

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x3a_3a3a))
            .text_color(rgb(TEXT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| this.key(ev, cx)))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| this.wheel(ev, cx)))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| this.drag_to(ev, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    this.drag = None;
                    this.held_key = None;
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| this.drag = None),
            )
            .child(toolbar)
            .child(
                div()
                    .h(px(RULER_H))
                    .flex()
                    .child(div().w(px(KEYS_W)).h_full().bg(rgb(0x2a_2a2a)))
                    .child(self.ruler(cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .overflow_hidden()
                    .child(self.keyboard(cx))
                    .child(
                        div()
                            .id("grid")
                            .flex_1()
                            .h_full()
                            .overflow_hidden()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev, _, cx| this.grid_down(ev, cx)),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|this, ev, _, cx| this.grid_down(ev, cx)),
                            )
                            .child(
                                canvas(
                                    move |b, _, _| grid_cell.set(b),
                                    move |b, _, window, _| grid_view.paint_grid(b, window),
                                )
                                .size_full(),
                            ),
                    ),
            )
            .child(
                div()
                    .h(px(VEL_H))
                    .flex()
                    .child(
                        div()
                            .w(px(KEYS_W))
                            .h_full()
                            .bg(rgb(0x2a_2a2a))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(9.5))
                            .text_color(rgb(TEXT_DIM))
                            .child("Velocity"),
                    )
                    .child(
                        div()
                            .id("velocity")
                            .flex_1()
                            .h_full()
                            .overflow_hidden()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev, _, cx| this.lane_down(ev, cx)),
                            )
                            .child(
                                canvas(
                                    move |b, _, _| lane_cell.set(b),
                                    move |b, _, window, _| lane_view.paint_velocity(b, window),
                                )
                                .size_full(),
                            ),
                    ),
            )
    }
}
