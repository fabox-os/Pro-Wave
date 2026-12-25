//! The Step Editor window (Window > Step Editor): the selected MIDI region as lanes of
//! sixteenth steps, a lane for a note or a controller. A click or drag sets a step, the right
//! button clears it. What a step holds is `prowave-studio`'s.

use gpui::{
    div, Bounds, Context, Div, InteractiveElement, MouseButton, ParentElement, Pixels, Styled,
    Window,
};
use prowave_document::i18n::tr;
use prowave_studio::native_popup::Item;
use prowave_studio::step_lanes::{self as studio, Lane, ADD_CONTROLS};
use prowave_ui_kit::{dp, scrollbar_at, DpStyled, MenuButton, ScrollAxis, Target, Theme};

use super::canvas::{alpha, Area, Canvas, WHITE};
use super::choices::say;
use super::editors::{self, Mouse, On, Part, Press, Surface};
use super::{Look, Shell};

/// The width of a step, the height of a lane and the width of its name, as in the egui app.
pub const STEP_W: f32 = 16.0;
pub const LANE_H: f32 = 48.0;
pub const LABEL_W: f32 = 130.0;
/// The room of a lane's × button, at the right of its name.
const REMOVE_W: f32 = 20.0;

/// The lanes as they are laid out in a canvas.
struct Laid {
    at: (usize, usize),
    steps: usize,
    /// How far they are scrolled, and how far they can be.
    scroll: (f32, f32),
    most: (f32, f32),
}

impl Shell {
    fn lanes_laid(&self, (width, height): (f32, f32)) -> Option<Laid> {
        let (p, s) = (&self.session.project, &self.session.ui);
        if !s.step_lanes.open {
            return None;
        }
        let at = studio::region(p, s)?;
        let steps = studio::steps_of(p, at);
        let wide = steps as f32 * STEP_W;
        let tall = s.step_lanes.lanes.len() as f32 * LANE_H;
        let most = (
            (wide - (width - LABEL_W)).max(0.0),
            (tall - height).max(0.0),
        );
        let kept = self.editors.lanes_scroll;
        Some(Laid {
            at,
            steps,
            scroll: (kept.0.clamp(0.0, most.0), kept.1.clamp(0.0, most.1)),
            most,
        })
    }

    fn lanes_now(&self) -> Option<Laid> {
        let canvas = self.editors.canvas(Part::Lanes, Surface::Window)?;
        self.lanes_laid((canvas.width, canvas.height))
    }

    /// The lanes follow the region: its own at first, more as it gets notes with Auto Define.
    pub(in crate::shell) fn follow_lanes(&mut self) {
        let (p, s) = (&self.session.project, &mut self.session.ui);
        if !s.step_lanes.open {
            return;
        }
        if let Some(at) = studio::region(p, s) {
            studio::follow(&mut s.step_lanes, p, at);
        }
    }

    pub(in crate::shell) fn lanes_mouse(
        &mut self,
        mouse: Mouse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let surface = Surface::Window;
        match mouse {
            Mouse::Down {
                at, button, clicks, ..
            } => {
                if !matches!(button, MouseButton::Left | MouseButton::Right) {
                    return;
                }
                let Some(laid) = self.lanes_now() else {
                    return;
                };
                let lane = ((at.1 + laid.scroll.1) / LANE_H).floor() as usize;
                if lane >= self.session.ui.step_lanes.lanes.len() {
                    return;
                }
                let cells = at.0 >= LABEL_W;
                let press = Press {
                    part: Part::Lanes,
                    surface,
                    button,
                    origin: at,
                    last: at,
                    moved: false,
                    clicks,
                    on: if cells { On::Lane(lane) } else { On::Nothing },
                };
                if !self.begin_press(press) {
                    return;
                }
                if cells {
                    self.driver.dragging = true;
                    self.set_step(lane, at, button, window, cx);
                } else if button == MouseButton::Left {
                    let lanes = &mut self.session.ui.step_lanes;
                    if at.0 >= LABEL_W - REMOVE_W {
                        lanes.lanes.remove(lane);
                    } else {
                        lanes.selected = lane;
                    }
                    self.acted(window, cx);
                }
            }
            Mouse::Move { at, pressed, .. } => {
                let held = self.move_press(Part::Lanes, surface, at, pressed, window, cx);
                if let Some(press) = held {
                    if let On::Lane(lane) = press.on {
                        self.set_step(lane, at, press.button, window, cx);
                    }
                }
            }
            Mouse::Up { button, .. } => {
                if self.end_press(Part::Lanes, surface, button).is_some() {
                    self.driver.dragging = false;
                    self.acted(window, cx);
                }
            }
            Mouse::Wheel { by, shift, .. } => {
                let Some(laid) = self.lanes_now() else {
                    return;
                };
                let by = if shift && by.0 == 0.0 {
                    (by.1, 0.0)
                } else {
                    by
                };
                self.editors.lanes_scroll = (
                    (laid.scroll.0 - by.0).clamp(0.0, laid.most.0),
                    (laid.scroll.1 - by.1).clamp(0.0, laid.most.1),
                );
                cx.notify();
            }
        }
    }

    /// Sets or clears the step of `lane` under `at`, when the pointer is still in that lane.
    fn set_step(
        &mut self,
        lane: usize,
        at: (f32, f32),
        button: MouseButton,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(laid) = self.lanes_now() else {
            return;
        };
        let top = lane as f32 * LANE_H - laid.scroll.1;
        let x = at.0 - LABEL_W + laid.scroll.0;
        if at.0 < LABEL_W || x < 0.0 || at.1 < top || at.1 >= top + LANE_H {
            return;
        }
        let step = (x / STEP_W) as usize;
        let Some(&which) = self.session.ui.step_lanes.lanes.get(lane) else {
            return;
        };
        if step >= laid.steps {
            return;
        }
        let value = studio::value_at(which, (top + LANE_H - at.1) / (LANE_H - 4.0));
        let to = (button == MouseButton::Left).then_some(value);
        let p = &mut self.session.project;
        let region = &mut p.tracks[laid.at.0].regions[laid.at.1];
        if studio::set(region, which, step, to) {
            p.song_rev += 1;
            self.tick(window, cx);
        }
    }

    fn paint_lanes(&mut self, area: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let t = *cx.global::<Theme>();
        let point = f32::from(window.rem_size()) / 16.0;
        let size = (
            f32::from(area.size.width) / point,
            f32::from(area.size.height) / point,
        );
        let Some(laid) = self.lanes_laid(size) else {
            return;
        };
        self.editors.lanes_scroll = laid.scroll;
        let (p, s) = (&self.session.project, &self.session.ui);
        let track = &p.tracks[laid.at.0];
        let region = &track.regions[laid.at.1];
        let mut canvas = Canvas::new(window, cx, area.origin);
        let c = &mut canvas;
        c.rect(Area::new(0.0, 0.0, size.0, size.1), t.lanes_bg);
        let (sx, sy) = laid.scroll;
        // Only what is in view is painted.
        let first_lane = (sy / LANE_H).floor() as usize;
        let lanes = &s.step_lanes.lanes;
        let first_step = (sx / STEP_W).floor() as usize;
        let last_step = (((sx + size.0 - LABEL_W) / STEP_W).ceil() as usize).min(laid.steps);
        for (i, &lane) in lanes.iter().enumerate().skip(first_lane) {
            let top = i as f32 * LANE_H - sy;
            if top > size.1 {
                break;
            }
            if i == s.step_lanes.selected {
                let name = Area::new(0.0, top, LABEL_W - 2.0, LANE_H - 1.0);
                c.round(name, 2.0, t.lanes_name_selected);
            }
            let name = studio::lane_name(track, lane);
            c.clip(Area::new(4.0, top, LABEL_W - REMOVE_W - 6.0, LANE_H), |c| {
                c.text(4.0, top + LANE_H / 2.0, 12.0, t.text, &name);
            });
            c.text(
                LABEL_W - REMOVE_W + 6.0,
                top + LANE_H / 2.0,
                14.0,
                t.text_dim,
                "×",
            );
            let cells = Area::new(LABEL_W, top, size.0 - LABEL_W, LANE_H);
            let values = studio::values(region, lane, first_step, last_step);
            c.clip(cells, |c| {
                lane_cells(c, &t, lane, top, (first_step, sx), &values);
            });
            c.rect(
                Area::new(0.0, top + LANE_H - 1.0, size.0, 1.0),
                alpha(WHITE, 0.2),
            );
        }
        c.rect(
            Area::new(LABEL_W - 1.0, 0.0, 1.0, size.1),
            alpha(WHITE, 0.2),
        );
    }
}

/// The cells of one lane from step `first`, scrolled by `sx`.
fn lane_cells(
    c: &mut Canvas,
    t: &Theme,
    lane: Lane,
    top: f32,
    (first, sx): (usize, f32),
    values: &[Option<u16>],
) {
    for (i, value) in values.iter().enumerate() {
        let step = first + i;
        let x = LABEL_W + step as f32 * STEP_W - sx;
        // Beats are shaded in turn.
        let shade = if (step / 4).is_multiple_of(2) {
            0.03
        } else {
            0.07
        };
        let cell = Area::new(x + 0.5, top + 0.5, STEP_W - 1.0, LANE_H - 1.0);
        c.rect(cell, alpha(WHITE, shade));
        if let &Some(v) = value {
            let h = (f32::from(v) / f32::from(studio::most(lane)) * (LANE_H - 4.0)).max(2.0);
            let color = match lane {
                Lane::Note(_) => super::canvas::colour(
                    prowave_studio::piano_color::velocity_color(v.min(127) as u8),
                ),
                Lane::Control(_) => t.lanes_bar,
            };
            c.round(
                Area::new(x + 2.0, top + LANE_H - h, STEP_W - 4.0, h),
                1.0,
                color,
            );
        }
    }
}

#[derive(Clone, Copy)]
struct Add(Lane);

impl Shell {
    /// Add Lane: a note, or one of the controllers.
    fn open_add_lane(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let (p, s) = (&self.session.project, &self.session.ui);
        let Some((t, _)) = studio::region(p, s) else {
            return;
        };
        let track = &p.tracks[t];
        let entry = |lane: Lane| Item::action(studio::lane_name(track, lane), Add(lane));
        let notes = (0..=127u8).rev().map(|n| entry(Lane::Note(n))).collect();
        let mut items = vec![Item::sub(tr("Note"), notes)];
        items.extend(ADD_CONTROLS.map(|num| entry(Lane::Control(num))));
        self.editor_menu(
            items,
            target,
            false,
            |session, Add(lane)| studio::add_lane(&mut session.ui.step_lanes.lanes, lane),
            window,
            cx,
        );
    }
}

/// The window's content.
pub(in crate::shell) fn content(look: &Look) -> Div {
    let t = look.theme;
    let (p, s) = (look.project(), look.view());
    let root = div()
        .debug_selector(|| "step-lanes".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .bg(t.toolbar);
    if studio::region(p, s).is_none() {
        return root.child(editors::message(
            look,
            "Select a MIDI region to edit its notes",
        ));
    }
    let shell = look.shell.clone();
    let add =
        MenuButton::pull_down("lanes-add", say("Add Lane")).on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| shell.open_add_lane(target, window, cx));
        });
    let bar = div()
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .px(dp(8.0))
        .py(dp(4.0))
        .border_b_dp(1.0)
        .border_color(t.split)
        .child(add)
        .child(
            div()
                .text_color(t.text_dim)
                .child(say("Click or drag to set a step, right-click to clear it")),
        );
    let canvas = editors::surface(look, Part::Lanes, Surface::Window, |shell, area, w, cx| {
        shell.paint_lanes(area, w, cx);
    });
    root.child(bar).child(
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .debug_selector(|| "lanes-grid".to_string())
            .child(canvas)
            .children(scrollbars(look)),
    )
}

fn scrollbars(look: &Look) -> Vec<Div> {
    let Some(canvas) = look.editors.canvas(Part::Lanes, Surface::Window) else {
        return Vec::new();
    };
    let (p, s) = (look.project(), look.view());
    let Some(at) = studio::region(p, s) else {
        return Vec::new();
    };
    let view = (canvas.width - LABEL_W, canvas.height);
    let wide = studio::steps_of(p, at) as f32 * STEP_W;
    let tall = s.step_lanes.lanes.len() as f32 * LANE_H;
    let kept = look.editors.lanes_scroll;
    let thick = look.m.scrollbar_w;
    let mut out = Vec::new();
    let mut bar = |id: &'static str, axis, view: f32, content: f32, at: f32| {
        let most = content - view;
        if most <= 0.5 || view <= 0.0 {
            return;
        }
        let across = matches!(axis, ScrollAxis::Horizontal);
        let shell = look.shell.clone();
        let scrollbar = scrollbar_at(id, axis, (view, most, at.min(most)), move |to, _, cx| {
            shell.update(cx, |shell, cx| {
                let kept = &mut shell.editors.lanes_scroll;
                if across {
                    kept.0 = to;
                } else {
                    kept.1 = to;
                }
                cx.notify();
            });
        });
        let holder = div().absolute().child(scrollbar);
        out.push(match across {
            true => holder.left(dp(LABEL_W)).right_0().bottom_0().h(dp(thick)),
            false => holder.top_0().right_0().h_full().w(dp(thick)),
        });
    };
    bar(
        "lanes-scroll-x",
        ScrollAxis::Horizontal,
        view.0,
        wide,
        kept.0,
    );
    bar("lanes-scroll-y", ScrollAxis::Vertical, view.1, tall, kept.1);
    out
}
