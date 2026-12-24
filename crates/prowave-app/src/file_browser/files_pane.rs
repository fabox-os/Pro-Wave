//! The interface of [`prowave_studio::file_browser::files_pane`].
pub(crate) use prowave_studio::file_browser::files_pane::*;

use super::row::{Row, PLAIN};
use super::scan::Sort;
use super::{computer, home};
use crate::i18n::tr;

fn header(ui: &mut egui::Ui, v: &mut FilesPane, gain: &mut f32) {
    let dir = v.dir.clone().unwrap_or_default();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.strong(tr("All Files"));
    });
    // Two rows, so that long translations do not wrap unevenly.
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        if ui
            .add_enabled(!v.history.is_empty(), egui::Button::new(tr("Back")))
            .clicked()
        {
            v.back();
        }
        if ui
            .add_enabled(
                dir.parent().is_some(),
                egui::Button::new(tr("Enclosing Folder")),
            )
            .clicked()
        {
            if let Some(parent) = dir.parent() {
                v.go(parent.to_path_buf());
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        if ui.button(tr("Home")).clicked() {
            if let Some(home) = home() {
                v.go(home);
            }
        }
        if ui.button(tr("Computer")).clicked() {
            v.go(computer());
        }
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
        ui.label(tr("Sort by"));
        egui::ComboBox::from_id_salt("files_sort")
            .selected_text(sort_name(v.sort))
            .show_ui(ui, |ui| {
                for sort in Sort::ALL {
                    ui.selectable_value(&mut v.sort, sort, sort_name(sort));
                }
            });
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(tr("Preview Volume"));
        ui.add(egui::Slider::new(gain, 0.0..=1.0).show_value(false));
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        // A long path must not widen the pane.
        let path = dir.display().to_string();
        ui.add(egui::Label::new(egui::RichText::new(path.as_str()).small()).truncate())
            .on_hover_text(path);
    });
}

pub fn show(ui: &mut egui::Ui, s: &mut crate::UiState) {
    s.browser.files.refresh();
    header(ui, &mut s.browser.files, &mut s.browser.preview.gain);
    ui.separator();
    let shown = s.browser.files.shown();
    let (mut click, mut add) = (None, None);
    ui.spacing_mut().item_spacing.y = 1.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, PLAIN, shown.len(), |ui, range| {
            for &i in &shown[range] {
                let e = &s.browser.files.entries[i];
                let name = if e.folder {
                    format!("▸ {}", e.name)
                } else {
                    e.name.clone()
                };
                let right = if e.folder {
                    String::new()
                } else {
                    format!("{} · {}", kind(e), size_text(e.size))
                };
                let mut row = Row {
                    name: &name,
                    below: "",
                    right: &right,
                    square: None,
                    selected: s.browser.preview.is_on(&e.path),
                    height: PLAIN,
                }
                .show(ui);
                if !e.folder {
                    row = crate::loops::drag_source(ui, &row, &e.path, false);
                }
                if row.clicked() || e.folder && row.double_clicked() {
                    click = Some(e.clone());
                }
                if row.double_clicked() && !e.folder {
                    add = Some(e.clone());
                }
            }
        });
    if let Some(e) = click {
        clicked(s, &e);
    }
    if let Some(e) = add {
        double_clicked(s, &e);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_pane_draws_a_folder_and_a_click_previews_a_sound() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("hit.wav"), b"RIFF").unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(super::super::Tab::Files);
        s.browser.files.dir = Some(dir.path().to_path_buf());
        let mut h = crate::ui_test::Harness::new(300.0, 500.0);
        h.settle(|ui| show(ui, &mut s));
        let path = dir.path().join("hit.wav");
        for y in (100..300).step_by(6) {
            if s.browser.preview.is_on(&path) {
                break;
            }
            h.click(egui::pos2(60.0, y as f32), |ui| show(ui, &mut s));
        }
        assert!(s.browser.preview.is_on(&path));
    }
}
