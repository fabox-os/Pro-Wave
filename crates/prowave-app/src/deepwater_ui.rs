//! The Deepwater window: the sub bass of a track (Inspector > Instrument > Deepwater). It plays
//! one note at a time, from a synthesized sine with a falling pitch (or a one-shot you choose,
//! played at the speed that puts its fundamental on the note), with glide, legato, drive, a
//! high-pass filter and level.
//!
//! The settings live in the track (`Track::deepwater`); the window edits them, and
//! `engine_sync.rs` moves the changes into the engine while it plays.
use crate::i18n::tr;
use crate::model::{DeepwaterUse, Project};
use crate::UiState;
use prowave_engine::deepwater::{
    DEEPWATER_DECAY, DEEPWATER_GLIDE, DEEPWATER_HIGH_PASS, DEEPWATER_PARAMS, DEEPWATER_RELEASE,
    DEEPWATER_SUSTAIN,
};

/// Parameters that read better on a logarithmic slider.
fn logarithmic(index: usize) -> bool {
    matches!(
        index,
        DEEPWATER_DECAY | DEEPWATER_RELEASE | DEEPWATER_HIGH_PASS
    )
}

/// The window, while `UiState::show_deepwater` names a track that has Deepwater.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(ti) = s.show_deepwater else {
        return;
    };
    let Some(mut deep) = p.tracks.get(ti).and_then(|t| t.deepwater.clone()) else {
        s.show_deepwater = None;
        return;
    };
    let before = deep.clone();
    let title = format!("Deepwater · {}", p.tracks[ti].name);
    let mut open = true;
    egui::Window::new(title)
        .id(egui::Id::unique(("deepwater_window", ti)))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| edit(ui, &mut deep));
    if deep != before {
        if let Some(t) = p.tracks.get_mut(ti) {
            t.deepwater = Some(deep);
        }
    }
    if !open {
        s.show_deepwater = None;
    }
}

/// The rows: the sound (synthesized or a one-shot), then every dial.
fn edit(ui: &mut egui::Ui, deep: &mut DeepwaterUse) {
    ui.horizontal(|ui| {
        let name = deep
            .sample
            .as_deref()
            .and_then(|f| std::path::Path::new(f).file_name())
            .map_or_else(
                || tr("Synthesizer").to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
        ui.strong(name);
        if ui.button(tr("Choose One-Shot…")).clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Audio", &["wav", "aif", "aiff", "flac", "mp3", "ogg"])
                .pick_file()
            {
                deep.sample = Some(path.to_string_lossy().into_owned());
            }
        }
        if deep.sample.is_some() && ui.button("×").clicked() {
            deep.sample = None;
        }
    });
    ui.separator();
    egui::Grid::new("deepwater-dials")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            for (i, info) in DEEPWATER_PARAMS.iter().enumerate() {
                if i == DEEPWATER_SUSTAIN && deep.sample.is_none() {
                    // Sustain holds a one-shot's tail: nothing to hold without one.
                    continue;
                }
                ui.label(info.name);
                let value = &mut deep.params[i];
                if info.stepped {
                    let mut on = *value >= 0.5;
                    ui.checkbox(&mut on, "");
                    *value = f32::from(u8::from(on));
                } else {
                    let mut slider = egui::Slider::new(value, info.lo..=info.hi);
                    if logarithmic(i) {
                        slider = slider.logarithmic(true);
                    }
                    if !info.unit.is_empty() {
                        slider = slider.suffix(format!(" {}", info.unit));
                    }
                    if i == DEEPWATER_GLIDE {
                        slider = slider.integer();
                    }
                    ui.add(slider);
                }
                ui.end_row();
            }
        });
}
