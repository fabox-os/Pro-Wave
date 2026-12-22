//! Pedalboard's window (Logic: Pedalboard): the pedals in a row, each with its footswitch and
//! knobs, the eight macro knobs above them and a list of all pedals to add from. A knob set to a
//! macro follows that macro instead of its own position.

use crate::fxp_common::{mini_knob, Ctl};
use crate::i18n::{tr, trf};
use egui::{vec2, Align, Color32, CornerRadius, Layout, RichText, Stroke, Ui};
use prowave_fx::pedalboard::{bank_of, idx, slots, SlotSettings, GROUPS, MAX_SLOTS, PEDALS};

const MACROS: [&str; 9] = ["–", "A", "B", "C", "D", "E", "F", "G", "H"];

fn colour_of(group: &str) -> Color32 {
    match group {
        "Drive" => Color32::from_rgb(0xc4, 0x52, 0x32),
        "Dynamics" => Color32::from_rgb(0x2f, 0x6f, 0xb0),
        "Filter" => Color32::from_rgb(0x2c, 0x8a, 0x76),
        "Modulation" => Color32::from_rgb(0x6b, 0x52, 0xb4),
        "Pitch" => Color32::from_rgb(0x3f, 0x8f, 0x3c),
        _ => Color32::from_rgb(0x8a, 0x6d, 0x22),
    }
}

/// What a slot asks of the row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum RowEdit {
    Left(usize),
    Right(usize),
    Remove(usize),
}

/// The row after `edit`.
pub(crate) fn apply(row: &mut Vec<SlotSettings>, edit: RowEdit) {
    match edit {
        RowEdit::Left(i) if i > 0 && i < row.len() => row.swap(i - 1, i),
        RowEdit::Right(i) if i + 1 < row.len() => row.swap(i, i + 1),
        RowEdit::Remove(i) if i < row.len() => {
            row.remove(i);
        }
        _ => {}
    }
}

/// A list of all pedals, grouped; returns the chosen one's number (1-based).
fn pedal_list(ui: &mut Ui) -> Option<usize> {
    let mut picked = None;
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            for group in GROUPS {
                ui.label(RichText::new(group).strong().color(colour_of(group)));
                for (i, pedal) in PEDALS.iter().enumerate().filter(|(_, p)| p.group == group) {
                    if ui.button(pedal.name).clicked() {
                        picked = Some(i + 1);
                        ui.close();
                    }
                }
            }
        });
    picked
}

fn pedal_box(ui: &mut Ui, at: usize, slot: &mut SlotSettings) -> Option<RowEdit> {
    let mut edit = None;
    let pedal = slot.pedal.checked_sub(1).and_then(|i| PEDALS.get(i));
    let colour = pedal.map_or(Color32::from_gray(0x40), |p| colour_of(p.group));
    egui::Frame::NONE
        .fill(if slot.on {
            colour.gamma_multiply(0.45)
        } else {
            Color32::from_gray(0x2a)
        })
        .stroke(Stroke::new(1.5, colour))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(112.0);
                ui.horizontal(|ui| {
                    if ui
                        .small_button("‹")
                        .on_hover_text(tr("Move Left"))
                        .clicked()
                    {
                        edit = Some(RowEdit::Left(at));
                    }
                    if ui
                        .small_button("›")
                        .on_hover_text(tr("Move Right"))
                        .clicked()
                    {
                        edit = Some(RowEdit::Right(at));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text(tr("Remove")).clicked() {
                            edit = Some(RowEdit::Remove(at));
                        }
                    });
                });
                let name = pedal.map_or_else(|| tr("Empty"), |p| p.name);
                ui.menu_button(RichText::new(name).size(11.5), |ui| {
                    if let Some(number) = pedal_list(ui) {
                        let on = slot.on;
                        *slot = SlotSettings::new(number);
                        slot.on = on;
                    }
                });
                if let Some(pedal) = pedal {
                    for (k, label) in pedal.knobs.iter().enumerate() {
                        if label.is_empty() {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            if let Some(norm) = mini_knob(ui, slot.knobs[k] / 10.0, 11.0) {
                                slot.knobs[k] = (norm * 100.0).round() / 10.0;
                            }
                            ui.vertical(|ui| {
                                ui.label(RichText::new(*label).size(9.0));
                                egui::ComboBox::from_id_salt(("pedal_macro", at, k))
                                    .width(34.0)
                                    .selected_text(MACROS[slot.macros[k].min(8)])
                                    .show_ui(ui, |ui| {
                                        for (m, name) in MACROS.iter().enumerate() {
                                            ui.selectable_value(&mut slot.macros[k], m, *name);
                                        }
                                    });
                            });
                        });
                    }
                }
                let switch = if slot.on { tr("On") } else { tr("Off") };
                if ui
                    .add_sized(
                        vec2(112.0, 26.0),
                        egui::Button::new(switch).selected(slot.on),
                    )
                    .clicked()
                {
                    slot.on = !slot.on;
                }
            });
        });
    edit
}

pub(crate) fn body(ui: &mut Ui, ctl: &mut Ctl) {
    ui.horizontal_wrapped(|ui| {
        for param in [idx::INPUT, idx::OUTPUT] {
            ctl.knob(ui, param);
        }
        ui.separator();
        for m in 0..8 {
            ctl.knob(ui, idx::MACRO_A + m);
        }
    });
    let mut row: Vec<SlotSettings> = slots(&ctl.bank()).collect();
    let before = row.clone();
    let mut edit = None;
    egui::ScrollArea::horizontal().show(ui, |ui| {
        ui.horizontal_top(|ui| {
            for (at, slot) in row.iter_mut().enumerate() {
                if let Some(e) = pedal_box(ui, at, slot) {
                    edit = Some(e);
                }
            }
        });
    });
    if let Some(e) = edit {
        apply(&mut row, e);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_enabled_ui(row.len() < MAX_SLOTS, |ui| {
            ui.menu_button(tr("Add Pedal"), |ui| {
                if let Some(number) = pedal_list(ui) {
                    row.push(SlotSettings::new(number));
                }
            });
        });
        ui.label(trf("Pedals: {} of {}", &[&row.len(), &MAX_SLOTS]));
    });
    if row != before {
        ctl.set_bank(&bank_of(&row));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pedals_move_and_leave() {
        let mut row = vec![SlotSettings::new(1), SlotSettings::new(2)];
        apply(&mut row, RowEdit::Right(0));
        assert_eq!((row[0].pedal, row[1].pedal), (2, 1));
        apply(&mut row, RowEdit::Left(0));
        assert_eq!(row.len(), 2);
        apply(&mut row, RowEdit::Remove(0));
        assert_eq!((row.len(), row[0].pedal), (1, 1));
        for group in GROUPS {
            assert!(PEDALS.iter().any(|p| p.group == group), "{group}");
        }
    }
}
