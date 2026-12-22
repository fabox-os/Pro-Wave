//! The rows of a window that say how audio files are written: file type, resolution, dither and
//! Normalize. Used by the Bounce window and by Export > All Tracks as Audio Files.
use crate::bounce_output::{FileKind, Output};
use crate::i18n::tr;
use prowave_export::{Dither, Normalize, Resolution};

fn resolution_name(resolution: Resolution) -> &'static str {
    match resolution {
        Resolution::Int16 => tr("16-bit"),
        Resolution::Int24 => tr("24-bit"),
        Resolution::Float32 => tr("32-bit float"),
    }
}

fn dither_name(dither: Dither) -> &'static str {
    match dither {
        Dither::None => tr("None"),
        Dither::Tpdf => "TPDF",
        Dither::Shaped => tr("TPDF, noise shaped"),
    }
}

pub(crate) fn normalize_name(normalize: Normalize) -> &'static str {
    match normalize {
        Normalize::Off => tr("Off"),
        Normalize::OverloadProtection => tr("Overload Protection Only"),
        Normalize::On => tr("On"),
    }
}

/// The rows, two columns of a grid the caller made. `split` offers one file or a split pair.
pub(crate) fn rows(ui: &mut egui::Ui, output: &mut Output, split: bool) {
    ui.label(tr("Format"));
    ui.horizontal(|ui| {
        for kind in FileKind::ALL {
            ui.radio_value(&mut output.kind, kind, kind.name());
        }
    });
    ui.end_row();

    let flac = output.kind == FileKind::Flac;
    if flac && output.resolution == Resolution::Float32 {
        output.resolution = Resolution::Int24;
    }
    ui.label(tr("Resolution"));
    ui.horizontal(|ui| {
        for resolution in [Resolution::Int16, Resolution::Int24, Resolution::Float32] {
            let possible = !(flac && resolution == Resolution::Float32);
            ui.add_enabled_ui(possible, |ui| {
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
        ui.add_enabled_ui(!flac, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut output.split, false, tr("Interleaved"));
                ui.radio_value(&mut output.split, true, tr("Split"));
            });
        });
        ui.end_row();
    }

    ui.label(tr("Dithering"));
    ui.add_enabled_ui(output.resolution != Resolution::Float32, |ui| {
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
            for normalize in [
                Normalize::Off,
                Normalize::OverloadProtection,
                Normalize::On,
            ] {
                ui.selectable_value(&mut output.normalize, normalize, normalize_name(normalize));
            }
        });
    ui.end_row();
}
