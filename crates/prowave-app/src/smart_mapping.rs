//! The mapping view of the Smart Controls: what the chosen knob moves, over which part of its
//! range, its name, and Learn (the next control moved anywhere is added to the knob).
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::smart_layout::{self, Mapping, KNOBS, MAX_MAPS};
use crate::smart_targets::{self as targets, Scope, Target};
use crate::widgets::TEXT_DIM;
use crate::UiState;
use egui::Ui;

/// Learn is listening: for which knob, and where every control stood when it started.
pub struct Learn {
    scope: Scope,
    knob: usize,
    before: Vec<(Target, f32)>,
}

pub fn begin(p: &Project, scope: Scope, knob: usize) -> Learn {
    Learn {
        scope,
        knob,
        before: targets::available(p, scope)
            .into_iter()
            .filter_map(|t| targets::read_own(p, scope, t).map(|v| (t, v)))
            .collect(),
    }
}

/// While Learn listens, takes the first control that moved.
pub(crate) fn poll(p: &mut Project, s: &mut UiState) {
    let Some(learn) = &s.smart.learn else {
        return;
    };
    let scope = crate::smart_controls::scope(p, s);
    if scope != learn.scope || s.smart.knob != learn.knob {
        s.smart.learn = None;
        return;
    }
    let moved = learn
        .before
        .iter()
        .find(|(t, was)| targets::read_own(p, scope, *t).is_some_and(|v| (v - was).abs() > 1e-3));
    let Some(&(target, _)) = moved else {
        return;
    };
    let knob = learn.knob;
    s.smart.learn = None;
    if add(p, scope, knob, target) {
        let (from, name) = targets::label(p, scope, target);
        s.status = Some(trf(
            "Smart Controls: knob {} now moves {}",
            &[&(knob + 1), &format!("{from} · {name}")],
        ));
    }
}

/// Makes knob `knob` move `target` too. Returns whether it was added.
pub fn add(p: &mut Project, scope: Scope, knob: usize, target: Target) -> bool {
    let mut layout = smart_layout::layout(p, scope);
    let Some(k) = layout.knobs.get_mut(knob) else {
        return false;
    };
    if k.maps.len() >= MAX_MAPS || k.maps.iter().any(|m| m.target == target) {
        return false;
    }
    k.maps.push(Mapping::new(target));
    smart_layout::set_custom(p, scope, Some(layout));
    true
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState, scope: Scope) {
    let i = s.smart.knob.min(KNOBS - 1);
    let mut layout = smart_layout::layout(p, scope);
    let before = layout.clone();
    let auto_name = layout.knobs[i]
        .maps
        .first()
        .map_or_else(String::new, |m| targets::label(p, scope, m.target).1);
    let mut reset = false;
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.strong(trf("Knob {}", &[&(i + 1)]));
        ui.add(
            egui::TextEdit::singleline(&mut layout.knobs[i].name)
                .hint_text(auto_name)
                .char_limit(40)
                .desired_width(120.0),
        );
        let learning = s.smart.learn.is_some();
        if ui
            .selectable_label(learning, tr("Learn"))
            .on_hover_text(tr(
                "Move a control of this strip or of one of its plug-ins to map it to the knob",
            ))
            .clicked()
        {
            s.smart.learn = (!learning).then(|| begin(p, scope, i));
        }
        let full = layout.knobs[i].maps.len() >= MAX_MAPS;
        ui.add_enabled_ui(!full, |ui| {
            ui.menu_button(tr("Add Mapping"), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        for target in targets::available(p, scope) {
                            if layout.knobs[i].maps.iter().any(|m| m.target == target) {
                                continue;
                            }
                            let (from, name) = targets::label(p, scope, target);
                            if ui.button(format!("{from} · {name}")).clicked() {
                                layout.knobs[i].maps.push(Mapping::new(target));
                                ui.close();
                            }
                        }
                    });
            });
        });
        if ui.button(tr("Clear")).clicked() {
            layout.knobs[i].maps.clear();
        }
        let custom = smart_layout::custom(p, scope).is_some();
        if ui
            .add_enabled(custom, egui::Button::new(tr("Automatic Mapping")))
            .on_hover_text(tr("Forget your mapping of all eight knobs"))
            .clicked()
        {
            reset = true;
        }
    });
    let mut removed = None;
    for (k, m) in layout.knobs[i].maps.iter_mut().enumerate() {
        let (from, name) = targets::label(p, scope, m.target);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.add_sized(
                [220.0, 18.0],
                egui::Label::new(format!("{from} · {name}")).truncate(),
            );
            for (text, value) in [(tr("Min"), &mut m.min), (tr("Max"), &mut m.max)] {
                ui.label(egui::RichText::new(text).color(TEXT_DIM));
                let mut percent = (*value * 100.0).round();
                if ui
                    .add(
                        egui::DragValue::new(&mut percent)
                            .range(0.0..=100.0)
                            .suffix(" %"),
                    )
                    .changed()
                {
                    *value = percent / 100.0;
                }
            }
            ui.checkbox(&mut m.invert, tr("Invert"));
            if ui.button("×").on_hover_text(tr("Remove")).clicked() {
                removed = Some(k);
            }
        });
    }
    if let Some(k) = removed {
        layout.knobs[i].maps.remove(k);
    }
    if layout.knobs[i].maps.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(egui::RichText::new(tr("This knob moves nothing.")).color(TEXT_DIM));
        });
    }
    if reset {
        smart_layout::set_custom(p, scope, None);
    } else if layout != before {
        smart_layout::set_custom(p, scope, Some(layout));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::Insert;
    use prowave_engine::FxKind;

    #[test]
    fn learn_maps_the_next_control_moved_to_the_knob() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        p.selected_track = 0;
        p.tracks[0].inserts = vec![Insert::new(FxKind::Reverb)];
        s.smart.knob = 2;
        let scope = Scope::Track(0);
        s.smart.learn = Some(begin(&p, scope, 2));
        poll(&mut p, &mut s);
        assert!(s.smart.learn.is_some(), "nothing moved yet");
        // The user turns a control in the effect's window.
        let info = FxKind::Reverb.params()[1];
        p.tracks[0].inserts[0].params[1] = if p.tracks[0].inserts[0].params[1] > info.min {
            info.min
        } else {
            info.max
        };
        poll(&mut p, &mut s);
        assert!(s.smart.learn.is_none());
        let want = Target::Fx {
            slot: 0,
            kind: FxKind::Reverb,
            param: 1,
        };
        let layout = smart_layout::custom(&p, scope).unwrap();
        assert!(layout.knobs[2].maps.iter().any(|m| m.target == want));
        assert!(s.status.is_some());
        assert!(!add(&mut p, scope, 2, want), "already there");
        assert!(!add(&mut p, scope, 99, want));
    }

    #[test]
    fn choosing_another_knob_stops_learning() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        let scope = crate::smart_controls::scope(&p, &s);
        s.smart.learn = Some(begin(&p, scope, 0));
        s.smart.knob = 1;
        poll(&mut p, &mut s);
        assert!(s.smart.learn.is_none());
    }

    #[test]
    fn the_mapping_view_draws_and_keeps_the_automatic_mapping_until_edited() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        s.smart.mapping = true;
        s.smart.knob = 7;
        let mut h = crate::ui_test::Harness::new(1000.0, 360.0);
        h.settle(|ui| crate::smart_controls::panel(ui, &mut p, &mut s));
        assert!(p.tracks[p.selected_track].smart.is_none());
    }
}
