//! File > Import and Export: the entries that ask for a file. A browser has no file dialog that
//! answers at once, so there the chosen file arrives later and is imported like a dropped one
//! (see `web`).
use crate::egui_edge::ContextWaker;
use crate::file_commands::pick;
use crate::{midi_file, score_import, App};
use prowave_studio::file_dialog::FileAsk;

impl App {
    /// Asks for the path `ask` is about and does it.
    pub(crate) fn ask_file(&mut self, ask: FileAsk, ctx: &egui::Context) {
        if let Some(path) = pick(ask, &self.session.project) {
            self.session.file_chosen(ask, &path, &ctx.waker());
        }
    }

    /// File > Import > MIDI File… and File > Export > Selection as MIDI File…
    pub(crate) fn run_midi_cmd(&mut self, cmd: midi_file::MidiCmd, ctx: &egui::Context) {
        let ask = match cmd {
            midi_file::MidiCmd::Import => {
                #[cfg(target_arch = "wasm32")]
                {
                    crate::web::pick(&midi_file::EXTENSIONS);
                    return;
                }
                FileAsk::MidiImport
            }
            midi_file::MidiCmd::Export => FileAsk::MidiExport,
        };
        self.ask_file(ask, ctx);
    }

    /// File > Import entries handled by the format-specific readers.
    pub(crate) fn run_import_cmd(&mut self, cmd: score_import::ImportCmd, ctx: &egui::Context) {
        // A LogicX project is a folder, which the browser's file picker does not give.
        #[cfg(target_arch = "wasm32")]
        if let Some(extensions) = {
            use score_import::ImportCmd;
            match cmd {
                ImportCmd::LogicX => None,
                ImportCmd::MusicXml => Some(&["musicxml", "xml", "mxl"][..]),
                ImportCmd::GuitarPro => Some(&["gp"][..]),
                ImportCmd::Hydrogen => Some(&["h2song"][..]),
                ImportCmd::Rex => Some(&["rx2", "rex"][..]),
            }
        } {
            crate::web::pick(extensions);
            return;
        }
        self.ask_file(FileAsk::Import(cmd), ctx);
    }

    /// File > Import > Audio File…: the same import as dropping a file on the window.
    pub(crate) fn import_audio_file(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        if crate::web::pick(&prowave_studio::file_dialog::AUDIO_EXTENSIONS) {
            return;
        }
        self.ask_file(FileAsk::ImportAudio, ctx);
    }
}
