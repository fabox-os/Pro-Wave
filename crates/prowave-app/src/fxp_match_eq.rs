//! Match EQ's window (Logic: Match EQ): learn the reference (from the side chain's bus, or from
//! this strip while the reference plays on it), learn the current sound, and the correction
//! curve follows. Learning runs here, off the audio thread.

use crate::fx_tap::Tap;
use crate::fxp_common::Ctl;
use crate::i18n::{tr, trf};
use egui::{pos2, vec2, Color32, Pos2, Sense, Stroke, Ui};
use prowave_fx::match_eq::idx;
#[cfg(test)]
use prowave_fx::match_eq::{BANDS, CURVE};
pub(crate) use prowave_studio::fxp_match_eq::*;

pub(crate) fn body(ui: &mut Ui, ctl: &mut Ctl, tap: &Tap) {
    let id = egui::Id::unique(("match_eq", ctl.slot));
    let mut learn: Option<Learn> = ui.data(|d| d.get_temp(id));
    let mut bank = ctl.bank();
    let smoothing = ctl.value(idx::SMOOTHING);
    let side = ctl.value(idx::SIDE_CHAIN).round() >= 1.0;
    if let Some(l) = &learn {
        l.listen(tap.fresh(), side);
        ui.ctx().request_repaint();
    }
    ui.horizontal(|ui| {
        for (what, label) in [
            (Learning::Reference, tr("Learn Reference")),
            (Learning::Current, tr("Learn Current")),
        ] {
            let active = learn.as_ref().is_some_and(|l| l.what == what);
            if ui.selectable_label(active, label).clicked() {
                press_learn(&mut learn, what, &mut bank, smoothing, tap.rate());
            }
        }
        if ui.button(tr("Clear")).clicked() {
            bank = ctl
                .insert
                .kind
                .ext()
                .map_or(Vec::new(), |k| k.default_bank());
            learn = None;
        }
        if let Some(l) = &learn {
            ui.label(trf("Learning… {} frames", &[&l.frames()]));
        }
    });
    if recompute(&mut bank, smoothing) || bank != ctl.bank() {
        ctl.set_bank(&bank);
    }
    ui.data_mut(|d| {
        if let Some(l) = learn {
            d.insert_temp(id, l);
        } else {
            d.remove::<Learn>(id);
        }
    });
    graph(ui, ctl, &bank);
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        for param in [idx::APPLY, idx::SMOOTHING, idx::OUTPUT, idx::SIDE_CHAIN] {
            ctl.control(ui, param);
        }
    });
    if !side {
        ui.label(tr(
            "Without a side chain, play the reference on this strip to learn it.",
        ));
    }
}

/// The learned spectra (levels around their own average) and the correction as applied.
fn graph(ui: &mut Ui, ctl: &Ctl, bank: &[f32]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 200.0), Sense::hover());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 5.0, Color32::from_rgb(0x12, 0x13, 0x16));
    let at = |(x, y): (f32, f32)| {
        pos2(
            rect.left() + x * rect.width(),
            rect.top() + y * rect.height(),
        )
    };
    g.line_segment(
        [at((0.0, 0.5)), at((1.0, 0.5))],
        Stroke::new(1.0, Color32::from_white_alpha(30)),
    );
    let line = |values: Vec<(f32, f32)>, color: Color32, width: f32| {
        let points: Vec<Pos2> = values.into_iter().map(at).collect();
        g.add(egui::Shape::line(points, Stroke::new(width, color)));
    };
    let lines = lines(bank, ctl.value(idx::APPLY));
    line(lines.reference, Color32::from_rgb(0xe8, 0xb4, 0x5a), 1.0);
    line(lines.current, Color32::from_gray(0xb0), 1.0);
    line(lines.curve, ctl.accent, 2.2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learning_both_sounds_makes_the_curve() {
        let mut bank = prowave_fx::match_eq::default_bank();
        let mut bright = [-30.0; BANDS];
        bright[24] = -20.0;
        learned(&mut bank, Learning::Reference, &bright, 0.0);
        assert!(bank[CURVE..].iter().all(|v| *v == 0.0), "one is not enough");
        learned(&mut bank, Learning::Current, &[-30.0; BANDS], 0.0);
        assert!(bank[CURVE + 24] > 8.0, "{}", bank[CURVE + 24]);
        assert!(!recompute(&mut bank, 0.0), "nothing new");
        assert!(recompute(&mut bank, 100.0), "smoothing changes it");
    }
}
