//! The windows of Alchemy (sources, morph pad, multi-stage envelope), Ultrabeat (voices and
//! steps) and the orchestra (articulation set).
use crate::i18n::{tr, trf};
use crate::synth_use::SynthUse;
use crate::synth_views::{number, panel, sections};
use crate::synth_widgets as w;
use egui::{vec2, Ui};
use prowave_instruments::{alchemy, orchestra, ultrabeat, Kind};

pub(crate) fn alchemy_view(ui: &mut Ui, s: &mut SynthUse) {
    ui.horizontal(|ui| {
        ui.strong(tr("Source B Sample:"));
        let name = s
            .sample
            .as_deref()
            .and_then(|f| std::path::Path::new(f).file_name())
            .map_or_else(
                || tr("Built-in").to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
        ui.label(name);
        if ui.button(tr("Load Sample…")).clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Audio", &["wav", "aif", "aiff", "flac", "mp3", "ogg"])
                .pick_file()
            {
                s.sample = Some(path.to_string_lossy().into_owned());
            }
        }
        if s.sample.is_some() && ui.button("×").clicked() {
            s.sample = None;
        }
    });
    sections(ui, s, 0..alchemy::MSEG_FIRST, |_| true);
    ui.horizontal_top(|ui| {
        morph(ui, s);
        mseg(ui, s);
    });
}

/// The morph pad and what each of its four corners holds.
fn morph(ui: &mut Ui, s: &mut SynthUse) {
    panel(ui, tr("Morph Pad"), |ui| {
        ui.horizontal_top(|ui| {
            let place = (s.get(alchemy::MORPH_X), s.get(alchemy::MORPH_Y));
            let (_, next) = w::xy_pad(ui, 140.0, ["A", "B", "C", "D"], place);
            if let Some((x, y)) = next {
                // Moving the pad turns morphing on.
                s.set(alchemy::MORPH_ON, 1.0);
                s.set(alchemy::MORPH_X, x);
                s.set(alchemy::MORPH_Y, y);
            }
            egui::Grid::new("alchemy-corners").show(ui, |ui| {
                for title in ["", "A", "B", "C", "D"] {
                    ui.small(title);
                }
                ui.end_row();
                let rows = [
                    (tr("Source Mix"), 0.005),
                    (tr("Cutoff"), 20.0),
                    (tr("Resonance"), 0.005),
                    (tr("Grain Position"), 0.005),
                    (tr("Unison Detune"), 0.2),
                ];
                for (field, (title, speed)) in rows.into_iter().enumerate() {
                    ui.label(title);
                    for corner in 0..alchemy::CORNERS {
                        let at = alchemy::CORNER_FIRST + corner * alchemy::CORNER_FIELDS + field;
                        number(ui, s, at, speed);
                    }
                    ui.end_row();
                }
            });
        });
    });
}

/// The multi-stage envelope, drawn and dragged.
fn mseg(ui: &mut Ui, s: &mut SynthUse) {
    panel(ui, "MSEG", |ui| {
        let points: Vec<(f32, f32)> = (0..alchemy::MSEG_POINTS)
            .map(|i| {
                let at = alchemy::MSEG_FIRST + i * 2;
                (s.get(at), s.get(at + 1))
            })
            .collect();
        let sustain = s.get(alchemy::MSEG_SUSTAIN) as usize;
        if let Some((i, time, level)) = w::envelope(ui, vec2(260.0, 120.0), &points, sustain) {
            let at = alchemy::MSEG_FIRST + i * 2;
            s.set(at, time);
            s.set(at + 1, level);
        }
        ui.small(tr("Drag a point to set its time and level."));
    });
}

/// Which voice the Ultrabeat window edits.
fn voice_id(ui: &Ui) -> egui::Id {
    ui.scope_id().with("ultrabeat-voice")
}

pub(crate) fn ultrabeat_view(ui: &mut Ui, s: &mut SynthUse, beat: Option<f64>) {
    let id = voice_id(ui);
    let mut voice: usize = ui
        .data(|d| d.get_temp(id))
        .unwrap_or(0)
        .min(ultrabeat::VOICE_COUNT - 1);
    sections(ui, s, 0..ultrabeat::voice_param(0, 0), |_| true);
    let length = (s.get(ultrabeat::SEQ_LENGTH) as usize).clamp(1, ultrabeat::STEPS);
    let playing = beat
        .filter(|_| s.get(ultrabeat::SEQ_ON) >= 0.5)
        .map(|beat| {
            let rate = (s.get(ultrabeat::SEQ_RATE) as usize).min(2);
            (beat.max(0.0) / ultrabeat::RATE_BEATS[rate]) as usize % length
        });
    ui.horizontal_top(|ui| {
        voice = step_grid(ui, s, voice, length, playing);
        voice_editor(ui, s, voice, length);
    });
    ui.data_mut(|d| d.insert_temp(id, voice));
}

/// Every voice and its steps. Returns the voice to edit.
fn step_grid(
    ui: &mut Ui,
    s: &mut SynthUse,
    mut voice: usize,
    length: usize,
    playing: Option<usize>,
) -> usize {
    panel(ui, tr("Voices and Steps"), |ui| {
        ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
        for (v, drum) in ultrabeat::KIT.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.allocate_ui(vec2(100.0, 14.0), |ui| {
                    ui.set_min_width(100.0);
                    let name = format!("{:>2} {}", v + 1, drum.name);
                    let text = egui::RichText::new(name).size(10.0);
                    if ui.selectable_label(v == voice, text).clicked() {
                        voice = v;
                    }
                });
                for step in 0..length {
                    let at = ultrabeat::step_param(v, step);
                    let beat = step % 4 == 0;
                    let now = playing == Some(step);
                    if w::step(ui, vec2(13.0, 14.0), s.get(at), beat, now) {
                        let on = s.get(at) >= 1.0;
                        s.set(at, if on { 0.0 } else { 100.0 });
                        voice = v;
                    }
                }
            });
        }
    });
    voice
}

/// The sound of one voice and the velocity of each of its steps.
fn voice_editor(ui: &mut Ui, s: &mut SynthUse, voice: usize, length: usize) {
    const PER_ROW: usize = 5;
    let title = trf("Voice {}: {}", &[&(voice + 1), &ultrabeat::KIT[voice].name]);
    panel(ui, &title, |ui| {
        for row in 0..ultrabeat::FIELDS.div_ceil(PER_ROW) {
            ui.horizontal_top(|ui| {
                let fields = row * PER_ROW..((row + 1) * PER_ROW).min(ultrabeat::FIELDS);
                for field in fields {
                    ui.push_id((voice, field), |ui| {
                        crate::synth_views::control(ui, s, ultrabeat::voice_param(voice, field));
                    });
                }
            });
        }
        ui.label(tr("Step Velocity:"));
        for row in 0..length.div_ceil(8) {
            ui.horizontal(|ui| {
                for step in row * 8..((row + 1) * 8).min(length) {
                    let at = ultrabeat::step_param(voice, step);
                    let mut v = s.get(at);
                    let drag = egui::DragValue::new(&mut v)
                        .range(0.0..=127.0)
                        .speed(1.0)
                        .max_decimals(0);
                    ui.add(egui::Label::new(
                        egui::RichText::new(format!("{}", step + 1)).weak(),
                    ));
                    if ui.add(drag).changed() {
                        s.set(at, v);
                    }
                }
            });
        }
        if ui.button(tr("Clear Pattern")).clicked() {
            for v in 0..ultrabeat::VOICE_COUNT {
                for step in 0..ultrabeat::STEPS {
                    s.set(ultrabeat::step_param(v, step), 0.0);
                }
            }
        }
    });
}

pub(crate) fn orchestra_view(ui: &mut Ui, s: &mut SynthUse) {
    let family = if s.kind == Kind::Horns {
        orchestra::Family::Horns
    } else {
        orchestra::Family::Strings
    };
    sections(ui, s, 0..orchestra::TRIGGER_FIRST, |_| true);
    panel(ui, tr("Articulation Set"), |ui| {
        egui::Grid::new("articulations")
            .striped(true)
            .show(ui, |ui| {
                for title in [
                    "ID",
                    tr("Articulation"),
                    tr("Key Switch"),
                    "",
                    tr("Channel"),
                    tr("Velocity From"),
                ] {
                    ui.strong(title);
                }
                ui.end_row();
                let current = s.get(orchestra::ARTICULATION) as usize;
                for (i, name) in orchestra::articulations(family).iter().enumerate() {
                    let at = orchestra::TRIGGER_FIRST + i * orchestra::TRIGGER_FIELDS;
                    ui.label(format!("{}", i + 1));
                    if ui.selectable_label(i == current, tr(name)).clicked() {
                        s.set(orchestra::ARTICULATION, i as f32);
                    }
                    number(ui, s, at, 0.1);
                    ui.label(crate::drum_machine_ui::key_name(s.get(at) as u8));
                    number(ui, s, at + 1, 0.1);
                    number(ui, s, at + 2, 0.5);
                    ui.end_row();
                }
            });
        ui.small(tr(
            "Key switches, MIDI channels or velocities choose the articulation, as Switching says.",
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;
    use egui::pos2;

    /// Runs a window's content headless and returns what it was left with.
    fn run(kind: Kind, clicks: &[egui::Pos2]) -> SynthUse {
        let mut s = SynthUse::new(kind);
        let mut h = Harness::new(1_200.0, 1_000.0);
        let mut ui = |ui: &mut Ui| crate::synth_views::show(ui, &mut s, Some(1.0));
        h.settle(&mut ui);
        for at in clicks {
            h.click(*at, &mut ui);
        }
        s
    }

    #[test]
    fn every_window_draws_and_leaves_the_settings_alone_until_touched() {
        for kind in Kind::ALL {
            assert_eq!(run(kind, &[]), SynthUse::new(kind), "{}", kind.name());
            // A click on the window's empty corner changes nothing either.
            assert_eq!(run(kind, &[pos2(1_195.0, 995.0)]), SynthUse::new(kind));
        }
    }
}
