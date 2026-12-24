//! The interface of [`prowave_studio::file_browser::loops_pane`].
pub(crate) use prowave_studio::file_browser::loops_pane::*;

use super::row::{Row, TALL};
use crate::i18n::tr;
use egui::Color32;
use std::collections::BTreeSet;

const AUDIO_COLOR: Color32 = Color32::from_rgb(0x3f, 0x5f, 0xc0);
const INSTRUMENT_COLOR: Color32 = Color32::from_rgb(0x4e, 0xb0, 0x4a);

/// A menu of `choices` with `all` for none of them.
fn menu(ui: &mut egui::Ui, id: &str, chosen: &mut String, all: &str, choices: &BTreeSet<String>) {
    let shown = if chosen.is_empty() {
        all.to_string()
    } else {
        chosen.clone()
    };
    egui::ComboBox::from_id_salt(id)
        .width(super::WIDTH / 2.0 - 16.0)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(chosen, String::new(), all);
            for choice in choices {
                ui.selectable_value(chosen, choice.clone(), choice.as_str());
            }
        });
}

fn header(ui: &mut egui::Ui, v: &mut LoopsPane, gain: &mut f32) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.strong(tr("Loops"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            if ui.button(tr("Choose Folder…")).clicked() {
                if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                    v.choose(picked);
                }
            }
        });
    });
    let instruments = v.choices(|t| &t.category);
    let genres = v.choices(|t| &t.genre);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        menu(
            ui,
            "loop_instrument",
            &mut v.instrument,
            tr("All Instruments"),
            &instruments,
        );
        menu(ui, "loop_genre", &mut v.genre, tr("All Genres"), &genres);
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut v.search)
                .hint_text(tr("Search"))
                .desired_width(super::WIDTH - 24.0),
        );
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(tr("Preview Volume"));
        ui.add(egui::Slider::new(gain, 0.0..=1.0).show_value(false));
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        // A long path must not widen the pane.
        let path = v
            .dir
            .as_ref()
            .map_or_else(String::new, |d| d.display().to_string());
        ui.add(egui::Label::new(egui::RichText::new(path.as_str()).small()).truncate())
            .on_hover_text(path);
    });
}

pub fn show(ui: &mut egui::Ui, s: &mut crate::UiState) {
    let v = &mut s.browser.loops;
    if v.collect() {
        ui.ctx().request_repaint();
    }
    header(ui, v, &mut s.browser.preview.gain);
    ui.separator();
    let shown: Vec<usize> = (0..v.found.len())
        .filter(|&i| v.shows(&v.found[i]))
        .collect();
    if shown.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.weak(if v.scan.is_some() {
                tr("Looking for loops…")
            } else {
                tr("No loops found")
            });
        });
    }
    let mut add = None;
    let preview = &mut s.browser.preview;
    ui.spacing_mut().item_spacing.y = 1.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, TALL, shown.len(), |ui, range| {
            for &i in &shown[range] {
                let e = &v.found[i];
                let green = e.tags.as_ref().is_some_and(|t| t.midi);
                let below = e.tags.as_ref().map(line).unwrap_or_default();
                let row = Row {
                    name: &e.name,
                    below: &below,
                    right: "",
                    square: Some(if green { INSTRUMENT_COLOR } else { AUDIO_COLOR }),
                    selected: preview.is_on(&e.path),
                    height: TALL,
                }
                .show(ui);
                let row = crate::loops::drag_source(ui, &row, &e.path, green);
                if row.clicked() {
                    preview.toggle(&e.path);
                }
                if row.double_clicked() {
                    add = Some(e.path.clone());
                }
            }
        });
    s.loop_pick = add.or(s.loop_pick.take());
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::Tab;
    use super::*;

    #[test]
    fn the_browser_lists_the_factory_loops_and_a_click_previews_one() {
        let dir = tempfile::tempdir().unwrap();
        crate::loops::write_factory_loops(dir.path()).unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Loops);
        s.browser.loops.dir = Some(dir.path().to_path_buf());
        let mut h = crate::ui_test::Harness::new(300.0, 600.0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while (s.browser.loops.found.len() < 6 || s.browser.loops.scan.is_some())
            && std::time::Instant::now() < deadline
        {
            h.frame(vec![], |ui| show(ui, &mut s));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(s.browser.loops.found.len(), 6);
        h.settle(|ui| show(ui, &mut s));
        let green = s
            .browser
            .loops
            .found
            .iter()
            .filter(|e| e.tags.as_ref().is_some_and(|t| t.midi));
        assert_eq!(green.count(), 4);
        // A click on the first row (under the header) previews it.
        let first = s.browser.loops.found[0].path.clone();
        for y in (100..300).step_by(8) {
            if s.browser.preview.is_on(&first) {
                break;
            }
            h.click(egui::pos2(100.0, y as f32), |ui| show(ui, &mut s));
        }
        assert!(s.browser.preview.is_on(&first));
    }
}
