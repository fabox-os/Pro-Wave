//! File > Page Setup…: the paper, orientation and margins File > Print lays the project out on.
//! They are saved with the project.
use crate::i18n::tr;
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::UiState;
pub(crate) use prowave_document::page_setup::*;

const LABELS: &[&str] = &["Page Setup…"];

#[derive(Default)]
pub(crate) struct State {
    dialog: Option<PageSetup>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.dialog.is_some()
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(mut setup) = s.file_menu.page.dialog else {
        return;
    };
    let (mut ok, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("page-setup")).show(ctx, |ui| {
        ui.set_width(340.0);
        ui.heading(tr("Page Setup"));
        ui.add_space(6.0);
        egui::Grid::new("page-setup-grid")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label(tr("Paper Size"));
                egui::ComboBox::from_id_salt("paper")
                    .selected_text(setup.paper.name())
                    .show_ui(ui, |ui| {
                        for paper in Paper::ALL {
                            ui.selectable_value(&mut setup.paper, paper, paper.name());
                        }
                    });
                ui.end_row();
                ui.label(tr("Orientation"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut setup.landscape, false, tr("Portrait"));
                    ui.radio_value(&mut setup.landscape, true, tr("Landscape"));
                });
                ui.end_row();
                ui.label(tr("Margins"));
                ui.add(egui::Slider::new(&mut setup.margin_mm, MARGINS).suffix(" mm"));
                ui.end_row();
            });
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ok = ui.button(tr("OK")).clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.page.dialog = Some(setup);
    if cancel || modal.should_close() {
        s.file_menu.page.dialog = None;
    } else if ok {
        s.file_menu.page.dialog = None;
        p.page = setup;
    }
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, p, s| s.file_menu.page.dialog = Some(p.page),
    window: Some(WindowId::PageSetup),
    ..Feature::NONE
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::waker::Waker;
    use prowave_project::PageSetupDoc;

    #[test]
    fn the_setup_is_saved_with_the_project() {
        let (mut p, mut s) = (Project::demo(), UiState::new());
        crate::menus::apply("Page Setup…", &mut p, &mut s);
        assert!(s.file_menu.page.is_open());
        let mut h = crate::ui_test::Harness::new(800.0, 600.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));

        assert_eq!(crate::project_io::to_doc(&p).0.page_setup, None);
        p.page = PageSetup {
            paper: Paper::Letter,
            landscape: false,
            margin_mm: 20.0,
        };
        let (doc, _) = crate::project_io::to_doc(&p);
        let (back, _) =
            crate::project_io::from_doc_by(&doc, &|_| Default::default(), &Waker::default());
        assert_eq!(back.page, p.page);
        let (w, h, _) = back.page.page();
        assert!(w < h);
    }

    #[test]
    fn wild_values_in_a_file_give_the_defaults() {
        let doc = PageSetupDoc {
            paper: "Napkin".into(),
            landscape: true,
            margin_mm: f32::NAN,
        };
        assert_eq!(PageSetup::from_doc(Some(&doc)), PageSetup::default());
    }
}
