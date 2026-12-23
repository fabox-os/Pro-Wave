//! Logic Pro's Recording Delay (Settings > Audio) and a built-in way to measure it with a
//! loopback cable, as the Ping button of Logic's I/O plug-in does. The value is added to the
//! delays the audio system reports when a recording is lined up with the song.

use crate::egui_edge::ContextWaker;
use crate::waker::Waker;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use egui::{Context, DragValue, Ui};
use prowave_engine::{LoopbackError, Measurement};

use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;

/// The most the setting moves a recording, in samples either way.
pub const MOST: i32 = 20_000;

#[derive(Default)]
pub struct RecordingDelay {
    pub samples: i32,
    /// The measuring window is open.
    pub window: bool,
    /// The input channel the loop comes back on, from 0.
    channel: u16,
    running: Option<Receiver<Result<Measurement, LoopbackError>>>,
    result: Option<Result<Measurement, LoopbackError>>,
}

fn file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("recording_delay.txt"))
}

fn parse(text: &str) -> i32 {
    text.trim().parse::<i32>().unwrap_or(0).clamp(-MOST, MOST)
}

impl RecordingDelay {
    pub fn load() -> Self {
        let samples = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map_or(0, |text| parse(&text));
        Self {
            samples,
            ..Self::default()
        }
    }

    /// Best effort. Tests write nothing.
    fn save(&self) {
        if cfg!(test) {
            return;
        }
        let Some(file) = file() else { return };
        let result = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, self.samples.to_string()));
        if let Err(e) = result {
            tracing::warn!("could not save the recording delay: {e}");
        }
    }

    /// The delay a recording is moved back by, in microseconds: `reported_us` and this
    /// setting, at `rate` samples a second.
    pub fn compensation_us(&self, reported_us: u32, rate: u32) -> u32 {
        let extra = i64::from(self.samples) * 1_000_000 / i64::from(rate.max(1));
        (i64::from(reported_us) + extra).clamp(0, i64::from(u32::MAX)) as u32
    }

    /// What `m` asks the setting to be, at `rate` (the input may run at another rate).
    fn value_of(m: &Measurement, rate: u32) -> i32 {
        let samples = m.offset_frames as f64 * f64::from(rate) / f64::from(m.sample_rate.max(1));
        (samples.round() as i64).clamp(i64::from(-MOST), i64::from(MOST)) as i32
    }

    fn poll(&mut self) {
        let Some(running) = &self.running else {
            return;
        };
        match running.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(result) => self.result = Some(result),
            Err(TryRecvError::Disconnected) => {
                self.result = Some(Err(LoopbackError::NotHeard));
            }
        }
        self.running = None;
    }

    fn start(
        &mut self,
        output: Option<String>,
        input: Option<String>,
        buffer: Option<u32>,
        waker: &Waker,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        let channel = self.channel;
        let waker = waker.clone();
        let spawned = std::thread::Builder::new()
            .name("prowave-loopback".into())
            .spawn(move || {
                let found = prowave_engine::measure_loopback(
                    output.as_deref(),
                    input.as_deref(),
                    channel,
                    buffer,
                );
                // The window may be gone.
                let _ = tx.send(found);
                waker.wake();
            });
        self.result = None;
        match spawned {
            Ok(_) => self.running = Some(rx),
            Err(e) => self.result = Some(Err(LoopbackError::Backend(e.to_string()))),
        }
    }
}

fn error_text(error: &LoopbackError) -> String {
    match error {
        LoopbackError::NoOutput => tr("There is no audio output.").to_string(),
        LoopbackError::NoInput => tr("There is no audio input.").to_string(),
        LoopbackError::NoChannel => tr("The input has no such channel.").to_string(),
        LoopbackError::NotHeard => tr(
            "The test signal was not heard. Check the cable, the input channel and the input level.",
        )
        .to_string(),
        LoopbackError::Backend(e) => trf("The measurement failed: {}", &[e]),
    }
}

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
    let channels = s.mixer.inputs.channels().max(1);
    let rate = s.audio_info.as_ref().map_or(48_000, |i| i.sample_rate);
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
                    let value = RecordingDelay::value_of(m, rate);
                    let ms = f64::from(value) * 1000.0 / f64::from(rate.max(1));
                    ui.label(trf(
                        "The loop takes {} samples longer than the system reports ({} ms).",
                        &[&value, &format!("{ms:.2}")],
                    ));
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
        let output = s.audio_prefs.device.clone();
        let input = s.mixer.inputs.effective().map(String::from);
        let buffer = s.audio_prefs.buffer;
        s.recording_delay.start(output, input, buffer, &ctx.waker());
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
