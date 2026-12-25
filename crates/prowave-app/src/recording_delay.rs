//! The interface of [`prowave_studio::recording_delay`].
pub(crate) use prowave_studio::recording_delay::*;

use crate::egui_edge::ContextWaker;
use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
use egui::{Context, DragValue, Ui};
#[cfg(test)]
use prowave_engine::Measurement;
use std::time::Duration;

/// The row of Project Settings > Audio.
pub(crate) fn row(ui: &mut Ui, s: &mut UiState) {
    ui.horizontal(|ui| {
        let delay = &mut s.recording_delay;
        let value = ui
            .add(DragValue::new(&mut delay.samples).range(-MOST..=MOST))
            .on_hover_text(tr(
                "Recordings are moved this many samples earlier than the delays the audio system reports ask for (later when negative).",
            ));
        if value.changed() {
            delay.save();
        }
        ui.label(tr("Samples"));
        if ui.button(tr("Measure…")).clicked() {
            delay.window = true;
        }
    });
}

/// The measuring window.
pub(crate) fn window(ctx: &Context, p: &Project, s: &mut UiState) {
    s.recording_delay.poll();
    if !s.recording_delay.window {
        return;
    }
    let (channels, rate) = channels_and_rate(s);
    let busy = p.playing || p.recording;
    let mut measure = false;
    let mut open = true;
    egui::Window::new(tr("Measure Recording Delay"))
        .id(egui::Id::unique("recording_delay_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            let delay = &mut s.recording_delay;
            ui.set_max_width(340.0);
            ui.label(tr(
                "Connect an output to an input with a cable, turn monitoring of that input off, stop playback, then measure.",
            ));
            ui.horizontal(|ui| {
                ui.label(tr("Input Channel"));
                delay.channel = delay.channel.min(channels - 1);
                egui::ComboBox::from_id_salt("recording_delay_channel")
                    .selected_text((delay.channel + 1).to_string())
                    .show_ui(ui, |ui| {
                        for c in 0..channels {
                            ui.selectable_value(&mut delay.channel, c, (c + 1).to_string());
                        }
                    });
                let idle = delay.running.is_none() && !busy;
                measure = ui.add_enabled(idle, egui::Button::new(tr("Measure"))).clicked();
            });
            if delay.running.is_some() {
                ui.label(tr("Measuring…"));
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            match &delay.result {
                Some(Ok(m)) => {
                    let (value, text) = found_text(m, rate);
                    ui.label(text);
                    if ui.button(tr("Use This Value")).clicked() {
                        delay.samples = value;
                        delay.save();
                    }
                }
                Some(Err(e)) => {
                    ui.label(error_text(e));
                }
                None => {}
            }
        });
    s.recording_delay.window = open;
    if measure {
        prowave_studio::recording_delay::measure(s, &ctx.waker());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;

    #[test]
    fn the_setting_is_added_to_what_the_system_reports() {
        let mut delay = RecordingDelay::default();
        assert_eq!(delay.compensation_us(12_000, 48_000), 12_000);
        delay.samples = 96;
        assert_eq!(delay.compensation_us(12_000, 48_000), 14_000);
        delay.samples = -960;
        assert_eq!(delay.compensation_us(12_000, 48_000), 0, "never negative");
        assert_eq!((parse("-5"), parse("999999"), parse("x")), (-5, MOST, 0));
    }

    #[test]
    fn a_measurement_is_shown_and_can_be_used() {
        let p = Project::empty();
        let mut s = UiState::new();
        s.recording_delay.window = true;
        // Measured with an input at twice the engine's rate (48 kHz).
        s.recording_delay.result = Some(Ok(Measurement {
            sample_rate: 96_000,
            reported_frames: 1_000,
            offset_frames: 480,
            confidence: 0.9,
        }));
        let mut h = Harness::new(800.0, 600.0);
        h.settle(|ui| window(ui.ctx(), &p, &mut s));
        // The button is the last widget of the window.
        let id = egui::Id::unique("recording_delay_window");
        let area = h.ctx.memory(|m| m.area_rect(id)).unwrap();
        let use_it = area.left_bottom() + egui::vec2(40.0, -18.0);
        h.click(use_it, |ui| window(ui.ctx(), &p, &mut s));
        assert_eq!(s.recording_delay.samples, 240);
    }
}
