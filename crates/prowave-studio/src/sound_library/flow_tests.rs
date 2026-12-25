use super::*;
use crate::model::Project;
use crate::ViewState;

#[test]
fn installed_kits_and_templates_are_listed_and_removed_after_asking() {
    let dir = tempfile::tempdir().unwrap();
    let (kits, templates) = (dir.path().join("kits"), dir.path().join("templates"));
    std::fs::create_dir_all(kits.join("TR-808")).unwrap();
    std::fs::write(kits.join("TR-808/kick.wav"), vec![0u8; 1000]).unwrap();
    std::fs::create_dir_all(&templates).unwrap();
    std::fs::write(templates.join("Band.prowave"), b"x").unwrap();
    let (mut p, mut s) = (Project::demo(), ViewState::new());
    s.file_menu.library.dirs = Some([kits.clone(), templates.clone()]);

    crate::menus::apply("Open in Sound Library Manager", &mut p, &mut s);
    let w = s.file_menu.library.window.as_ref().unwrap();
    assert_eq!(w.groups[0].items[0].bytes, 1000);
    assert_eq!(name_of(&w.groups[1].items[0].path), "Band");

    s.file_menu.library.window.as_mut().unwrap().removing = Some((0, 0));
    answer_removal(&mut s, false);
    assert!(kits.join("TR-808").exists());
    s.file_menu.library.window.as_mut().unwrap().removing = Some((0, 0));
    answer_removal(&mut s, true);
    assert!(!kits.join("TR-808").exists());
    assert!(templates.join("Band.prowave").exists());
}
