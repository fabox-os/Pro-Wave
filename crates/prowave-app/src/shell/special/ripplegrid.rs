//! Window > Ripplegrid: the steps of the selected track's Drum Machine. A press and its drag
//! switch steps and are one undo step; the wheel over a lit step changes its velocity.

use gpui::{
    canvas, div, px, App, Bounds, Context, DispatchPhase, Div, Entity, HitboxBehavior,
    ParentElement, Pixels, ScrollEvent, Styled, Window,
};
use prowave_engine::drum_machine::BANK;
use prowave_studio::piano_color::velocity_color;
use prowave_studio::ripplegrid::{
    self as grid, step_x, steps_width, CELL_H, CELL_W, GAP, LABEL_W, STEP_COUNTS,
};
use prowave_ui_kit::{dp, hex, scroll_area, Pad, PadEvent, ScrollAxes};

use super::{button, column, line, radio};
use crate::shell::canvas::{colour, Area, Canvas, WHITE};
use crate::shell::choices::say;
use crate::shell::{Look, Shell};

/// The pad and step at `at`, in points from the grid's top left.
fn cell_at(at: (f32, f32), first: usize, steps: usize) -> Option<(usize, usize)> {
    let row = (at.1 / (CELL_H + GAP)).floor();
    if at.1 < 0.0 || row >= BANK as f32 || at.1 - row * (CELL_H + GAP) > CELL_H {
        return None;
    }
    let x = at.0 - LABEL_W;
    let k = (0..steps).find(|&k| x >= step_x(k) && x < step_x(k) + CELL_W)?;
    Some((first + row as usize, k))
}

impl Shell {
    fn ripple_pointer(&mut self, event: PadEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (first, steps) = grid::shown(&self.session.ui.ripple);
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        match event {
            PadEvent::Down { at, .. } => {
                if let Some(cell) = cell_at(at, first, steps) {
                    self.driver.dragging = true;
                    grid::press(p, s, cell);
                    cx.notify();
                }
            }
            PadEvent::Drag { at, .. } => {
                if let Some(cell) = cell_at(at, first, steps) {
                    grid::paint(p, s, cell);
                    cx.notify();
                }
            }
            // Also after the window was closed under the pointer, so that the drag ends.
            PadEvent::Up { .. } => {
                self.driver.dragging = false;
                grid::release(p, s);
                self.acted(window, cx);
            }
            PadEvent::Secondary { .. } => {}
        }
    }

    /// The wheel at `at`: whether it was over a lit step and changed its velocity.
    fn ripple_wheel(
        &mut self,
        at: (f32, f32),
        by: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (first, steps) = grid::shown(&self.session.ui.ripple);
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let Some((pad, k)) = cell_at(at, first, steps) else {
            return false;
        };
        let lit = grid::note_at(grid::notes(p, s.tracks.selected), pad, k).is_some();
        if !lit || by == 0.0 {
            return false;
        }
        grid::wheel(p, s, (pad, k), by);
        // During a drag the step is taken when the pointer comes up.
        if s.ripple.paint.is_none() {
            grid::release(p, s);
            self.acted(window, cx);
        } else {
            cx.notify();
        }
        true
    }
}

/// What the canvas draws.
struct Cells {
    labels: Vec<String>,
    /// The velocity of each lit step, row by row.
    lit: Vec<Option<u8>>,
    steps: usize,
    playing: Option<usize>,
}

fn paint(c: &mut Canvas, cells: &Cells, ink: gpui::Rgba) {
    for (row, label) in cells.labels.iter().enumerate() {
        let y = row as f32 * (CELL_H + GAP);
        c.text(4.0, y + CELL_H / 2.0, 12.0, ink, label);
        for k in 0..cells.steps {
            let area = Area::new(LABEL_W + step_x(k), y, CELL_W, CELL_H);
            let base = if k % 4 == 0 {
                hex(0x444444)
            } else {
                hex(0x363636)
            };
            let on = cells.lit.get(row * cells.steps + k).copied().flatten();
            let face = on.map_or(base, |vel| colour(velocity_color(vel)));
            c.round(area, 3.0, face);
            if cells.playing == Some(k) {
                c.outline(area, 3.0, 1.5, WHITE);
            }
        }
    }
}

/// The grid: painted, hearing the wheel, with the pointer's surface over it.
fn surface(look: &Look, cells: Cells) -> Div {
    let width = LABEL_W + steps_width(cells.steps);
    let height = BANK as f32 * (CELL_H + GAP);
    let ink = look.theme.text;
    let shell = look.shell.clone();
    let painted = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds: Bounds<Pixels>, hitbox, window: &mut Window, cx: &mut App| {
            paint(&mut Canvas::new(window, cx, bounds.origin), &cells, ink);
            wheel(&shell, bounds, hitbox, window);
        },
    )
    .size_full();
    let shell: Entity<Shell> = look.shell.clone();
    let pad = Pad::new("ripplegrid-cells").on_event(move |&event, window, cx| {
        shell.update(cx, |shell, cx| shell.ripple_pointer(event, window, cx));
    });
    div()
        .relative()
        .flex_shrink_0()
        .w(dp(width))
        .h(dp(height))
        .child(painted)
        .child(pad)
}

/// Hears the wheel over the grid; one over no lit step is left for scrolling.
fn wheel(shell: &Entity<Shell>, bounds: Bounds<Pixels>, hitbox: gpui::Hitbox, window: &mut Window) {
    let shell = shell.clone();
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
            return;
        }
        let point = f32::from(window.rem_size()) / 16.0;
        let at = (
            f32::from(event.position.x - bounds.origin.x) / point,
            f32::from(event.position.y - bounds.origin.y) / point,
        );
        let by = f32::from(event.delta.pixel_delta(px(40.0 * point)).y) / point;
        if shell.update(cx, |shell, cx| shell.ripple_wheel(at, by, window, cx)) {
            cx.stop_propagation();
        }
    });
}

pub(super) fn content(look: &Look, (width, height): (f32, f32), cx: &App) -> Div {
    let p = look.project();
    let ripple = &look.view().ripple;
    let kit = p
        .tracks
        .get(p.selected_track)
        .and_then(|t| t.drums.as_ref());
    let Some(kit) = kit else {
        let make = button(
            look,
            "ripplegrid-drums",
            "Drum Machine",
            grid::can_make_drums(p),
            |shell| grid::make_drums(&mut shell.session.project),
        );
        return column().child(line().child(make));
    };
    let (first, steps) = grid::shown(ripple);
    let counts = STEP_COUNTS.map(|n| {
        radio(
            look,
            ("ripplegrid-steps", n),
            n.to_string(),
            ripple.steps == n,
            move |shell| shell.session.ui.ripple.steps = n,
        )
    });
    let banks = grid::banks().into_iter().enumerate().map(|(bank, range)| {
        radio(
            look,
            ("ripplegrid-bank", bank),
            say(&range),
            ripple.bank == bank,
            move |shell| shell.session.ui.ripple.bank = bank,
        )
    });
    let head = line()
        .gap(dp(2.0))
        .children(counts)
        .child(div().w(dp(12.0)))
        .children(banks);
    let selected = look.view().tracks.selected;
    let notes = grid::notes(p, selected);
    let cells = Cells {
        labels: (first..first + BANK)
            .map(|pad| kit.pad_label(pad))
            .collect(),
        lit: (first..first + BANK)
            .flat_map(|pad| (0..steps).map(move |k| (pad, k)))
            .map(|(pad, k)| grid::note_at(notes, pad, k).map(|i| notes[i].vel))
            .collect(),
        steps,
        playing: grid::playing_step(p, selected, steps),
    };
    column()
        .w(dp(width))
        .h(dp(height))
        .child(head)
        .child(div().flex_1().min_h_0().child(scroll_area(
            "ripplegrid-scroll",
            &look.scrolls.mappings,
            ScrollAxes::Both,
            surface(look, cells),
            cx,
        )))
}
