//! The interface of [`prowave_studio::customize_toolbar`].
pub(crate) use prowave_studio::customize_toolbar::*;

use crate::i18n::tr;
use crate::UiState;

fn file() -> Option<std::path::PathBuf> {
    crate::settings_store::file("toolbar.txt")
}

/// The Toolbar as it was left.
pub(crate) fn load() -> Toolbar {
    file()
        .and_then(|f| crate::settings_store::read(&f, 64 << 10).ok())
        .map_or_else(Toolbar::default, |t| Toolbar::from_text(&t))
}

fn save(bar: &Toolbar) {
    // Tests run menu entries; they must not change the user's settings.
    if cfg!(test) {
        return;
    }
    let Some(f) = file() else { return };
    if let Err(e) = crate::settings_store::write(&f, &bar.to_text()) {
        tracing::warn!("cannot save the toolbar to {}: {e}", f.display());
    }
}

pub(crate) fn window(ctx: &egui::Context, s: &mut UiState) {
    let bar = &mut s.toolbar;
    if !bar.customizing {
        return;
    }
    let mut open = true;
    let mut done = false;
    let mut changed = false;
    egui::Window::new(tr("Customize Toolbar"))
        .id(egui::Id::unique("customize_toolbar"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    for (i, group) in CHOICES.iter().enumerate() {
                        if i > 0 {
                            ui.separator();
                        }
                        for &label in *group {
                            let mut on = bar.has(label);
                            if ui.checkbox(&mut on, tr(label)).changed() {
                                bar.set(label, on);
                                changed = true;
                            }
                        }
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(tr("Restore Defaults")).clicked() {
                    bar.items = DEFAULT.to_vec();
                    changed = true;
                }
                if ui.button(tr("Done")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    done = true;
                }
            });
        });
    if changed {
        save(bar);
    }
    if done || !open {
        bar.customizing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_is_a_menu_entry_and_the_defaults_are_choices() {
        let entries = crate::menus::all_entries();
        let choices: Vec<&str> = CHOICES.iter().copied().flatten().copied().collect();
        for label in &choices {
            assert!(entries.contains(label), "{label} is not a menu entry");
        }
        assert!(DEFAULT.iter().all(|l| choices.contains(l)));
    }

    #[test]
    fn the_choice_is_read_back_in_the_order_of_the_groups() {
        let mut bar = Toolbar::default();
        bar.set("Undo", false);
        bar.set("Save", true);
        let back = Toolbar::from_text(&bar.to_text());
        let got: Vec<Vec<&str>> = back.groups().collect();
        assert_eq!(got[0], vec!["Redo"]);
        assert_eq!(got[2], vec!["Save"]);
        assert_eq!(
            Toolbar::from_text("Nonsense\nUndo\nUndo\n").items,
            vec!["Undo"]
        );
        assert_eq!(Toolbar::from_text("").groups().count(), 0);
    }
}
