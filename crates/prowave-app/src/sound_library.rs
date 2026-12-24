//! The interface of [`prowave_studio::sound_library`].
pub(crate) use prowave_studio::sound_library::*;

use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::prompts::{self, Reply};
use crate::UiState;

const IDS: [&str; 2] = ["Drum Kits", "Project Templates"];

/// Unpacks a Hydrogen kit archive into the kits folder.
fn install(s: &mut UiState) {
    let Some(archive) = rfd::FileDialog::new()
        .set_title(tr("Install Drum Kit"))
        .add_filter(tr("Hydrogen Drum Kit"), &["h2drumkit"])
        .pick_file()
    else {
        return;
    };
    let done = match kits_folder(s) {
        Some(into) => crate::hydrogen_archive::unpack(&archive, &into).map(|_| ()),
        None => Err(tr("No settings folder to keep drum kits in.").to_string()),
    };
    installed(s, done);
}

pub(crate) fn show(ctx: &egui::Context, _: &mut Project, s: &mut UiState) {
    let Some(w) = s.file_menu.library.window.as_mut() else {
        return;
    };
    let mut open = true;
    let (mut install_kit, mut rescan, mut reveal) = (false, false, None);
    let mut removing = None;
    egui::Window::new(tr("Sound Library Manager"))
        .id(egui::Id::unique("sound-library"))
        .open(&mut open)
        .collapsible(false)
        .default_width(440.0)
        .default_pos([440.0, 110.0])
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    for (g, group) in w.groups.iter().enumerate() {
                        ui.strong(title(g));
                        if group.items.is_empty() {
                            ui.weak(tr("Nothing installed."));
                        }
                        egui::Grid::new(("library", IDS[g]))
                            .num_columns(4)
                            .striped(true)
                            .show(ui, |ui| {
                                for (i, item) in group.items.iter().enumerate() {
                                    ui.label(name_of(&item.path));
                                    let mb = item.bytes as f64 / f64::from(1 << 20);
                                    ui.weak(format!("{mb:.1} MB"));
                                    if ui.button(tr("Show in File Manager")).clicked() {
                                        reveal = Some(item.path.clone());
                                    }
                                    if ui.button(tr("Delete…")).clicked() {
                                        removing = Some((g, i));
                                    }
                                    ui.end_row();
                                }
                            });
                        ui.add_space(8.0);
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                install_kit = ui.button(tr("Install Drum Kit…")).clicked();
                rescan = ui.button(tr("Rescan")).clicked();
            });
        });
    if removing.is_some() {
        w.removing = removing;
    }
    let question = w.removing.and_then(|(g, i)| {
        let item = w.groups.get(g)?.items.get(i)?;
        Some(trf("Delete \"{}\"?", &[&name_of(&item.path)]))
    });
    if !open {
        s.file_menu.library.window = None;
        return;
    }
    if let Some(path) = reveal {
        if let Err(e) = crate::file_commands::reveal(&path) {
            s.status = Some(e.to_string());
        }
    }
    if let Some(question) = question {
        let detail = tr("Projects that use it will no longer find its sounds.");
        if let Some(reply) = prompts::confirm(ctx, "library", &question, detail, tr("Delete")) {
            answer_removal(s, reply == Reply::Ok);
        }
    }
    if install_kit {
        install(s);
    } else if rescan {
        s.file_menu.library.window = Some(read(s));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn installed_kits_and_templates_are_listed_and_removed_after_asking() {
        let dir = tempfile::tempdir().unwrap();
        let (kits, templates) = (dir.path().join("kits"), dir.path().join("templates"));
        std::fs::create_dir_all(kits.join("TR-808")).unwrap();
        std::fs::write(kits.join("TR-808/kick.wav"), vec![0u8; 1000]).unwrap();
        std::fs::create_dir_all(&templates).unwrap();
        std::fs::write(templates.join("Band.prowave"), b"x").unwrap();
        let (mut p, mut s) = (Project::demo(), UiState::new());
        s.file_menu.library.dirs = Some([kits.clone(), templates.clone()]);

        crate::menus::apply("Open in Sound Library Manager", &mut p, &mut s);
        let w = s.file_menu.library.window.as_ref().unwrap();
        assert_eq!(w.groups[0].items[0].bytes, 1000);
        assert_eq!(name_of(&w.groups[1].items[0].path), "Band");
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));

        s.file_menu.library.window.as_mut().unwrap().removing = Some((0, 0));
        answer_removal(&mut s, false);
        assert!(kits.join("TR-808").exists());
        s.file_menu.library.window.as_mut().unwrap().removing = Some((0, 0));
        answer_removal(&mut s, true);
        assert!(!kits.join("TR-808").exists());
        assert!(templates.join("Band.prowave").exists());
    }
}
