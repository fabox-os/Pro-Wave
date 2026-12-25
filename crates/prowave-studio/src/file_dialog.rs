//! The File menu's dialogs without a dialog: what each one asks for, what the program does with
//! the path chosen, and the words of the File prompts. The interface puts the dialog up.
use crate::i18n::{tr, trf};
use crate::model::{Project, TrackKind};
use crate::score_import::ImportCmd;
use crate::session::Session;
use crate::waker::Waker;
use crate::{garageband, import, logicx, logicx_import, midi_file, rex_import, score_import};
use std::path::Path;

/// The audio files File > Import > Audio File offers.
pub const AUDIO_EXTENSIONS: [&str; 12] = [
    "wav", "wave", "aif", "aiff", "aifc", "flac", "mp3", "caf", "ogg", "oga", "m4a", "mp4",
];

/// Why a path is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileAsk {
    /// File > Open….
    Open,
    SaveAs,
    SaveCopy,
    MidiImport,
    MidiExport,
    /// File > Export > Score as MusicXML….
    ScoreExport,
    /// File > Import > a score, a song or a Logic Pro project.
    Import(ImportCmd),
    ImportAudio,
    /// File > Import > Other Projects….
    OtherProjects,
    /// File > Movie > Open Movie…, and a click on the empty Movie track.
    OpenMovie,
}

/// The kind of dialog.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Picker {
    OpenFile,
    OpenFolder,
    SaveFile,
}

/// A file dialog to put up.
#[derive(Clone, PartialEq, Debug)]
pub struct FileDialogSpec {
    pub picker: Picker,
    pub title: Option<String>,
    /// Named groups of extensions, the first chosen at start.
    pub filters: Vec<(String, &'static [&'static str])>,
    /// The name a Save dialog starts with.
    pub file_name: Option<String>,
}

impl FileDialogSpec {
    pub fn new(picker: Picker) -> Self {
        Self {
            picker,
            title: None,
            filters: Vec::new(),
            file_name: None,
        }
    }

    pub fn title(mut self, title: &str) -> Self {
        self.title = Some(title.to_string());
        self
    }

    pub fn filter(mut self, name: &str, extensions: &'static [&'static str]) -> Self {
        self.filters.push((name.to_string(), extensions));
        self
    }

    pub fn name(mut self, name: String) -> Self {
        self.file_name = Some(name);
        self
    }
}

impl FileAsk {
    /// The dialog for `p`.
    pub fn dialog(self, p: &Project) -> FileDialogSpec {
        let of = FileDialogSpec::new;
        let project =
            |picker| of(picker).filter(tr("Pro Wave Project"), &[prowave_project::EXTENSION]);
        match self {
            // Logic Pro bundles open as a new project.
            FileAsk::Open => project(Picker::OpenFile)
                .filter(tr("Logic Pro Project"), &["logicx"])
                .title(tr("Open Project")),
            FileAsk::SaveAs => project(Picker::SaveFile).title(tr("Save As")).name(format!(
                "{}.{}",
                p.name,
                prowave_project::EXTENSION
            )),
            FileAsk::SaveCopy => project(Picker::SaveFile)
                .title(tr("Save A Copy As"))
                .name(format!("{} copy.{}", p.name, prowave_project::EXTENSION)),
            FileAsk::MidiImport => {
                of(Picker::OpenFile).filter(tr("MIDI File"), &midi_file::EXTENSIONS)
            }
            FileAsk::MidiExport => of(Picker::SaveFile)
                .filter(tr("MIDI File"), &["mid"])
                .filter(tr("MIDI 2.0 Clip File"), &["midi2"])
                .name(format!("{}.mid", p.name)),
            FileAsk::ScoreExport => of(Picker::SaveFile)
                .filter("MusicXML", &["musicxml", "xml"])
                .name(format!("{}.musicxml", p.name)),
            FileAsk::Import(ImportCmd::LogicX) => {
                of(Picker::OpenFolder).title(tr("LogicX Project (Preview)…"))
            }
            FileAsk::Import(ImportCmd::MusicXml) => of(Picker::OpenFile)
                .title(tr("MusicXML Score…"))
                .filter(tr("MusicXML"), &["musicxml", "xml", "mxl"]),
            FileAsk::Import(ImportCmd::GuitarPro) => of(Picker::OpenFile)
                .title(tr("Guitar Pro…"))
                .filter(tr("Guitar Pro"), &["gp"]),
            FileAsk::Import(ImportCmd::Hydrogen) => of(Picker::OpenFile)
                .title(tr("Hydrogen Song…"))
                .filter(tr("Hydrogen Song"), &["h2song"]),
            FileAsk::Import(ImportCmd::Rex) => of(Picker::OpenFile)
                .title(tr("REX Loop…"))
                .filter(tr("REX Loop"), &["rx2", "rex"]),
            FileAsk::ImportAudio => {
                of(Picker::OpenFile).filter(tr("Audio File…"), &AUDIO_EXTENSIONS)
            }
            FileAsk::OtherProjects => of(Picker::OpenFolder).title(tr("Other Projects…")),
            FileAsk::OpenMovie => {
                of(Picker::OpenFile).filter(tr("Movie"), &prowave_document::movie::EXTENSIONS)
            }
        }
    }
}

/// The words of a File prompt: its question and what it warns of.
pub fn save_prompt(p: &Project) -> [String; 2] {
    [
        trf(
            "Do you want to save the changes made to the project \"{}\"?",
            &[&p.name],
        ),
        tr("Your changes will be lost if you don't save them.").to_string(),
    ]
}

pub fn revert_prompt(p: &Project) -> [String; 2] {
    [
        trf(
            "Do you want to revert the project \"{}\" to the last saved version?",
            &[&p.name],
        ),
        tr("All changes made since it was saved will be lost.").to_string(),
    ]
}

/// The prompt that offers a recovery copy, of the project `name` as it was at `time`.
pub fn recover_prompt(name: &str, time: &str) -> [String; 2] {
    [
        trf(
            "Recover the project \"{}\" as it was on {}?",
            &[&name, &time],
        ),
        tr("If you discard it, the recovery copy and its recordings are deleted.").to_string(),
    ]
}

impl Session {
    /// Does what `ask` was for with the path the dialog returned. Returns false if it could
    /// not: the status line then says why.
    pub fn file_chosen(&mut self, ask: FileAsk, path: &Path, waker: &Waker) -> bool {
        match ask {
            FileAsk::Open => {
                self.open(path, waker);
                true
            }
            FileAsk::SaveAs => self.save_to(path),
            FileAsk::SaveCopy => self.save_copy_to(path),
            FileAsk::MidiImport => {
                let done = midi_file::import_path(&mut self.project, path);
                self.say_imported(path, done.map(|n| imported(n, path)), false)
            }
            FileAsk::MidiExport => self.export_midi(path),
            FileAsk::ScoreExport => self.export_score(path),
            FileAsk::Import(cmd) => self.import_as(cmd, path, waker),
            FileAsk::ImportAudio => {
                let done = import::import_audio(&mut self.project, path, waker);
                let done = done.map(|()| imported(1, path)).map_err(|e| e.to_string());
                self.say_imported(path, done, true)
            }
            FileAsk::OtherProjects => self.import_band(path, waker),
            FileAsk::OpenMovie => {
                crate::movie_view::picked(&mut self.project, &mut self.ui, path);
                self.project.movie.is_some()
            }
        }
    }

    /// Puts the outcome of an import in the status line; a `recorded` one is one undo step.
    fn say_imported(&mut self, path: &Path, done: Result<String, String>, recorded: bool) -> bool {
        let ok = done.is_ok();
        self.ui.status = Some(match done {
            Ok(status) => {
                if recorded {
                    // The whole import is one undo step.
                    self.history.record(&self.project);
                }
                status
            }
            Err(e) => trf("cannot import {}: {}", &[&path.display(), &e]),
        });
        ok
    }

    /// File > Export > Selection as MIDI File…: the selected region, or all the MIDI.
    fn export_midi(&mut self, path: &Path) -> bool {
        let p = &self.project;
        let only = self.ui.tracks.selected.filter(|(t, r)| {
            p.tracks
                .get(*t)
                .is_some_and(|tr| tr.kind != TrackKind::Audio && *r < tr.regions.len())
        });
        let done = midi_file::export_path(p, only, path);
        let ok = done.is_ok();
        self.ui.status = Some(match done {
            Ok(()) => trf("saved {}", &[&path.display()]),
            Err(e) => trf("cannot write {}: {}", &[&path.display(), &e]),
        });
        ok
    }

    /// File > Export > Score as MusicXML…: every track's notes.
    fn export_score(&mut self, path: &Path) -> bool {
        let done = prowave_document::score_export::export(&self.project, path);
        let ok = done.is_ok();
        self.ui.status = Some(match done {
            Ok(notes) => trf("exported {} notes to {}", &[&notes, &path.display()]),
            Err(e) => e,
        });
        ok
    }

    /// The File > Import entries of one format each.
    fn import_as(&mut self, cmd: ImportCmd, path: &Path, waker: &Waker) -> bool {
        let p = &mut self.project;
        let tracks = |n| imported(n, path);
        let done = match cmd {
            ImportCmd::MusicXml => score_import::import_musicxml(p, path).map(tracks),
            ImportCmd::GuitarPro => score_import::import_guitarpro(p, path).map(tracks),
            ImportCmd::Hydrogen => score_import::import_hydrogen(p, path).map(tracks),
            ImportCmd::Rex => rex_import::import(p, path, waker),
            ImportCmd::LogicX => logicx_import::preview(p, path),
        };
        self.say_imported(path, done, true)
    }

    /// File > Import > Other Projects…: a Logic Pro `.logicx` project adds its tracks, with
    /// their plug-ins and regions (see `logicx`); otherwise the audio files of a GarageBand
    /// bundle become tracks (see `garageband`; the arrangement inside is not read yet).
    fn import_band(&mut self, path: &Path, waker: &Waker) -> bool {
        if logicx::is_bundle(path) {
            return match logicx::import_into(&mut self.project, path, waker) {
                Ok(report) => {
                    self.ui.status = Some(imported(report.tracks, path));
                    self.history.record(&self.project);
                    self.ui.logicx_report = Some(report);
                    true
                }
                Err(e) => {
                    self.ui.status = Some(e);
                    false
                }
            };
        }
        match garageband::import(&mut self.project, path, waker) {
            Ok(n) => {
                self.ui.status = Some(imported(n, path));
                self.history.record(&self.project);
                true
            }
            Err(e) => {
                self.ui.status = Some(e);
                false
            }
        }
    }
}

fn imported(tracks: usize, path: &Path) -> String {
    trf("imported {} tracks from {}", &[&tracks, &path.display()])
}
