//! The pointer on the pattern grid and on the rows' names. A press, its drag and its release
//! are one undo step.

use gpui::{Context, MouseButton, Window};
use prowave_studio::native_popup::Item;
use prowave_studio::step_editor::edit;
use prowave_studio::step_editor::pointer::{pointer, Pointer};

use super::super::choices;
use super::{on_surface, LABEL_W, ROW_H};
use crate::shell::editors::Surface;
use crate::shell::editors::{Mouse, On, Part, Press};
use crate::shell::Shell;

impl Shell {
    pub(in crate::shell) fn steps_mouse(
        &mut self,
        surface: Surface,
        mouse: Mouse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match mouse {
            Mouse::Down {
                at,
                button,
                clicks,
                modifiers,
            } => {
                if !matches!(button, MouseButton::Left | MouseButton::Right) {
                    return;
                }
                let Some(on) = self.step_hit(surface, at) else {
                    return;
                };
                let press = Press {
                    part: Part::Steps,
                    surface,
                    button,
                    origin: at,
                    last: at,
                    moved: false,
                    clicks,
                    on,
                };
                if !self.begin_press(press) {
                    return;
                }
                let left = button == MouseButton::Left;
                if on == On::Grid {
                    self.driver.dragging = true;
                    let input = Pointer {
                        at: Some(at),
                        pressed: left,
                        down: left,
                        sec_pressed: !left,
                        sec_down: !left,
                        shift: modifiers.shift,
                        hovered: true,
                    };
                    self.step_apply(surface, input, window, cx);
                } else if let (On::Name(r), true) = (on, left) {
                    self.driver.dragging = true;
                    self.name_pressed(surface, r, window, cx);
                }
                cx.notify();
            }
            Mouse::Move {
                at,
                pressed,
                hovered,
                modifiers,
            } => {
                let before = self.editors.press.map(|p| (p.last, p.moved));
                let held = self.move_press(Part::Steps, surface, at, pressed, window, cx);
                let Some(press) = held else {
                    self.step_hovered(surface, hovered.then_some(at), cx);
                    return;
                };
                let left = press.button == MouseButton::Left;
                if press.on == On::Grid {
                    let input = Pointer {
                        at: Some(at),
                        down: left,
                        sec_down: !left,
                        shift: modifiers.shift,
                        hovered,
                        ..Pointer::default()
                    };
                    self.step_apply(surface, input, window, cx);
                } else if let (On::Name(r), true, true) = (press.on, left, press.moved) {
                    // The first move of a drag counts from where the pointer was last.
                    let from = before.map_or(press.origin, |(last, _)| last);
                    self.name_dragged(surface, r, at.1 - from.1, window, cx);
                }
            }
            Mouse::Up { at, button } => {
                let Some(press) = self.end_press(Part::Steps, surface, button) else {
                    return;
                };
                self.step_released(surface, press, at, window, cx);
            }
            Mouse::Wheel { by, .. } => {
                let Some(layout) = self.step_layout(surface) else {
                    return;
                };
                on_surface(&mut self.session.ui, surface, |s| {
                    let to = s.steps.scroll_y - by.1;
                    s.steps.scroll_y = to.clamp(0.0, layout.overflow);
                });
                cx.notify();
            }
        }
    }

    /// What a press at `at` is on: the grid, a row's name or nothing.
    fn step_hit(&mut self, surface: Surface, at: (f32, f32)) -> Option<On> {
        let layout = self.step_layout(surface)?;
        if at.0 >= LABEL_W {
            return Some(On::Grid);
        }
        let row = (0..layout.pat.rows.len()).find(|&r| {
            let top = layout.geo.row_top(r);
            at.1 >= top && at.1 < top + ROW_H
        });
        Some(row.map_or(On::Nothing, On::Name))
    }

    /// Applies the pointer to the pattern, and makes its notes again when it changed.
    fn step_apply(
        &mut self,
        surface: Surface,
        input: Pointer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut layout) = self.step_layout(surface) else {
            return;
        };
        let changed = on_surface(&mut self.session.ui, surface, |s| {
            pointer(s, input, &layout.geo, &mut layout.pat)
        });
        if changed {
            edit::commit(&mut self.session.project, layout.at, layout.pat);
        }
        self.tick(window, cx);
    }

    /// A row's name is pressed: the step cursor goes there and its pitch sounds.
    fn name_pressed(
        &mut self,
        surface: Surface,
        r: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(layout) = self.step_layout(surface) else {
            return;
        };
        let Some(pitch) = layout.pat.rows.get(r).map(|row| row.pitch) else {
            return;
        };
        on_surface(&mut self.session.ui, surface, |s| {
            edit::pick_row(s, r);
            s.steps.pitch_drag = 0.0;
            edit::hold(s, layout.at.0, Some(pitch));
        });
        self.tick(window, cx);
    }

    /// A row's name is dragged by `dy` points.
    fn name_dragged(
        &mut self,
        surface: Surface,
        r: usize,
        dy: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut layout) = self.step_layout(surface) else {
            return;
        };
        if r >= layout.pat.rows.len() {
            return;
        }
        let changed = on_surface(&mut self.session.ui, surface, |s| {
            let changed = edit::drag_row(s, &mut layout.pat.rows[r], dy);
            edit::hold(s, layout.at.0, Some(layout.pat.rows[r].pitch));
            changed
        });
        if changed {
            edit::commit(&mut self.session.project, layout.at, layout.pat);
        }
        self.tick(window, cx);
    }

    fn step_released(
        &mut self,
        surface: Surface,
        press: Press,
        at: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match press.on {
            On::Grid => {
                let input = Pointer {
                    at: Some(at),
                    ..Pointer::default()
                };
                self.step_apply(surface, input, window, cx);
            }
            On::Name(r) => {
                on_surface(&mut self.session.ui, surface, |s| edit::hold(s, 0, None));
                if press.button == MouseButton::Right && !press.moved {
                    self.row_menu(surface, r, at, window, cx);
                }
            }
            _ => {}
        }
        self.driver.dragging = false;
        self.acted(window, cx);
    }

    /// The menu of a row's name: Delete Row.
    fn row_menu(
        &mut self,
        surface: Surface,
        r: usize,
        at: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(canvas) = self.editors.canvas(Part::Steps, surface) else {
            return;
        };
        let Some(layout) = self.step_layout(surface) else {
            return;
        };
        let region = layout.at;
        let menu = choices::studio_menu(vec![Item::action(
            prowave_document::i18n::tr("Delete Row"),
            (),
        )]);
        self.show_at(
            menu,
            canvas.window(at.0, at.1),
            move |shell, (), _, _| {
                let p = &mut shell.session.project;
                if let Some(mut pat) = edit::pattern_of(p, region) {
                    if r < pat.rows.len() {
                        pat.rows.remove(r);
                        edit::commit(p, region, pat);
                    }
                }
            },
            window,
            cx,
        );
    }

    /// The pointer moved over the canvas, or left it (`None`): a row's name shows its tip.
    fn step_hovered(&mut self, surface: Surface, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        let mine = |over: (Part, Surface, (f32, f32))| (over.0, over.1) == (Part::Steps, surface);
        let was = self.editors.over.filter(|&o| mine(o)).map(|o| o.2);
        let now = at.filter(|&(x, _)| x < LABEL_W);
        if was == now {
            return;
        }
        self.editors.over = now.map(|at| (Part::Steps, surface, at));
        cx.notify();
    }
}
