//! The interface of [`prowave_studio::sysex`].
pub(crate) use prowave_studio::sysex::*;

use crate::model::Project;
use crate::UiState;

/// The window that adds a System Exclusive message (typed in hex) to the region at the playhead.
pub(crate) fn window(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(mut text) = s.sysex_entry.take() else {
        return;
    };
    let target = target(p, s.tracks.selected);
    let mut open = true;
    let mut done = false;
    egui::Window::new(crate::i18n::tr("Add SysEx"))
        .id(egui::Id::unique("sysex_entry"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_min_width(320.0);
            ui.label(crate::i18n::tr("Bytes in hex, from F0 to F7"));
            ui.add(
                egui::TextEdit::multiline(&mut text)
                    .desired_rows(3)
                    .desired_width(320.0),
            );
            let parsed = parse(&text);
            if parsed.is_err() && !text.trim().is_empty() {
                ui.colored_label(
                    egui::Color32::from_rgb(0xe0, 0x60, 0x50),
                    crate::i18n::tr("The message must start with F0 and end with F7, in hex"),
                );
            }
            if target.is_none() {
                ui.label(crate::i18n::tr(
                    "Select a MIDI region to add the message to",
                ));
            }
            ui.horizontal(|ui| {
                let can = parsed.is_ok() && target.is_some();
                if ui
                    .add_enabled(can, egui::Button::new(crate::i18n::tr("Insert")))
                    .clicked()
                {
                    if let (Ok(bytes), Some((t, r))) = (&parsed, target) {
                        if insert(p, t, r, bytes) {
                            s.status = Some(crate::i18n::trf(
                                "Added a SysEx message of {} bytes",
                                &[&bytes.len()],
                            ));
                        }
                    }
                    done = true;
                }
                if ui.button(crate::i18n::tr("Cancel")).clicked() {
                    done = true;
                }
            });
        });
    if open && !done {
        s.sysex_entry = Some(text);
    }
}
