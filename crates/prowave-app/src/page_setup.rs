//! File > Page Setup…: the paper, orientation and margins File > Print lays the project out on.
//! They are saved with the project.
use crate::i18n::tr;
use crate::menu_features::Feature;
use crate::model::Project;
use crate::UiState;
use prowave_project::PageSetupDoc;

const LABELS: &[&str] = &["Page Setup…"];

/// The margins a page can have, in millimetres.
const MARGINS: std::ops::RangeInclusive<f32> = 0.0..=50.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Paper {
    #[default]
    A4,
    Letter,
    Legal,
    A3,
}

impl Paper {
    const ALL: [Paper; 4] = [Paper::A4, Paper::Letter, Paper::Legal, Paper::A3];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Paper::A4 => "A4",
            Paper::Letter => "US Letter",
            Paper::Legal => "US Legal",
            Paper::A3 => "A3",
        }
    }

    /// Width and height of the upright sheet, in points (1/72 inch).
    fn points(self) -> (f32, f32) {
        match self {
            Paper::A4 => (595.28, 841.89),
            Paper::Letter => (612.0, 792.0),
            Paper::Legal => (612.0, 1008.0),
            Paper::A3 => (841.89, 1190.55),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PageSetup {
    pub paper: Paper,
    pub landscape: bool,
    pub margin_mm: f32,
}

impl Default for PageSetup {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            landscape: true,
            margin_mm: 12.0,
        }
    }
}

impl PageSetup {
    /// Width, height and margin of a page, in points.
    pub(crate) fn page(&self) -> (f32, f32, f32) {
        let (w, h) = self.paper.points();
        let (w, h) = if self.landscape { (h, w) } else { (w, h) };
        (w, h, self.margin_mm * 72.0 / 25.4)
    }

    /// What the project file keeps (nothing for the default).
    pub(crate) fn to_doc(self) -> Option<PageSetupDoc> {
        (self != Self::default()).then(|| PageSetupDoc {
            paper: self.paper.name().to_string(),
            landscape: self.landscape,
            margin_mm: self.margin_mm,
        })
    }

    /// Reads it back; a file is untrusted, so unknown paper and wild margins give the defaults.
    pub(crate) fn from_doc(doc: Option<&PageSetupDoc>) -> Self {
        let Some(doc) = doc else {
            return Self::default();
        };
        Self {
            paper: Paper::ALL
                .into_iter()
                .find(|p| p.name() == doc.paper)
                .unwrap_or_default(),
            landscape: doc.landscape,
            margin_mm: if MARGINS.contains(&doc.margin_mm) {
                doc.margin_mm
            } else {
                Self::default().margin_mm
            },
        }
    }
}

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

fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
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
    show,
    ..Feature::NONE
};

#[cfg(test)]
mod tests {
    use super::*;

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
        let (back, _) = crate::project_io::from_doc_by(
            &doc,
            &|_| Default::default(),
            &egui::Context::default(),
        );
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
