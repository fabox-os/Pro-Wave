//! The lane under the Piano Roll's notes: note velocities, or one controller drawn over the
//! region (Logic Pro: MIDI Draw).
use crate::i18n::{tr, trf};
use crate::model::{Control, Note, CHANNEL_PRESSURE, PITCH_BEND};
use crate::piano_ops;
use crate::widgets::TEXT_DIM;
use egui::{pos2, Align2, Color32, FontId, Id, Painter, Pos2, Rect, Sense, Stroke, Ui};

const ROW: Color32 = Color32::from_rgb(26, 26, 26);
const LINE: Color32 = Color32::from_rgb(115, 197, 113);
const DOT: Color32 = Color32::from_rgb(131, 218, 127);
const SELECTED: Color32 = Color32::from_rgb(0xe4, 0xff, 0xb0);

/// What the lane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LaneParam {
    #[default]
    Velocity,
    /// Events of this `Control::num`.
    Control(u8),
}

/// The controllers offered by name; any other is under "All Controllers".
const NAMED: [u8; 10] = [1, 2, 7, 10, 11, 64, 71, 74, PITCH_BEND, CHANNEL_PRESSURE];

pub fn name(param: LaneParam) -> String {
    let LaneParam::Control(num) = param else {
        return tr("Note Velocity").to_string();
    };
    match controller_name(num) {
        Some(named) => tr(named).to_string(),
        None => trf("Controller {}", &[&num.to_string()]),
    }
}

/// The names of the named controllers, for the translation test.
#[cfg(test)]
pub fn all_texts() -> impl Iterator<Item = &'static str> {
    NAMED.into_iter().filter_map(controller_name)
}

fn controller_name(num: u8) -> Option<&'static str> {
    Some(match num {
        1 => "Modulation",
        2 => "Breath",
        7 => "Volume",
        10 => "Pan",
        11 => "Expression",
        64 => "Sustain Pedal",
        71 => "Resonance",
        74 => "Cutoff",
        PITCH_BEND => "Pitch Bend",
        CHANNEL_PRESSURE => "Channel Pressure",
        _ => return None,
    })
}

/// Which kinds of event there are among `controls`, by `Control::num`.
pub fn used(controls: &[Control]) -> [bool; 256] {
    let mut used = [false; 256];
    for c in controls {
        used[usize::from(c.num)] = true;
    }
    used
}

/// The entries of the popup that picks the lane's parameter.
pub fn menu(ui: &mut Ui, used: &[bool; 256], param: &mut LaneParam) {
    let mut item = |ui: &mut Ui, value: LaneParam| {
        // A parameter the region has events of is marked.
        let has = matches!(value, LaneParam::Control(n) if used[usize::from(n)]);
        let label = if has {
            format!("• {}", name(value))
        } else {
            name(value)
        };
        if ui.selectable_label(*param == value, label).clicked() {
            *param = value;
            ui.close();
        }
    };
    item(ui, LaneParam::Velocity);
    ui.separator();
    for num in NAMED {
        item(ui, LaneParam::Control(num));
    }
    ui.separator();
    ui.menu_button(tr("All Controllers"), |ui| {
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                for num in 0..120 {
                    item(ui, LaneParam::Control(num));
                }
            });
    });
}

#[derive(Default)]
pub struct LaneState {
    pub param: LaneParam,
    /// Note whose velocity stem is being dragged.
    vel_drag: Option<usize>,
    /// The last point of a MIDI Draw stroke.
    drawing: Option<(f32, u16)>,
}

/// How beats are laid out in the lane, the same as in the grid above it.
#[derive(Clone, Copy)]
pub struct Axis {
    pub left: f32,
    pub beat_px: f32,
    pub scroll_x: f32,
}

impl Axis {
    pub fn x(&self, beat: f32) -> f32 {
        self.left + beat * self.beat_px - self.scroll_x
    }

    pub fn beat(&self, x: f32) -> f32 {
        (x - self.left + self.scroll_x) / self.beat_px
    }
}

fn value_at(rect: Rect, y: f32, most: u16) -> u16 {
    let t = ((rect.bottom() - y) / (rect.height() - 6.0).max(1.0)).clamp(0.0, 1.0);
    (t * f32::from(most)).round() as u16
}

fn y_of(rect: Rect, value: u16, most: u16) -> f32 {
    rect.bottom() - f32::from(value.min(most)) / f32::from(most) * (rect.height() - 6.0)
}

/// What the lane edits.
pub struct Target<'a> {
    pub notes: &'a mut [Note],
    pub controls: &'a mut Vec<Control>,
    pub selected: &'a mut Vec<usize>,
    /// The region's length in beats.
    pub len: f32,
}

/// Handles the pointer in the lane. Returns true when the region changed.
pub fn edit(
    ui: &Ui,
    rect: Rect,
    axis: Axis,
    state: &mut LaneState,
    t: Target,
    step: f32,
    id: Id,
) -> bool {
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let (down, right, hover, origin) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.secondary_down(),
            i.pointer.hover_pos(),
            i.pointer.press_origin(),
        )
    });
    let mut changed = false;
    match state.param {
        LaneParam::Velocity => {
            state.drawing = None;
            if resp.drag_started() || resp.clicked() {
                if let Some(pt) = origin.or(resp.interact_pointer_pos()) {
                    let near = |n: &Note| (axis.x(n.start) - pt.x).abs();
                    state.vel_drag = t
                        .notes
                        .iter()
                        .enumerate()
                        .filter(|(_, n)| near(n) <= 7.0)
                        .min_by(|a, b| near(a.1).total_cmp(&near(b.1)))
                        .map(|(i, _)| i);
                    if let Some(i) = state.vel_drag {
                        if !t.selected.contains(&i) {
                            *t.selected = vec![i];
                        }
                    }
                }
            }
            if let Some(i) = state.vel_drag {
                if let (true, Some(pt)) = (down || resp.clicked(), hover) {
                    let new = value_at(rect, pt.y, 127).max(1) as i32;
                    if let Some(old) = t.notes.get(i).map(|n| i32::from(n.vel)) {
                        let targets = if t.selected.contains(&i) {
                            t.selected.clone()
                        } else {
                            vec![i]
                        };
                        changed |= add_velocity(t.notes, &targets, new - old);
                    }
                }
                if !down {
                    state.vel_drag = None;
                }
            }
        }
        LaneParam::Control(num) => {
            state.vel_drag = None;
            let most = piano_ops::most(num);
            let at = |pt: Pos2| {
                (
                    axis.beat(pt.x).clamp(0.0, (t.len - 1e-3).max(0.0)),
                    value_at(rect, pt.y, most),
                )
            };
            let inside = hover.filter(|p| rect.contains(*p));
            // The right button rubs events out.
            if right && !down {
                if let (Some(pt), true) = (inside, resp.contains_pointer()) {
                    let beat = axis.beat(pt.x);
                    let reach = 4.0 / axis.beat_px;
                    changed |=
                        piano_ops::erase_controls(t.controls, num, beat - reach, beat + reach);
                }
            }
            if resp.drag_started() && down {
                state.drawing = origin.map(at);
            }
            if let (Some(from), true, Some(pt)) = (state.drawing, down, hover) {
                let to = at(pt);
                piano_ops::draw_controls(t.controls, num, from, to, step);
                state.drawing = Some(to);
                changed = true;
            }
            if resp.clicked() {
                if let Some(pt) = resp.interact_pointer_pos() {
                    let p = at(pt);
                    piano_ops::draw_controls(t.controls, num, p, p, step);
                    changed = true;
                }
            }
            if !down {
                state.drawing = None;
            }
        }
    }
    changed
}

/// Raises or lowers the velocity of the notes `targets`. Returns true if any changed.
pub fn add_velocity(notes: &mut [Note], targets: &[usize], delta: i32) -> bool {
    let mut changed = false;
    for &k in targets {
        if let Some(n) = notes.get_mut(k) {
            let vel = (i32::from(n.vel) + delta).clamp(1, 127) as u8;
            changed |= vel != n.vel;
            n.vel = vel;
        }
    }
    changed
}

/// Draws the lane and its label. `bars` are the bar lines, in beats from the region's start.
#[allow(clippy::too_many_arguments)] // the pieces of the Piano Roll's layout
pub fn draw(
    g: &Painter,
    label: Rect,
    rect: Rect,
    axis: Axis,
    param: LaneParam,
    notes: &[Note],
    controls: &[Control],
    selected: &[usize],
    bars: &[(f64, u32)],
) {
    g.rect_filled(label, 0.0, Color32::from_gray(0x2c));
    let title = match param {
        LaneParam::Velocity => tr("Velocity").to_string(),
        _ => name(param),
    };
    let font = FontId::proportional(10.5);
    let title = crate::mixer::elide(g, &title, &font, label.width() - 4.0);
    g.text(label.center(), Align2::CENTER_CENTER, title, font, TEXT_DIM);
    // A small arrow: the label is the popup that picks what the lane shows.
    let c = label.center() + egui::vec2(0.0, 13.0);
    g.add(egui::Shape::convex_polygon(
        vec![
            c + egui::vec2(-4.0, -2.0),
            c + egui::vec2(4.0, -2.0),
            c + egui::vec2(0.0, 3.0),
        ],
        TEXT_DIM,
        Stroke::NONE,
    ));
    g.rect_filled(rect, 0.0, ROW);
    for f in [0.25f32, 0.5, 0.75] {
        let y = rect.bottom() - f * rect.height();
        g.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, Color32::from_gray(0x36)),
        );
    }
    for &(rel, _) in bars {
        let x = axis.x(rel as f32);
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_gray(0x44)),
        );
    }
    let g = g.with_clip_rect(rect);
    match param {
        LaneParam::Velocity => {
            for (i, n) in notes.iter().enumerate() {
                let x = axis.x(n.start);
                if x < rect.left() - 4.0 || x > rect.right() + 4.0 {
                    continue;
                }
                let top = y_of(rect, u16::from(n.vel), 127);
                let color = if selected.contains(&i) {
                    SELECTED
                } else {
                    LINE
                };
                // Logic shows each note's velocity as a dot with a line along the note.
                let end = axis.x(n.start + n.len).max(x + 2.0);
                g.line_segment([pos2(x, top), pos2(end, top)], Stroke::new(1.5, color));
                g.circle_filled(pos2(x, top), 2.5, DOT);
            }
        }
        LaneParam::Control(num) => {
            let most = piano_ops::most(num);
            // Pitch bend is drawn from its centre.
            let zero = y_of(rect, if num == PITCH_BEND { 8192 } else { 0 }, most);
            let mut events: Vec<&Control> = controls
                .iter()
                .filter(|c| c.num == num && c.chan == 0)
                .collect();
            events.sort_by(|a, b| a.start.total_cmp(&b.start));
            for (k, c) in events.iter().enumerate() {
                let x = axis.x(c.start);
                let next = events.get(k + 1).map_or(rect.right(), |n| axis.x(n.start));
                if next < rect.left() || x > rect.right() {
                    continue;
                }
                let y = y_of(rect, c.val, most);
                let held = Rect::from_two_pos(pos2(x, y), pos2(next, zero));
                g.rect_filled(held, 0.0, LINE.gamma_multiply(0.25));
                g.line_segment([pos2(x, y), pos2(next, y)], Stroke::new(1.5, LINE));
                g.circle_filled(pos2(x, y), 2.0, DOT);
            }
        }
    }
}
