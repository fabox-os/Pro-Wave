//! The interface of [`prowave_studio::sound_library`].
pub(crate) use prowave_studio::sound_library::*;

use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::prompts::{self, Reply};
use crate::UiState;
use std::path::Path;

const TITLES: [&str; 2] = ["Drum Kits", "Project Templates"];

fn title(group: usize) -> &'static str {
    match group {
        0 => tr("Drum Kits"),
        _ => tr("Project Templates"),
    }
}

/// Removes `item`, if it is directly inside `dir`.
fn remove(dir: &Path, item: &Path) -> std::io::Result<()> {
    let same = |a: &Path, b: &Path| Ok::<_, std::io::Error>(a.canonicalize()? == b.canonicalize()?);
    let parent = item.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    if !same(parent, dir)? {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    if item.symlink_metadata()?.is_dir() {
        std::fs::remove_dir_all(item)
    } else {
        std::fs::remove_file(item)
    }
}

/// Unpacks a Hydrogen kit archive into the kits folder.
fn install(s: &mut UiState) {
    let Some(archive) = rfd::FileDialog::new()
        .set_title(tr("Install Drum Kit"))
        .add_filter(tr("Hydrogen Drum Kit"), &["h2drumkit"])
        .pick_file()
    else {
        return;
    };
    let into = s
        .file_menu
        .library
        .window
        .as_ref()
        .and_then(|w| w.groups[0].dir.clone());
    let done = match into {
        Some(into) => crate::hydrogen_archive::unpack(&archive, &into).map(|_| ()),
        None => Err(tr("No settings folder to keep drum kits in.").to_string()),
    };
    if let Err(e) = done {
        s.status = Some(e);
    }
    s.file_menu.library.window = Some(read(s));
}

fn name_of(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Applies the answer to "remove this?".
fn answer(s: &mut UiState, reply: Reply) {
    let Some(w) = s.file_menu.library.window.as_mut() else {
        return;
    };
    let Some((group, item)) = w.removing.take() else {
        return;
    };
    if reply == Reply::Cancel {
        return;
    }
    let target = w.groups.get(group).and_then(|g| {
        let item = g.items.get(item)?;
        Some((g.dir.clone()?, item.path.clone()))
    });
    let Some((dir, path)) = target else {
        return;
    };
    s.status = Some(match remove(&dir, &path) {
        Ok(()) => trf("removed {}", &[&name_of(&path)]),
        Err(e) => trf("could not delete: {}", &[&e]),
    });
    s.file_menu.library.window = Some(read(s));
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
                        egui::Grid::new(("library", TITLES[g]))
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
            answer(s, reply);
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
        answer(&mut s, Reply::Cancel);
        assert!(kits.join("TR-808").exists());
        s.file_menu.library.window.as_mut().unwrap().removing = Some((0, 0));
        answer(&mut s, Reply::Ok);
        assert!(!kits.join("TR-808").exists());
        assert!(templates.join("Band.prowave").exists());
    }

    #[test]
    fn nothing_outside_the_folder_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let kits = dir.path().join("kits");
        std::fs::create_dir_all(&kits).unwrap();
        let outside = dir.path().join("keep.txt");
        std::fs::write(&outside, b"x").unwrap();
        assert!(remove(&kits, &outside).is_err());
        assert!(remove(&kits, &kits.join("../keep.txt")).is_err());
        assert!(outside.exists());
    }
}
