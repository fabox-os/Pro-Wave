use super::*;
use crate::model::Project;
use crate::waker::Waker;
use crate::ViewState;
use prowave_project::PageSetupDoc;

#[test]
fn wild_values_in_a_file_give_the_defaults() {
    let doc = PageSetupDoc {
        paper: "Napkin".into(),
        landscape: true,
        margin_mm: f32::NAN,
    };
    assert_eq!(PageSetup::from_doc(Some(&doc)), PageSetup::default());
}

#[test]
fn the_setup_is_saved_with_the_project() {
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    crate::menus::apply("Page Setup…", &mut p, &mut s);
    assert!(s.file_menu.page.is_open());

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
