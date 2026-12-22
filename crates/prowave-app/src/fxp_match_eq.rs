//! Match EQ's window (Logic: Match EQ): learn the reference (from the side chain's bus, or from
//! this strip while the reference plays on it), learn the current sound, and the correction
//! curve follows. Learning runs here, off the audio thread.

use crate::fx_tap::Tap;
use crate::fxp_common::Ctl;
use crate::i18n::{tr, trf};
use egui::{pos2, vec2, Color32, Pos2, Sense, Stroke, Ui};
use prowave_fx::match_eq::{
    band_hz, curve, idx, Learner, BANDS, CURRENT, CURVE, REFERENCE, UNKNOWN,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Learning {
    Reference,
    Current,
}

#[derive(Clone)]
struct Session {
    learning: Learning,
    learner: Arc<Mutex<Learner>>,
}

/// Puts a learned spectrum into the bank and makes the curve again.
pub(crate) fn learned(bank: &mut [f32], what: Learning, spectrum: &[f32; BANDS], smoothing: f32) {
    let at = match what {
        Learning::Reference => REFERENCE,
        Learning::Current => CURRENT,
    };
    if let Some(part) = bank.get_mut(at..at + BANDS) {
        part.copy_from_slice(spectrum);
    }
    recompute(bank, smoothing);
}

/// The curve from the two spectra of the bank; true when it changed.
pub(crate) fn recompute(bank: &mut [f32], smoothing: f32) -> bool {
    let (Some(reference), Some(current)) = (
        bank.get(REFERENCE..REFERENCE + BANDS),
        bank.get(CURRENT..CURRENT + BANDS),
    ) else {
        return false;
    };
    let new = curve(reference, current, smoothing);
    let Some(old) = bank.get_mut(CURVE..CURVE + BANDS) else {
        return false;
    };
    let changed = old.iter().zip(new).any(|(a, b)| (*a - b).abs() > 0.01);
    if changed {
        old.copy_from_slice(&new);
    }
    changed
}

fn known(spectrum: &[f32]) -> bool {
    spectrum.iter().any(|v| *v > UNKNOWN + 1.0)
}

pub(crate) fn body(ui: &mut Ui, ctl: &mut Ctl, tap: &Tap) {
    let id = egui::Id::unique(("match_eq", ctl.slot));
    let mut session: Option<Session> = ui.data(|d| d.get_temp(id));
    let mut bank = ctl.bank();
    let smoothing = ctl.value(idx::SMOOTHING);
    let side = ctl.value(idx::SIDE_CHAIN).round() >= 1.0;
    if let Some(s) = &session {
        if let Ok(mut learner) = s.learner.lock() {
            for [input, other] in tap.fresh() {
                let x = if side && s.learning == Learning::Reference {
                    *other
                } else {
                    *input
                };
                learner.push(x);
            }
        }
        ui.ctx().request_repaint();
    }
    ui.horizontal(|ui| {
        for (what, label) in [
            (Learning::Reference, tr("Learn Reference")),
            (Learning::Current, tr("Learn Current")),
        ] {
            let active = session.as_ref().is_some_and(|s| s.learning == what);
            if ui.selectable_label(active, label).clicked() {
                // Ending one keeps what it heard; starting another ends the first.
                if let Some(s) = session.take() {
                    if let Ok(l) = s.learner.lock() {
                        if l.frames() > 0 {
                            learned(&mut bank, s.learning, &l.spectrum(), smoothing);
                        }
                    }
                }
                if !active {
                    let rate = if tap.rate() > 0.0 {
                        tap.rate()
                    } else {
                        48_000.0
                    };
                    session = Some(Session {
                        learning: what,
                        learner: Arc::new(Mutex::new(Learner::new(rate))),
                    });
                }
            }
        }
        if ui.button(tr("Clear")).clicked() {
            bank = ctl
                .insert
                .kind
                .ext()
                .map_or(Vec::new(), |k| k.default_bank());
            session = None;
        }
        if let Some(s) = &session {
            let frames = s.learner.lock().map_or(0, |l| l.frames());
            ui.label(trf("Learning… {} frames", &[&frames]));
        }
    });
    if recompute(&mut bank, smoothing) || bank != ctl.bank() {
        ctl.set_bank(&bank);
    }
    ui.data_mut(|d| {
        if let Some(s) = session {
            d.insert_temp(id, s);
        } else {
            d.remove::<Session>(id);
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
    let x_of = |hz: f32| rect.left() + (hz / 20.0).log10() / 3.0 * rect.width();
    let y_of = |db: f32| rect.center().y - db.clamp(-30.0, 30.0) / 30.0 * rect.height() / 2.0;
    g.line_segment(
        [pos2(rect.left(), y_of(0.0)), pos2(rect.right(), y_of(0.0))],
        Stroke::new(1.0, Color32::from_white_alpha(30)),
    );
    let line = |values: &[f32], offset: f32, color: Color32, width: f32| {
        let points: Vec<Pos2> = values
            .iter()
            .enumerate()
            .map(|(i, v)| pos2(x_of(band_hz(i)), y_of(v - offset)))
            .collect();
        g.add(egui::Shape::line(points, Stroke::new(width, color)));
    };
    let part = |at: usize| bank.get(at..at + BANDS);
    for (at, color) in [
        (REFERENCE, Color32::from_rgb(0xe8, 0xb4, 0x5a)),
        (CURRENT, Color32::from_gray(0xb0)),
    ] {
        if let Some(s) = part(at).filter(|s| known(s)) {
            let heard: Vec<f32> = s.iter().copied().filter(|v| *v > -90.0).collect();
            let mean = heard.iter().sum::<f32>() / heard.len().max(1) as f32;
            line(s, mean, color, 1.0);
        }
    }
    if let Some(c) = part(CURVE) {
        let apply = ctl.value(idx::APPLY) / 100.0;
        let applied: Vec<f32> = c.iter().map(|v| v * apply).collect();
        line(&applied, 0.0, ctl.accent, 2.2);
    }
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
