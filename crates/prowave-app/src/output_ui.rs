//! The rows of a window that say how audio files are written: file type, resolution, dither and
//! Normalize. Used by the Bounce window and by Export > All Tracks as Audio Files.
pub(crate) use crate::bounce_output::normalize_name;
use crate::bounce_output::{dither_name, resolution_name, FileKind, Output};
use crate::i18n::tr;
use prowave_export::{Dither, Normalize, Resolution};

/// The rows, two columns of a grid the caller made. `split` offers one file or a split pair.
pub(crate) fn rows(ui: &mut egui::Ui, output: &mut Output, split: bool) {
    ui.label(tr("Format"));
    ui.horizontal(|ui| {
        for kind in FileKind::ALL.into_iter().filter(|k| k.offered()) {
            ui.radio_value(&mut output.kind, kind, kind.name());
        }
    });
    ui.end_row();

    let flac = output.kind == FileKind::Flac;
    let encoded = output.kind.is_encoded();
    let lossy = output.is_lossy();
    output.settle();
    if output.kind == FileKind::M4a {
        ui.label(tr("Encoding"));
        ui.horizontal(|ui| {
            ui.radio_value(&mut output.lossless, false, "AAC");
            ui.radio_value(&mut output.lossless, true, "Apple Lossless");
        });
        ui.end_row();
    }
    if lossy {
        ui.label(tr("Bit Rate"));
        egui::ComboBox::from_id_salt("bit-rate")
            .selected_text(format!("{} kbit/s", output.bit_rate))
            .width(220.0)
            .show_ui(ui, |ui| {
                for rate in crate::bounce_encode::BIT_RATES {
                    ui.selectable_value(&mut output.bit_rate, rate, format!("{rate} kbit/s"));
                }
            });
        ui.end_row();
    }
    ui.label(tr("Resolution"));
    ui.horizontal(|ui| {
        for resolution in [Resolution::Int16, Resolution::Int24, Resolution::Float32] {
            ui.add_enabled_ui(output.allows(resolution), |ui| {
                ui.radio_value(
                    &mut output.resolution,
                    resolution,
                    resolution_name(resolution),
                );
            });
        }
    });
    ui.end_row();

    if split {
        ui.label(tr("Stereo File"));
        ui.add_enabled_ui(!flac && !encoded, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut output.split, false, tr("Interleaved"));
                ui.radio_value(&mut output.split, true, tr("Split"));
            });
        });
        ui.end_row();
    }

    ui.label(tr("Dithering"));
    ui.add_enabled_ui(!lossy && output.resolution != Resolution::Float32, |ui| {
        egui::ComboBox::from_id_salt("dither")
            .selected_text(dither_name(output.dither))
            .width(220.0)
            .show_ui(ui, |ui| {
                for dither in [Dither::None, Dither::Tpdf, Dither::Shaped] {
                    ui.selectable_value(&mut output.dither, dither, dither_name(dither));
                }
            });
    });
    ui.end_row();

    ui.label(tr("Normalize"));
    egui::ComboBox::from_id_salt("normalize")
        .selected_text(normalize_name(output.normalize))
        .width(220.0)
        .show_ui(ui, |ui| {
            for normalize in [Normalize::Off, Normalize::OverloadProtection, Normalize::On] {
                ui.selectable_value(&mut output.normalize, normalize, normalize_name(normalize));
            }
        });
    ui.end_row();

    if let Some(why) = crate::bounce_encode::blocked(output) {
        ui.label("");
        ui.add(egui::Label::new(egui::RichText::new(why).color(ui.visuals().warn_fg_color)).wrap());
        ui.end_row();
    }
}
