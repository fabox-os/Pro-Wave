//! View > Show Smart Controls (B): eight knobs over the selected track's instrument, effects
//! and channel strip, or the Stereo Out's, docked where the Piano Roll is. What each knob moves
//! is in [`crate::smart_targets`]; the mapping view is [`crate::smart_mapping`].
use crate::editor_pane::{self, Pane};
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::model::Project;
use crate::smart_layout::{self, Knob, KNOBS};
use crate::smart_targets::{self as targets, Scope};
use crate::widgets::{draw_knob, TEXT, TEXT_DIM};
use crate::UiState;
use egui::{pos2, vec2, Align2, FontId, Id, Key, KeyboardShortcut, Modifiers, Rect, Sense, Ui};

const LABELS: &[&str] = &["Show Smart Controls"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| editor_pane::docked(s, Pane::SmartControls),
    apply: |_, _, s| editor_pane::toggle(s, Pane::SmartControls),
    // Logic's key command for Smart Controls.
    shortcut: |_| Some(KeyboardShortcut::new(Modifiers::NONE, Key::B)),
    // Learn also listens while the plug-in windows are used and the pane is hidden.
    show: |_, p, s| crate::smart_mapping::poll(p, s),
    ..Feature::NONE
};

#[derive(Default)]
pub struct SmartState {
    /// The Stereo Out's controls are shown instead of the selected track's.
    pub master: bool,
    /// The mapping view is open under the knobs.
    pub mapping: bool,
    /// The knob the mapping view edits.
    pub knob: usize,
    pub learn: Option<crate::smart_mapping::Learn>,
    /// The knob being turned and where it stands.
    drag: Option<(usize, f32)>,
}

pub fn scope(p: &Project, s: &UiState) -> Scope {
    if s.smart.master || p.tracks.is_empty() {
        Scope::Master
    } else {
        Scope::Track(p.selected_track.min(p.tracks.len() - 1))
    }
}

/// Where the knob stands: from the first thing it moves that is still there.
pub fn knob_value(p: &Project, scope: Scope, knob: &Knob) -> Option<f32> {
    knob.maps
        .iter()
        .find_map(|m| targets::read(p, scope, m.target).map(|n| m.knob(n)))
}

/// Turns the knob to `k` (0..=1).
pub fn turn(p: &mut Project, scope: Scope, knob: &Knob, k: f32) {
    for m in &knob.maps {
        targets::write(p, scope, m.target, m.scaled(k));
    }
}

/// The name under the knob: the user's, else that of what it moves.
pub fn knob_name(p: &Project, scope: Scope, knob: &Knob) -> String {
    if !knob.name.is_empty() {
        return knob.name.clone();
    }
    knob.maps
        .first()
        .map_or_else(String::new, |m| targets::label(p, scope, m.target).1)
}

pub(crate) fn panel(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            header(ui, p, s);
            let scope = scope(p, s);
            knobs(ui, p, s, scope);
            if s.smart.mapping {
                ui.separator();
                crate::smart_mapping::show(ui, p, s, scope);
            }
        });
}

fn header(ui: &mut Ui, p: &Project, s: &mut UiState) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        let master = s.smart.master || p.tracks.is_empty();
        if ui.selectable_label(!master, tr("Track")).clicked() {
            s.smart.master = false;
        }
        if ui.selectable_label(master, tr("Master")).clicked() {
            s.smart.master = true;
        }
        ui.separator();
        match scope(p, s) {
            Scope::Track(t) => ui.strong(&p.tracks[t].name),
            Scope::Master => ui.strong("Stereo Out"),
        };
        ui.separator();
        if ui
            .selectable_label(s.smart.mapping, tr("Mapping"))
            .on_hover_text(tr("Choose what each knob moves"))
            .clicked()
        {
            s.smart.mapping = !s.smart.mapping;
            if !s.smart.mapping {
                s.smart.learn = None;
            }
        }
    });
}

fn knobs(ui: &mut Ui, p: &mut Project, s: &mut UiState, scope: Scope) {
    let layout = smart_layout::layout(p, scope);
    let width = ui.available_width().max(KNOBS as f32 * 60.0);
    let (row, _) = ui.allocate_exact_size(vec2(width, 112.0), Sense::hover());
    let cell = (row.width() / KNOBS as f32).min(130.0);
    let left = row.left() + (row.width() - cell * KNOBS as f32) / 2.0;
    for (i, knob) in layout.knobs.iter().enumerate() {
        let rect = Rect::from_min_size(
            pos2(left + cell * i as f32, row.top()),
            vec2(cell, row.height()),
        );
        let g = ui.painter_at(rect);
        if s.smart.mapping && s.smart.knob == i {
            g.rect_filled(rect.shrink(2.0), 6.0, egui::Color32::from_white_alpha(14));
        }
        let resp = ui.interact(rect, Id::unique(("smart_knob", i)), Sense::click_and_drag());
        if resp.clicked() || resp.drag_started() {
            s.smart.knob = i;
        }
        let value = knob_value(p, scope, knob);
        let held = s.smart.drag.filter(|(k, _)| *k == i).map(|(_, v)| v);
        let centre = pos2(rect.center().x, rect.top() + 40.0);
        draw_knob(&g, centre, 22.0, held.or(value).unwrap_or(0.0) * 2.0 - 1.0);
        let name = knob_name(p, scope, knob);
        let font = FontId::proportional(11.5);
        let name = if value.is_none() && name.is_empty() {
            "—".to_string()
        } else {
            crate::mixer::elide(&g, &name, &font, cell - 8.0)
        };
        let colour = if value.is_some() { TEXT } else { TEXT_DIM };
        g.text(
            pos2(centre.x, rect.top() + 78.0),
            Align2::CENTER_CENTER,
            name,
            font,
            colour,
        );
        if let Some(m) = knob.maps.first() {
            let mut text = targets::value_text(p, scope, m.target);
            if knob.maps.len() > 1 {
                text = format!("{text}  +{}", knob.maps.len() - 1);
            }
            g.text(
                pos2(centre.x, rect.top() + 95.0),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(10.5),
                TEXT_DIM,
            );
        }
        let resp = resp.on_hover_text(tooltip(p, scope, i, knob));
        // Learn listens for a control moved elsewhere, not for these knobs.
        if s.smart.learn.is_some() {
            continue;
        }
        if resp.double_clicked() {
            for m in &knob.maps {
                let n = targets::default_norm(p, scope, m.target);
                targets::write(p, scope, m.target, n);
                targets::release(p, scope, m.target);
            }
            continue;
        }
        if resp.drag_started() {
            s.smart.drag = value.map(|v| (i, v));
        }
        if resp.dragged() {
            if let Some((k, v)) = s.smart.drag.filter(|(k, _)| *k == i) {
                let fine = if ui.input(|i| i.modifiers.shift) {
                    0.2
                } else {
                    1.0
                };
                let v = (v - resp.drag_delta().y * fine / 150.0).clamp(0.0, 1.0);
                s.smart.drag = Some((k, v));
                turn(p, scope, knob, v);
            }
        }
        if resp.drag_stopped() {
            s.smart.drag = None;
            for m in &knob.maps {
                targets::release(p, scope, m.target);
            }
        }
    }
}

fn tooltip(p: &Project, scope: Scope, i: usize, knob: &Knob) -> String {
    let mut text = trf("Knob {}", &[&(i + 1)]);
    for m in &knob.maps {
        let (from, name) = targets::label(p, scope, m.target);
        text.push_str(&format!("\n{from} · {name}"));
    }
    text
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::smart_targets::Target;

    #[test]
    fn the_entry_and_its_key_show_and_hide_the_pane() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        crate::menus::apply("Show Smart Controls", &mut p, &mut s);
        assert!(crate::menus::checked("Show Smart Controls", &p, &s));
        assert_eq!(
            (FEATURE.shortcut)("Show Smart Controls")
                .unwrap()
                .logical_key,
            Key::B
        );
        crate::menus::apply("Show Smart Controls", &mut p, &mut s);
        assert!(!crate::menus::checked("Show Smart Controls", &p, &s));
    }

    /// Dragging the last knob of the docked pane up raises the selected track's fader.
    #[test]
    fn dragging_a_knob_moves_the_track() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        p.selected_track = 0;
        p.tracks[0].volume_db = -20.0;
        let mut h = crate::ui_test::Harness::new(1040.0, 320.0);
        let draw = |p: &mut Project, s: &mut UiState, ui: &mut Ui| {
            editor_pane::dock(ui, p, s, Pane::SmartControls)
        };
        h.settle(|ui| draw(&mut p, &mut s, ui));
        // Eight knobs of 130 points; the last one is Volume.
        let at = pos2(975.0, 90.0);
        h.drag(
            &[at, at - vec2(0.0, 30.0), at - vec2(0.0, 60.0)],
            egui::PointerButton::Primary,
            |ui| draw(&mut p, &mut s, ui),
        );
        assert!(p.tracks[0].volume_db > -8.0, "{}", p.tracks[0].volume_db);
        assert!(s.smart.drag.is_none());
        // Master: the last knob is the Stereo Out's fader.
        s.smart.master = true;
        let before = p.master_vol;
        h.settle(|ui| draw(&mut p, &mut s, ui));
        h.drag(
            &[at, at + vec2(0.0, 30.0), at + vec2(0.0, 60.0)],
            egui::PointerButton::Primary,
            |ui| draw(&mut p, &mut s, ui),
        );
        assert!(p.master_vol < before);
    }

    #[test]
    fn a_knob_moves_every_target_over_its_range() {
        let mut p = Project::demo();
        let scope = Scope::Track(0);
        let mut volume = smart_layout::Mapping::new(Target::Volume);
        volume.max = 0.5;
        let mut pan = smart_layout::Mapping::new(Target::Pan);
        pan.invert = true;
        let knob = Knob {
            name: String::new(),
            maps: vec![volume, pan],
        };
        turn(&mut p, scope, &knob, 1.0);
        assert!((p.tracks[0].volume_db + 27.0).abs() < 1e-3);
        assert_eq!(p.tracks[0].pan, -1.0);
        assert!((knob_value(&p, scope, &knob).unwrap() - 1.0).abs() < 1e-3);
        assert_eq!(knob_name(&p, scope, &knob), "Volume");
    }
}
