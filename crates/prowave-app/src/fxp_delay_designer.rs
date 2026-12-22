//! Delay Designer's tap editor (Logic: Delay Designer's main display): the taps on a time line,
//! one view for each of what a tap has (level, pan, pitch, cutoff, resonance). Click the empty
//! display to make a tap, drag one to move it in time and value, right-click it to remove it;
//! the selected tap's settings are listed below.

use crate::fxp_common::Ctl;
use crate::i18n::{tr, trf};
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui};
use prowave_fx::delay_designer::{bank_of, idx, taps, Tap, MAX_TAPS, MAX_TIME_MS};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum View {
    #[default]
    Level,
    Pan,
    Pitch,
    Cutoff,
    Resonance,
}

pub(crate) const VIEWS: [View; 5] = [
    View::Level,
    View::Pan,
    View::Pitch,
    View::Cutoff,
    View::Resonance,
];

impl View {
    fn name(self) -> &'static str {
        match self {
            View::Level => tr("Level"),
            View::Pan => tr("Pan"),
            View::Pitch => tr("Transpose"),
            View::Cutoff => tr("Cutoff"),
            View::Resonance => tr("Resonance"),
        }
    }

    /// Where a tap sits (0 at the bottom, 1 at the top).
    pub(crate) fn height_of(self, t: &Tap) -> f32 {
        match self {
            View::Level => (t.level_db + 60.0) / 66.0,
            View::Pan => (t.pan + 1.0) / 2.0,
            View::Pitch => (t.pitch + 24.0) / 48.0,
            View::Cutoff => (t.low_pass / 20.0).log10() / 3.0,
            View::Resonance => t.resonance,
        }
    }

    /// Sets what the view shows from a height 0..=1.
    pub(crate) fn set_height(self, t: &mut Tap, h: f32) {
        let h = h.clamp(0.0, 1.0);
        match self {
            View::Level => t.level_db = (h * 66.0 - 60.0).clamp(-60.0, 6.0),
            View::Pan => t.pan = h * 2.0 - 1.0,
            View::Pitch => t.pitch = (h * 48.0 - 24.0).round(),
            View::Cutoff => t.low_pass = 20.0 * 1000f32.powf(h),
            View::Resonance => t.resonance = h,
        }
    }

    /// The height a tap's stem starts from.
    fn base(self) -> f32 {
        match self {
            View::Pan | View::Pitch => 0.5,
            _ => 0.0,
        }
    }
}

/// The time at the right edge of the display, in ms: room for the last tap, in round steps.
pub(crate) fn span_ms(taps: &[Tap]) -> f32 {
    let last = taps.iter().map(|t| t.time_ms).fold(0.0, f32::max);
    ((last * 1.15 / 500.0).ceil() * 500.0).clamp(1_000.0, MAX_TIME_MS)
}

/// The tap of the display under `pos`, if any.
fn hit(taps: &[Tap], view: View, rect: Rect, span: f32, pos: Pos2) -> Option<usize> {
    taps.iter()
        .enumerate()
        .map(|(i, t)| (i, place(t, view, rect, span).distance(pos)))
        .filter(|(_, d)| *d <= 10.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn place(t: &Tap, view: View, rect: Rect, span: f32) -> Pos2 {
    pos2(
        rect.left() + rect.width() * t.time_ms / span,
        rect.bottom() - rect.height() * view.height_of(t),
    )
}

/// A new tap where the display was clicked.
pub(crate) fn tap_at(view: View, rect: Rect, span: f32, pos: Pos2) -> Tap {
    let mut tap = Tap {
        time_ms: ((pos.x - rect.left()) / rect.width() * span)
            .round()
            .clamp(1.0, MAX_TIME_MS),
        ..Tap::default()
    };
    view.set_height(&mut tap, (rect.bottom() - pos.y) / rect.height());
    tap
}

#[derive(Clone, Copy, Default)]
struct Editing {
    view: View,
    selected: usize,
    /// The tap being dragged.
    dragging: Option<usize>,
}

pub(crate) fn body(ui: &mut Ui, ctl: &mut Ctl) {
    let id = egui::Id::unique(("delay_designer", ctl.slot));
    let mut state: Editing = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let mut list: Vec<Tap> = taps(&ctl.bank()).collect();
    ui.horizontal(|ui| {
        for view in VIEWS {
            if ui
                .selectable_label(state.view == view, view.name())
                .clicked()
            {
                state.view = view;
            }
        }
        ui.add_space(12.0);
        ui.label(trf("Taps: {} of {}", &[&list.len(), &MAX_TAPS]));
    });
    let changed = display(ui, &mut state, &mut list, ctl);
    let changed = selected_row(ui, &mut state, &mut list) || changed;
    if changed {
        ctl.set_bank(&bank_of(&list));
    }
    ui.data_mut(|d| d.insert_temp(id, state));
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        for param in [
            idx::DRY,
            idx::WET,
            idx::FEEDBACK,
            idx::FEEDBACK_TAP,
            idx::SPREAD,
            idx::TRANSPOSE,
            idx::SYNC,
            idx::REF_TEMPO,
            idx::GRID,
        ] {
            ctl.control(ui, param);
        }
    });
}

fn display(ui: &mut Ui, state: &mut Editing, list: &mut Vec<Tap>, ctl: &Ctl) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::click_and_drag());
    let span = span_ms(list);
    let area = rect.shrink2(vec2(10.0, 10.0));
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 5.0, Color32::from_rgb(0x12, 0x13, 0x16));
    for k in 1..10 {
        let x = area.left() + area.width() * k as f32 / 10.0;
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_white_alpha(14)),
        );
    }
    g.text(
        pos2(rect.right() - 6.0, rect.bottom() - 4.0),
        Align2::RIGHT_BOTTOM,
        format!("{:.1} s", span / 1000.0),
        FontId::monospace(9.0),
        Color32::from_gray(0x80),
    );
    let view = state.view;
    let mut changed = false;
    let pointer = response.interact_pointer_pos();
    if response.drag_started() {
        let start = ui.input(|i| i.pointer.press_origin()).or(pointer);
        state.dragging = start.and_then(|p| hit(list, view, area, span, p));
        if let Some(i) = state.dragging {
            state.selected = i;
        }
    }
    if let (Some(i), Some(p), true) = (state.dragging, pointer, response.dragged()) {
        if let Some(t) = list.get_mut(i) {
            t.time_ms = ((p.x - area.left()) / area.width() * span)
                .round()
                .clamp(1.0, MAX_TIME_MS);
            view.set_height(t, (area.bottom() - p.y) / area.height());
            changed = true;
        }
    }
    if response.drag_stopped() {
        state.dragging = None;
    }
    if let Some(p) = pointer {
        if response.secondary_clicked() {
            if let Some(i) = hit(list, view, area, span, p) {
                list.remove(i);
                state.selected = state.selected.min(list.len().saturating_sub(1));
                changed = true;
            }
        } else if response.clicked() {
            match hit(list, view, area, span, p) {
                Some(i) => state.selected = i,
                None if list.len() < MAX_TAPS => {
                    list.push(tap_at(view, area, span, p));
                    state.selected = list.len() - 1;
                    changed = true;
                }
                None => {}
            }
        }
    }
    let base = area.bottom() - area.height() * view.base();
    for (i, t) in list.iter().enumerate() {
        let at = place(t, view, area, span);
        let color = if t.mute {
            Color32::from_gray(0x60)
        } else {
            ctl.accent
        };
        g.line_segment([pos2(at.x, base), at], Stroke::new(2.0, color));
        g.circle_filled(at, 4.5, color);
        if i == state.selected {
            g.circle_stroke(at, 7.5, Stroke::new(1.5, Color32::WHITE));
        }
        g.text(
            pos2(at.x, rect.top() + 4.0),
            Align2::CENTER_TOP,
            format!("{}", i + 1),
            FontId::proportional(9.0),
            color,
        );
    }
    changed
}

/// The selected tap's settings, with the button that removes it.
fn selected_row(ui: &mut Ui, state: &mut Editing, list: &mut Vec<Tap>) -> bool {
    let Some(t) = list.get_mut(state.selected) else {
        ui.label(tr("Click the display to add a tap."));
        return false;
    };
    let before = *t;
    let mut remove = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(trf("Tap {}", &[&(state.selected + 1)]));
        let field = |ui: &mut Ui, label: &str, v: &mut f32, lo: f32, hi: f32, unit: &str| {
            ui.label(label);
            let speed = f64::from((hi - lo) / 300.0).max(0.01);
            ui.add(
                egui::DragValue::new(v)
                    .range(lo..=hi)
                    .speed(speed)
                    .max_decimals(1)
                    .suffix(unit),
            );
        };
        field(ui, tr("Time"), &mut t.time_ms, 1.0, MAX_TIME_MS, " ms");
        field(ui, tr("Level"), &mut t.level_db, -60.0, 6.0, " dB");
        field(ui, tr("Pan"), &mut t.pan, -1.0, 1.0, "");
        field(ui, tr("Transpose"), &mut t.pitch, -24.0, 24.0, " st");
        field(ui, tr("High Cut"), &mut t.low_pass, 20.0, 20_000.0, " Hz");
        field(ui, tr("Low Cut"), &mut t.high_pass, 20.0, 20_000.0, " Hz");
        field(ui, tr("Resonance"), &mut t.resonance, 0.0, 1.0, "");
        ui.checkbox(&mut t.mute, tr("Mute"));
        remove = ui.button(tr("Delete")).clicked();
    });
    let changed = *t != before;
    if remove {
        list.remove(state.selected);
        state.selected = state.selected.min(list.len().saturating_sub(1));
    }
    changed || remove
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_makes_a_tap_where_it_was() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1_000.0, 100.0));
        let t = tap_at(View::Level, area, 2_000.0, pos2(250.0, 0.0));
        assert_eq!(t.time_ms, 500.0);
        assert_eq!(t.level_db, 6.0);
        let t = tap_at(View::Pan, area, 2_000.0, pos2(1_000.0, 100.0));
        assert_eq!((t.time_ms, t.pan), (2_000.0, -1.0));
        assert_eq!(
            hit(&[t], View::Pan, area, 2_000.0, pos2(998.0, 99.0)),
            Some(0)
        );
        assert_eq!(hit(&[t], View::Pan, area, 2_000.0, pos2(500.0, 50.0)), None);
    }

    #[test]
    fn the_views_go_both_ways_and_the_time_line_fits() {
        for view in VIEWS {
            let mut t = Tap::default();
            view.set_height(&mut t, 0.75);
            assert!((view.height_of(&t) - 0.75).abs() < 0.02, "{view:?}");
        }
        assert_eq!(span_ms(&[]), 1_000.0);
        let late = Tap {
            time_ms: 4_000.0,
            ..Tap::default()
        };
        assert_eq!(span_ms(&[late]), 5_000.0);
    }

    #[test]
    fn clicking_the_display_adds_a_tap_and_a_right_click_removes_it() {
        use crate::model::{Insert, Track};
        let mut insert = Insert::new(prowave_engine::FxKind::DelayDesigner);
        let track = Track::new("t", crate::model::TrackKind::Audio);
        let count = |insert: &Insert| taps(&crate::fx_banks::of(insert.kind, insert.bank)).count();
        let before = count(&insert);
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        let mut run = |ui: &mut Ui| {
            let mut ctl = Ctl::new(&mut insert, &track, 0, 0.0, Color32::WHITE);
            body(ui, &mut ctl);
            insert = ctl.insert;
        };
        h.settle(&mut run);
        let spot = pos2(700.0, 100.0);
        h.click(spot, &mut run);
        h.right_click(pos2(5.0, 590.0), &mut run);
        assert_eq!(count(&insert), before + 1);
        let mut run = |ui: &mut Ui| {
            let mut ctl = Ctl::new(&mut insert, &track, 0, 0.0, Color32::WHITE);
            body(ui, &mut ctl);
            insert = ctl.insert;
        };
        h.right_click(spot, &mut run);
        assert_eq!(count(&insert), before);
    }
}
