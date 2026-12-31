//! DAWproject audio/MIDI interchange: reuse the native ProjectDoc reader/writer.
use crate::i18n::{tr, trf};
use crate::{project_io, App};
use std::path::Path;

pub(crate) fn is_project(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dawproject"))
}

pub(crate) struct Report {
    summary: String,
    warnings: Vec<String>,
}

impl App {
    pub(crate) fn open_dawproject(&mut self, path: &Path, ctx: &egui::Context) {
        let media_dir = project_io::media_dir_for(path);
        match prowave_project::dawproject::read_with_media(path, &media_dir) {
            Ok(imported) => {
                let (p, missing) = project_io::from_doc(&imported.doc, &media_dir, ctx);
                let mut warnings = imported.warnings;
                warnings.extend(missing);
                let tracks = p.tracks.len();
                let summary = trf("imported {} tracks from {}", &[&tracks, &path.display()]);
                self.replace(p, None);
                self.ui.status = Some(summary.clone());
                self.ui.dawproject_report = Some(Report { summary, warnings });
            }
            Err(error) => {
                self.ui.status = Some(trf("cannot open {}: {}", &[&path.display(), &error]))
            }
        }
    }

    pub(crate) fn export_dawproject(&mut self) {
        let name = self.project.name.replace(
            ['/', char::from(92), ':', '*', '?', '"', '<', '>', '|'],
            "_",
        );
        self.request_picker(
            crate::file_picker::Action::ExportDawproject,
            crate::file_picker::Mode::Save,
            rfd::AsyncFileDialog::new()
                .set_title(tr("DAWproject (Audio/MIDI)…"))
                .set_file_name(format!("{name}.dawproject"))
                .add_filter("DAWproject", &["dawproject"]),
        );
    }

    pub(crate) fn export_dawproject_to(&mut self, mut path: std::path::PathBuf) {
        if !is_project(&path) {
            path.set_extension("dawproject");
        }
        let (doc, media) = project_io::to_doc(&self.project);
        match prowave_project::dawproject::write_with_media(&path, &doc, &media) {
            Ok(warnings) => {
                let summary = trf("saved {}", &[&path.display()]);
                self.ui.status = Some(summary.clone());
                self.ui.dawproject_report = Some(Report { summary, warnings });
            }
            Err(error) => {
                self.ui.status = Some(trf("cannot write {}: {}", &[&path.display(), &error]))
            }
        }
    }
}

pub(crate) fn show_report(ctx: &egui::Context, report: &mut Option<Report>) {
    let Some(shown) = report.as_ref() else {
        return;
    };
    let mut open = true;
    let mut close = false;
    egui::Window::new("DAWproject")
        .id(egui::Id::unique("dawproject_report"))
        .open(&mut open)
        .default_width(430.0)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(&shown.summary);
            ui.label(tr(
                "DAWproject supports audio and MIDI interchange. Review omitted content.",
            ));
            if !shown.warnings.is_empty() {
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(280.0)
                    .show(ui, |ui| {
                        for warning in &shown.warnings {
                            ui.label(warning);
                        }
                    });
            }
            if ui.button(tr("OK")).clicked() {
                close = true;
            }
        });
    if close || !open {
        *report = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dawproject_audio_menu_roundtrip_edit_and_native_save() {
        let d = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let wav = d.path().join("sample.wav");
        crate::project_io::tests::write_wav(&wav);
        let mut app = crate::file_commands::tests::app();
        app.replace(crate::Project::empty(), None);
        crate::import::import_audio(&mut app.project, &wav, &ctx).unwrap();
        let index = app.project.tracks.len() - 1;
        let original = app.project.tracks[index].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .file
            .read_stereo()
            .unwrap();
        let path = d.path().join("audio.dawproject");
        app.export_dawproject_to(path.clone());
        assert!(path.is_file());
        app.open_dawproject(&path, &ctx);
        assert!(app.path.is_none());
        let r = &mut app.project.tracks[index].regions[0];
        let file = &r.audio.as_ref().unwrap().file;
        assert_ne!(file.path, wav);
        assert_eq!(file.read_stereo().unwrap(), original);
        r.start_bar = 2.0;
        r.params.gain_db = -3.0;
        let native = d.path().join("edited.prowave");
        assert!(app.save_to(&native));
        app.open(&native, &ctx);
        let r = &app.project.tracks[index].regions[0];
        assert_eq!(r.start_bar, 2.0);
        assert_eq!(r.params.gain_db, -3.0);
        assert_eq!(
            r.audio.as_ref().unwrap().file.read_stereo().unwrap(),
            original
        );
        assert!(wav.is_file());
    }

    #[test]
    fn extension_matching_does_not_confuse_native_projects() {
        assert!(is_project(Path::new("Song.DAWPROJECT")));
        assert!(!is_project(Path::new("Song.prowave")));
        assert!(!is_project(Path::new("Song.dawproject.zip")));
    }
}
