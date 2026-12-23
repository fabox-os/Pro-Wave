//! File > Import and Export > Selection as MIDI File: the entries that ask for a file. A
//! browser has no file dialog that answers at once, so there the chosen file arrives later and
//! is imported like a dropped one (see `web`).
use crate::egui_edge::ContextWaker;
use crate::{garageband, i18n, import, logicx, logicx_import, midi_file, model, rex_import};
use crate::{score_import, App};

/// The audio files File > Import > Audio File offers.
const AUDIO: [&str; 12] = [
    "wav", "wave", "aif", "aiff", "aifc", "flac", "mp3", "caf", "ogg", "oga", "m4a", "mp4",
];

impl App {
    /// File > Import > MIDI File… and File > Export > Selection as MIDI File…
    pub(crate) fn run_midi_cmd(&mut self, cmd: midi_file::MidiCmd) {
        #[cfg(target_arch = "wasm32")]
        if matches!(cmd, midi_file::MidiCmd::Import) {
            crate::web::pick(&midi_file::EXTENSIONS);
            return;
        }
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        match cmd {
            midi_file::MidiCmd::Import => {
                let picked = rfd::FileDialog::new()
                    .add_filter(i18n::tr("MIDI File"), &midi_file::EXTENSIONS)
                    .pick_file();
                if let Some(path) = picked {
                    s.status = Some(match midi_file::import_path(p, &path) {
                        Ok(n) => i18n::trf("imported {} tracks from {}", &[&n, &path.display()]),
                        Err(e) => i18n::trf("cannot import {}: {}", &[&path.display(), &e]),
                    });
                }
            }
            midi_file::MidiCmd::Export => {
                // The selected region, or all the MIDI of the project.
                let only = s.tracks.selected.filter(|(t, r)| {
                    p.tracks.get(*t).is_some_and(|tr| {
                        tr.kind != model::TrackKind::Audio && *r < tr.regions.len()
                    })
                });
                let picked = rfd::FileDialog::new()
                    .add_filter(i18n::tr("MIDI File"), &["mid"])
                    .add_filter(i18n::tr("MIDI 2.0 Clip File"), &["midi2"])
                    .set_file_name(format!("{}.mid", p.name))
                    .save_file();
                if let Some(path) = picked {
                    s.status = Some(match midi_file::export_path(p, only, &path) {
                        Ok(()) => i18n::trf("saved {}", &[&path.display()]),
                        Err(e) => i18n::trf("cannot write {}: {}", &[&path.display(), &e]),
                    });
                }
            }
        }
    }

    /// File > Import entries handled by the format-specific readers.
    pub(crate) fn run_import_cmd(&mut self, cmd: score_import::ImportCmd, ctx: &egui::Context) {
        use score_import::ImportCmd;
        // A LogicX project is a folder, which the browser's file picker does not give.
        #[cfg(target_arch = "wasm32")]
        if let Some(extensions) = match cmd {
            ImportCmd::LogicX => None,
            ImportCmd::MusicXml => Some(&["musicxml", "xml", "mxl"][..]),
            ImportCmd::GuitarPro => Some(&["gp"][..]),
            ImportCmd::Hydrogen => Some(&["h2song"][..]),
            ImportCmd::Rex => Some(&["rx2", "rex"][..]),
        } {
            crate::web::pick(extensions);
            return;
        }
        let path = match cmd {
            ImportCmd::LogicX => rfd::FileDialog::new()
                .set_title(i18n::tr("LogicX Project (Preview)…"))
                .pick_folder(),
            ImportCmd::MusicXml => rfd::FileDialog::new()
                .set_title(i18n::tr("MusicXML Score…"))
                .add_filter(i18n::tr("MusicXML"), &["musicxml", "xml", "mxl"])
                .pick_file(),
            ImportCmd::GuitarPro => rfd::FileDialog::new()
                .set_title(i18n::tr("Guitar Pro…"))
                .add_filter(i18n::tr("Guitar Pro"), &["gp"])
                .pick_file(),
            ImportCmd::Hydrogen => rfd::FileDialog::new()
                .set_title(i18n::tr("Hydrogen Song…"))
                .add_filter(i18n::tr("Hydrogen Song"), &["h2song"])
                .pick_file(),
            ImportCmd::Rex => rfd::FileDialog::new()
                .set_title(i18n::tr("REX Loop…"))
                .add_filter(i18n::tr("REX Loop"), &["rx2", "rex"])
                .pick_file(),
        };
        let Some(path) = path else {
            return;
        };
        let result = match cmd {
            ImportCmd::MusicXml => score_import::import_musicxml(&mut self.session.project, &path)
                .map(|n| i18n::trf("imported {} tracks from {}", &[&n, &path.display()])),
            ImportCmd::GuitarPro => {
                score_import::import_guitarpro(&mut self.session.project, &path)
                    .map(|n| i18n::trf("imported {} tracks from {}", &[&n, &path.display()]))
            }
            ImportCmd::Hydrogen => score_import::import_hydrogen(&mut self.session.project, &path)
                .map(|n| i18n::trf("imported {} tracks from {}", &[&n, &path.display()])),
            ImportCmd::Rex => rex_import::import(&mut self.session.project, &path, &ctx.waker()),
            ImportCmd::LogicX => logicx_import::preview(&mut self.session.project, &path),
        };
        self.session.ui.status = Some(match result {
            Ok(status) => {
                self.session.history.record(&self.session.project);
                status
            }
            Err(e) => i18n::trf("cannot import {}: {}", &[&path.display(), &e]),
        });
    }

    /// File > Import > Audio File…: the same import as dropping a file on the window.
    pub(crate) fn import_audio_file(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        if crate::web::pick(&AUDIO) {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter(i18n::tr("Audio File…"), &AUDIO)
            .pick_file()
        else {
            return;
        };
        match import::import_audio(&mut self.session.project, &path, &ctx.waker()) {
            Ok(()) => {
                // The whole import is one undo step.
                self.session.history.record(&self.session.project);
                self.session.ui.status = Some(i18n::trf(
                    "imported {} tracks from {}",
                    &[&1, &path.display()],
                ));
            }
            Err(e) => {
                self.session.ui.status =
                    Some(i18n::trf("cannot import {}: {}", &[&path.display(), &e]))
            }
        }
    }

    /// File > Import > Other Projects…: a Logic Pro `.logicx` project adds its tracks, with their
    /// plug-ins and regions (see `logicx`); otherwise the audio files of a GarageBand bundle
    /// become tracks (see `garageband`; the arrangement inside the project is not read yet).
    pub(crate) fn import_band(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(i18n::tr("Other Projects…"))
            .pick_folder()
        else {
            return;
        };
        if logicx::is_bundle(&path) {
            match logicx::import_into(&mut self.session.project, &path, &ctx.waker()) {
                Ok(report) => {
                    self.session.ui.status = Some(i18n::trf(
                        "imported {} tracks from {}",
                        &[&report.tracks, &path.display()],
                    ));
                    // The whole import is one undo step.
                    self.session.history.record(&self.session.project);
                    self.session.ui.logicx_report = Some(report);
                }
                Err(e) => self.session.ui.status = Some(e),
            }
            return;
        }
        match garageband::import(&mut self.session.project, &path, &ctx.waker()) {
            Ok(n) => {
                self.session.ui.status = Some(i18n::trf(
                    "imported {} tracks from {}",
                    &[&n, &path.display()],
                ));
                // The whole import is one undo step.
                self.session.history.record(&self.session.project);
            }
            Err(e) => self.session.ui.status = Some(e),
        }
    }
}
