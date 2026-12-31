//! The small panes behind control bar buttons: the Toolbar, the Note Pad and Quick Help.
use crate::i18n::{tr, trf};
use crate::model::Project;
use std::io::{Seek, Write};
use std::path::Path;

/// Width of the Note Pad.
pub const NOTES_WIDTH: f32 = 260.0;
/// Height of the Toolbar row.
pub const TOOLBAR_HEIGHT: f32 = 30.0;

/// The longest note a project keeps, in characters.
pub const MAX_NOTES: usize = 100_000;

/// What the Toolbar offers: menu entries, so each is greyed out when the menu's is.
const TOOLBAR: &[&str] = &[
    "Undo",
    "Redo",
    "-",
    "New",
    "Create Marker",
    "Capture Recording",
    "-",
    "Zoom In",
    "Zoom Out",
    "Zoom to Fit",
];

/// The Toolbar under the control bar (Logic: View > Show Toolbar).
pub fn toolbar(ui: &mut egui::Ui, p: &mut Project, s: &mut crate::UiState) {
    ui.horizontal_centered(|ui| {
        ui.add_space(8.0);
        for label in TOOLBAR {
            if *label == "-" {
                ui.separator();
                continue;
            }
            let on = crate::menus::enabled(label, p, s);
            if ui.add_enabled(on, egui::Button::new(tr(label))).clicked() {
                crate::menus::apply(label, p, s);
            }
        }
    });
}

/// The Note Pad: free text saved with the project (Logic: Project Notes).
pub fn note_pad(ui: &mut egui::Ui, p: &mut Project) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.strong(tr("Notes"));
    });
    let mut format = None;
    ui.menu_button(tr("Export Project Notes…"), |ui| {
        if ui.button("Markdown (.md)").clicked() {
            format = Some(NoteFormat::Markdown);
            ui.close();
        }
        if ui.button("OpenDocument (.odt)").clicked() {
            format = Some(NoteFormat::OpenDocument);
            ui.close();
        }
    });
    let status = egui::Id::unique(("project_notes_export", &p.name));
    if let Some(format) = format {
        let extension = format.extension();
        let name = p.name.replace(
            ['/', char::from(92), ':', '*', '?', '"', '<', '>', '|'],
            "_",
        );
        if let Some(path) = rfd::FileDialog::new()
            .set_title(tr("Export Project Notes…"))
            .set_file_name(format!("ProWave - {name}.{extension}"))
            .add_filter(format.label(), &[extension])
            .save_file()
        {
            let path = if path.extension().is_none() {
                path.with_extension(extension)
            } else {
                path
            };
            let result = match export_notes(&path, &p.name, &p.notes, format) {
                Ok(()) => tr("Project notes exported").to_string(),
                Err(error) => trf("Could not export project notes: {}", &[&error]),
            };
            ui.ctx().data_mut(|d| d.insert_temp(status, result));
        }
    }
    if let Some(status) = ui.ctx().data(|d| d.get_temp::<String>(status)) {
        ui.small(status);
    }
    ui.add_space(4.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_sized(
            ui.available_size(),
            egui::TextEdit::multiline(&mut p.notes).char_limit(MAX_NOTES),
        );
    });
}

/// Export the user's existing project notes; no project data is modified.
#[derive(Clone, Copy)]
enum NoteFormat {
    Markdown,
    OpenDocument,
}

impl NoteFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::OpenDocument => "odt",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Markdown => "Markdown",
            Self::OpenDocument => "OpenDocument",
        }
    }
}

fn export_notes(path: &Path, name: &str, notes: &str, format: NoteFormat) -> Result<(), String> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let result = match format {
        NoteFormat::Markdown => file.write_all(notes.as_bytes()).map_err(|e| e.to_string()),
        NoteFormat::OpenDocument => write_odt(&mut file, name, notes),
    };
    drop(file);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}

fn xml_text(text: &str, odf_spaces: bool) -> Result<String, String> {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            ' ' if odf_spaces => out.push_str("<text:s/>"),
            '\t' if odf_spaces => out.push_str("<text:tab/>"),
            c if matches!(c, '\t' | '\r' | '\n')
                || (c >= '\u{20}' && c != '\u{fffe}' && c != '\u{ffff}') =>
            {
                out.push(c)
            }
            _ => return Err("The notes contain a character not supported by XML".into()),
        }
    }
    Ok(out)
}

fn write_odt(writer: impl Write + Seek, name: &str, notes: &str) -> Result<(), String> {
    // ODF 1.3 package rules: https://docs.oasis-open.org/office/OpenDocument/v1.3/OpenDocument-v1.3-part2-packages.html
    const MIME: &str = "application/vnd.oasis.opendocument.text";
    const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:version="1.3" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/></manifest:manifest>"#;
    let mut content = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3"><office:body><office:text>"#,
    );
    for line in notes.split('\n') {
        content.push_str("<text:p>");
        content.push_str(&xml_text(line.strip_suffix('\r').unwrap_or(line), true)?);
        content.push_str("</text:p>");
    }
    content.push_str("</office:text></office:body></office:document-content>");
    let meta = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" office:version="1.3"><office:meta><meta:generator>ProWave</meta:generator><dc:title>{}</dc:title></office:meta></office:document-meta>"#,
        xml_text(name, false)?
    );
    let mut zip = zip::ZipWriter::new(writer);
    // ZIP's first member is the uncompressed MIME string; other entries can deflate.
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("mimetype", stored)
        .map_err(|e| e.to_string())?;
    zip.write_all(MIME.as_bytes()).map_err(|e| e.to_string())?;
    for (name, data) in [
        ("content.xml", content.as_bytes()),
        ("meta.xml", meta.as_bytes()),
        ("META-INF/manifest.xml", MANIFEST.as_bytes()),
    ] {
        zip.start_file(name, deflated).map_err(|e| e.to_string())?;
        zip.write_all(data).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// How to do the main things, in a window of its own.
pub fn quick_help(ctx: &egui::Context, s: &mut crate::UiState) {
    egui::Window::new(tr("Quick Help"))
        .open(&mut s.show_quick_help)
        .resizable(false)
        .default_width(320.0)
        .show(ctx, |ui| {
            for line in [
                tr("Space plays and stops. Drag a file onto the window to add it."),
                tr("To record audio, pick the input in the track's Input slot, press R, then Record and Play."),
                tr("To record MIDI, press R on an instrument track, then Record and Play."),
                tr("The I button lets you hear an audio track's input. Use headphones to avoid feedback."),
                tr("With Count-in on, recording starts after one bar of clicks."),
                tr("Capture Recording turns what you just played on a MIDI keyboard into a region."),
            ] {
                ui.label(line);
                ui.add_space(4.0);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn project_notes_markdown_is_exact_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.md");
        let text = "Verse & chorus\n  recording notes é";
        export_notes(&path, "Test", text, NoteFormat::Markdown).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        assert!(export_notes(&path, "Test", "changed", NoteFormat::Markdown).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), text);
    }

    #[test]
    fn project_notes_odt_contains_escaped_text_and_valid_package_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.odt");
        export_notes(
            &path,
            "A & B",
            "Verse <take>\n  two\twords",
            NoteFormat::OpenDocument,
        )
        .unwrap();
        let raw = std::fs::read(&path).unwrap();
        assert_eq!(&raw[..4], b"PK\x03\x04");
        assert_eq!(
            u16::from_le_bytes([raw[28], raw[29]]),
            0,
            "ODF mimetype has no local extra field"
        );
        assert_eq!(&raw[30..38], b"mimetype");
        assert!(raw[38..].starts_with(b"application/vnd.oasis.opendocument.text"));
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut mime = String::new();
        {
            let mut first = zip.by_index(0).unwrap();
            assert_eq!(first.compression(), zip::CompressionMethod::Stored);
            first.read_to_string(&mut mime).unwrap();
        }
        assert_eq!(mime, "application/vnd.oasis.opendocument.text");
        let mut content = String::new();
        zip.by_name("content.xml")
            .unwrap()
            .read_to_string(&mut content)
            .unwrap();
        assert!(content.contains(
            "Verse<text:s/>&lt;take&gt;</text:p><text:p><text:s/><text:s/>two<text:tab/>words"
        ));
        let mut meta = String::new();
        zip.by_name("meta.xml")
            .unwrap()
            .read_to_string(&mut meta)
            .unwrap();
        assert!(meta.contains("ProWave") && meta.contains("A &amp; B"));
        assert!(zip.by_name("META-INF/manifest.xml").is_ok());
    }
}
