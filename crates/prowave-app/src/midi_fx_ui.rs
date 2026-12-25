//! The MIDI FX window (Track > MIDI FX…): the chain of effects of the selected track, with each
//! effect's settings. Changes bump the song revision so the engine gets the new notes. Also the
//! menus of a channel strip's MIDI FX slot.
use crate::i18n::{tr, trf};
use crate::midi_fx::{FxSlot, MidiFx, MAX_FX};
use crate::model::Project;
use crate::native_popup;
use crate::UiState;
use egui::{ComboBox, DragValue, Ui};
use prowave_studio::midi_fx_fields::{
    move_up, new_variation, note, rows, varies, Control, Figure, List,
};
pub(crate) use prowave_studio::midi_fx_slot::{
    add_items, apply, chain_items, label as slot_label, title,
};
#[cfg(test)]
pub(crate) use prowave_studio::midi_fx_slot::{apply_to as apply_slot, SlotAction};

/// One list of an effect's settings; returns whether it changed.
fn list_box(ui: &mut Ui, fx: &mut MidiFx, list: List, id: usize) -> bool {
    let Some((names, now)) = list.choices(fx) else {
        return false;
    };
    let mut picked = None;
    if list == List::Mode {
        for (i, name) in names.iter().enumerate() {
            if ui.selectable_label(i == now, name).clicked() {
                picked = Some(i);
            }
        }
    } else {
        ui.label(list.label());
        let width = match list {
            List::Root => 56.0,
            List::Rate => 64.0,
            List::Chord => 130.0,
            List::Pattern => 110.0,
            List::Target => 100.0,
            _ => 90.0,
        };
        ComboBox::from_id_salt(("fx_list", list.label(), id))
            .selected_text(&names[now.min(names.len() - 1)])
            .width(width)
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    if ui.selectable_label(i == now, name).clicked() {
                        picked = Some(i);
                    }
                }
            });
    }
    picked.is_some_and(|i| list.choose(fx, i))
}

/// One figure of an effect's settings; returns whether it changed.
fn figure_box(ui: &mut Ui, fx: &mut MidiFx, figure: Figure) -> bool {
    let Some(value) = figure.get(fx) else {
        return false;
    };
    ui.label(figure.label());
    let (min, max) = figure.range();
    let mut v = value as i32;
    let drag = DragValue::new(&mut v)
        .range(min as i32..=max as i32)
        .suffix(figure.suffix());
    ui.add(drag).changed() && figure.set(fx, v as f32)
}

/// The settings of one effect; returns whether any changed.
fn settings(ui: &mut Ui, fx: &mut MidiFx, id: usize) -> bool {
    let mut changed = false;
    if let MidiFx::Scripter { source } = fx {
        let edit = egui::TextEdit::multiline(source)
            .code_editor()
            .desired_rows(9)
            .desired_width(430.0)
            .char_limit(crate::scripter::MAX_SCRIPT_CHARS);
        changed |= ui.add(edit).changed();
        match crate::scripter::check(source) {
            Ok(()) => {
                ui.label(tr("The script works"));
            }
            Err(e) => {
                ui.colored_label(egui::Color32::from_rgb(0xe8, 0x70, 0x60), e);
            }
        }
        if ui.button(tr("Start Over")).clicked() {
            *source = crate::scripter::DEFAULT_SCRIPT.to_string();
            changed = true;
        }
    }
    for row in rows(fx) {
        ui.horizontal(|ui| {
            for control in row {
                changed |= match control {
                    Control::List(list) => list_box(ui, fx, list, id),
                    Control::Figure(figure) => figure_box(ui, fx, figure),
                };
            }
        });
    }
    if varies(fx) && ui.button(tr("New Variation")).clicked() {
        changed |= new_variation(fx);
    }
    if let Some(note) = note(fx) {
        ui.label(note);
    }
    changed
}

/// The clicks on track `ti`'s MIDI FX slot, as Logic's: an empty slot opens the menu of
/// effects, a filled one opens the window and right-clicks to its menu. Returns true when the
/// window is wanted.
pub(crate) fn slot_menu(response: &egui::Response, p: &mut Project, ti: usize) -> bool {
    let Some(track) = p.tracks.get(ti) else {
        return false;
    };
    let chain = &track.midi_fx;
    let (action, open) = if chain.is_empty() {
        (native_popup::menu(response, add_items), false)
    } else {
        let action = native_popup::context_menu(response, || chain_items(chain));
        (action, response.clicked())
    };
    action.is_some_and(|action| apply(p, ti, action)) || open
}

/// Draws the window when it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.show_midi_fx {
        return;
    }
    let ti = p.selected_track;
    let Some(name) = p.tracks.get(ti).map(|t| t.name.clone()) else {
        return;
    };
    let mut open = true;
    let mut changed = false;
    egui::Window::new(trf("MIDI FX: {}", &[&name]))
        .id(egui::Id::unique("midi_fx_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            let chain = &mut p.tracks[ti].midi_fx;
            if chain.is_empty() {
                ui.label(tr("No MIDI FX on this track"));
            }
            let (mut remove, mut up) = (None, None);
            let count = chain.len();
            for (i, slot) in chain.iter_mut().enumerate() {
                ui.separator();
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut slot.on, title(&slot.fx)).changed();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            remove = Some(i);
                        }
                        if ui
                            .add_enabled(i + 1 < count, egui::Button::new("↓").small())
                            .clicked()
                        {
                            up = Some(i + 1);
                        }
                        if ui
                            .add_enabled(i > 0, egui::Button::new("↑").small())
                            .clicked()
                        {
                            up = Some(i);
                        }
                    });
                });
                ui.add_enabled_ui(slot.on, |ui| {
                    changed |= settings(ui, &mut slot.fx, i);
                });
            }
            if let Some(i) = remove {
                chain.remove(i);
                changed = true;
            }
            if let Some(i) = up {
                changed |= move_up(chain, i);
            }
            ui.separator();
            let room = chain.len() < MAX_FX;
            ui.add_enabled_ui(room, |ui| {
                ui.menu_button(tr("Add MIDI FX"), |ui| {
                    for fx in MidiFx::all_defaults() {
                        if ui.button(title(&fx)).clicked() {
                            chain.push(FxSlot { fx, on: true });
                            changed = true;
                            ui.close();
                        }
                    }
                });
            });
        });
    if changed {
        p.song_rev += 1;
    }
    if !open {
        s.show_midi_fx = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi_fx::{ArpPattern, ChordKind};
    use crate::ui_test::Harness;
    use prowave_studio::midi_fx_fields::{chord_name, pattern_name};

    #[test]
    fn the_window_draws_every_effect_and_closes() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        s.show_midi_fx = true;
        p.selected_track = 0;
        p.tracks[0].midi_fx = MidiFx::all_defaults()
            .into_iter()
            .map(|fx| FxSlot { fx, on: true })
            .chain([FxSlot {
                fx: MidiFx::Transposer { semitones: 3 },
                on: false,
            }])
            .collect();
        let mut h = Harness::new(900.0, 1400.0);
        let rev = p.song_rev;
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert!(s.show_midi_fx, "still open");
        assert_eq!(p.song_rev, rev, "looking changes nothing");
        // A track that is not there, and a window that is shut, draw nothing.
        p.selected_track = 999;
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        s.show_midi_fx = false;
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
    }

    #[test]
    fn the_slot_menu_adds_bypasses_and_removes() {
        let mut chain = Vec::new();
        assert_eq!(slot_label(&chain), None);
        assert!(apply_slot(&mut chain, SlotAction::Add(2)));
        let first = title(&chain[0].fx);
        assert_eq!(slot_label(&chain).as_deref(), Some(first));
        for _ in 0..MAX_FX {
            apply_slot(&mut chain, SlotAction::Add(0));
        }
        assert_eq!(chain.len(), MAX_FX);
        assert_eq!(slot_label(&chain), Some(format!("{first} +{}", MAX_FX - 1)));
        assert!(apply_slot(&mut chain, SlotAction::Bypass(0)) && !chain[0].on);
        assert!(apply_slot(&mut chain, SlotAction::Remove(0)));
        assert_eq!(chain.len(), MAX_FX - 1);
        assert!(!apply_slot(&mut chain, SlotAction::Remove(99)));
        assert!(!apply_slot(&mut chain, SlotAction::Add(99)));
        assert_eq!(chain_items(&chain).len(), chain.len() + 3);
    }

    #[test]
    fn every_title_and_name_exists_in_english() {
        for fx in MidiFx::all_defaults() {
            assert!(!title(&fx).is_empty());
        }
        for k in ChordKind::ALL {
            assert!(!chord_name(k).is_empty());
        }
        for a in ArpPattern::ALL {
            assert!(!pattern_name(a).is_empty());
        }
    }
}
