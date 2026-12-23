//! The window of File > Bounce > Project or Section… and File > Export > Track as Audio File…:
//! what to bounce and how to write it. "Bounce…" asks where the file goes and leaves a request
//! that the app starts (it owns the engine).
use crate::bounce::{self, Settings};
use crate::bounce_output::{FileKind, Output};
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::UiState;
use prowave_export::{Dither, Normalize, Resolution};
use std::path::PathBuf;

#[cfg(test)]
const PROJECT: &str = "Project or Section…";
const TRACK: &str = "Track as Audio File…";
const LABELS: &[&str] = &["Project or Section…", "Track as Audio File…"];

/// The sample rates offered for an offline bounce.
const RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];

/// What was chosen, kept for the next time.
#[derive(Clone, Copy)]
pub(crate) struct Choices {
    pub output: Output,
    pub rate: Option<u32>,
    pub realtime: bool,
    pub tail: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            output: Output {
                kind: FileKind::Wave,
                resolution: Resolution::Int24,
                dither: Dither::Tpdf,
                normalize: Normalize::OverloadProtection,
                split: false,
                bit_rate: 256,
                lossless: false,
            },
            rate: None,
            realtime: bounce::realtime_requested(),
            tail: true,
        }
    }
}

#[derive(Clone)]
struct Window {
    /// The track to bounce alone; `None` for the whole mix.
    track: Option<usize>,
    /// The range, as positions in bars (1 is the start of the song).
    start_bar: f64,
    end_bar: f64,
    choices: Choices,
}

/// A bounce the app has been asked to start.
pub(crate) struct Request {
    pub track: Option<usize>,
    pub start_beat: f64,
    pub end_beat: f64,
    pub path: PathBuf,
    pub settings: Settings,
}

#[derive(Default)]
pub(crate) struct State {
    window: Option<Window>,
    last: Option<Choices>,
    request: Option<Request>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.window.is_some()
    }

    pub(crate) fn take_request(&mut self) -> Option<Request> {
        self.request.take()
    }
}

fn open(p: &Project, s: &mut UiState, track: Option<usize>) {
    let (start, end) = match track {
        // A track is exported from the start of the song, so that it lines up elsewhere.
        Some(_) => (0.0, crate::render_queue::song_end(p)),
        None => bounce::song_span(p),
    };
    s.file_menu.bounce.window = Some(Window {
        track,
        start_bar: p.beats_to_bar(start) + 1.0,
        end_bar: p.beats_to_bar(end) + 1.0,
        choices: s.file_menu.bounce.last.unwrap_or_default(),
    });
}

/// The request for what `window` shows, written to `path`.
fn request(p: &Project, window: &Window, path: PathBuf) -> Request {
    let beat = |bar: f64| p.bar_to_beats((bar - 1.0).max(0.0));
    let c = window.choices;
    Request {
        track: window.track,
        start_beat: beat(window.start_bar),
        end_beat: beat(window.end_bar),
        path,
        settings: Settings {
            output: c.output,
            // A real-time bounce records what plays up to the end.
            tail: c.tail && !c.realtime,
            rate: c.rate,
            realtime: c.realtime,
            in_frames: IN_BROWSER,
        },
    }
}

/// A browser has no file system: the bounce goes to the user's downloads.
const IN_BROWSER: bool = cfg!(target_arch = "wasm32");

fn destination(p: &Project, window: &Window) -> Option<PathBuf> {
    let kind = window.choices.output.kind;
    let name = match window.track.and_then(|t| p.tracks.get(t)) {
        Some(track) => &track.name,
        None => &p.name,
    };
    let name = format!(
        "{}.{}",
        crate::render_queue::file_stem(name),
        kind.extension()
    );
    let path = if IN_BROWSER {
        PathBuf::from(name)
    } else {
        rfd::FileDialog::new()
            .add_filter(kind.name(), &[kind.extension()])
            .set_file_name(name)
            .save_file()?
    };
    // The file type is the one chosen here, whatever was typed.
    Some(path.with_extension(kind.extension()))
}

fn contents(ui: &mut egui::Ui, window: &mut Window, device_rate: u32) {
    let c = &mut window.choices;
    egui::Grid::new("bounce-options")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            crate::output_ui::rows(ui, &mut c.output, true);

            ui.label(tr("Sample Rate"));
            ui.add_enabled_ui(!c.realtime, |ui| {
                let device = trf("Device ({} Hz)", &[&device_rate]);
                let shown = c.rate.map_or_else(|| device.clone(), |r| format!("{r} Hz"));
                egui::ComboBox::from_id_salt("rate")
                    .selected_text(shown)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut c.rate, None, device);
                        for rate in RATES {
                            ui.selectable_value(&mut c.rate, Some(rate), format!("{rate} Hz"));
                        }
                    });
            });
            ui.end_row();

            // A browser bounces offline only: a real-time one needs a thread of its own.
            if !IN_BROWSER {
                ui.label(tr("Mode"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut c.realtime, false, tr("Offline"));
                    ui.radio_value(&mut c.realtime, true, tr("Realtime"));
                });
                ui.end_row();
            }

            ui.label(tr("Start (bar)"));
            ui.add(
                egui::DragValue::new(&mut window.start_bar)
                    .speed(0.25)
                    .range(1.0..=10_000.0),
            );
            ui.end_row();
            ui.label(tr("End (bar)"));
            ui.add(
                egui::DragValue::new(&mut window.end_bar)
                    .speed(0.25)
                    .range(1.0..=10_000.0),
            );
            ui.end_row();
        });
    ui.add_enabled_ui(!c.realtime, |ui| {
        ui.checkbox(&mut c.tail, tr("Include Audio Tail"));
    });
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(mut window) = s.file_menu.bounce.window.clone() else {
        return;
    };
    let device_rate = crate::render_queue::sample_rate(s);
    let (mut go, mut cancel) = (false, false);
    let title = match window.track.and_then(|t| p.tracks.get(t)) {
        Some(track) => trf("Export Track “{}”", &[&track.name]),
        None => tr("Bounce").to_string(),
    };
    let modal = egui::Modal::new(egui::Id::unique("bounce-dialog")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(title);
        ui.add_space(6.0);
        contents(ui, &mut window, device_rate);
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ready = window.end_bar > window.start_bar
                && crate::bounce_encode::blocked(&window.choices.output).is_none();
            go = ui
                .add_enabled(ready, egui::Button::new(tr("Bounce…")))
                .clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.bounce.last = Some(window.choices);
    s.file_menu.bounce.window = Some(window.clone());
    if cancel || modal.should_close() {
        s.file_menu.bounce.window = None;
    } else if go {
        if let Some(path) = destination(p, &window) {
            s.file_menu.bounce.window = None;
            s.file_menu.bounce.request = Some(request(p, &window, path));
            s.bounce_cmd = true;
        }
    }
}

fn enabled(label: &str, p: &Project, s: &UiState) -> bool {
    !s.bouncing
        && match label {
            TRACK => p
                .tracks
                .get(p.selected_track)
                .is_some_and(|t| !t.regions.is_empty()),
            _ => p.tracks.iter().any(|t| !t.regions.is_empty()),
        }
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply: |label, p, s| open(p, s, (label == TRACK).then_some(p.selected_track)),
    window: Some(WindowId::Bounce),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::bounce::Bounce;
    use crate::export_tracks::tests::two_tracks;

    #[test]
    fn the_window_opens_on_the_song_or_the_cycle_and_remembers_the_choices() {
        let mut p = two_tracks();
        let mut s = UiState::new();
        crate::menus::apply(PROJECT, &mut p, &mut s);
        let w = s.file_menu.bounce.window.clone().unwrap();
        assert_eq!((w.track, w.start_bar, w.end_bar), (None, 1.0, 2.0));
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
        assert!(s.file_menu.bounce.is_open());

        p.cycle = true;
        p.cycle_start = 8.0;
        p.cycle_end = 16.0;
        s.file_menu.bounce.last = Some(Choices {
            tail: false,
            ..Choices::default()
        });
        crate::menus::apply(PROJECT, &mut p, &mut s);
        let w = s.file_menu.bounce.window.clone().unwrap();
        assert_eq!((w.start_bar, w.end_bar, w.choices.tail), (3.0, 5.0, false));

        p.selected_track = 1;
        crate::menus::apply(TRACK, &mut p, &mut s);
        let w = s.file_menu.bounce.window.clone().unwrap();
        assert_eq!((w.track, w.start_bar, w.end_bar), (Some(1), 1.0, 2.0));
    }

    /// Runs a request to its end and returns the file.
    fn run(mut p: Project, request: Request) -> PathBuf {
        let mut running = Bounce::start_as(
            None,
            &mut p,
            request.track,
            request.start_beat,
            request.end_beat,
            request.path,
            request.settings,
        )
        .unwrap();
        while running.advance(&p) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        running.finish(None, &mut p, true).unwrap().unwrap().path
    }

    #[test]
    fn a_bounce_is_written_at_the_rate_type_and_level_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let p = two_tracks();
        let window = Window {
            track: None,
            start_bar: 1.0,
            end_bar: 2.0,
            choices: Choices {
                output: Output {
                    kind: FileKind::Aiff,
                    resolution: Resolution::Int16,
                    dither: Dither::Shaped,
                    normalize: Normalize::On,
                    split: false,
                    bit_rate: 256,
                    lossless: false,
                },
                rate: Some(44_100),
                realtime: false,
                tail: false,
            },
        };
        let path = run(p.clone(), request(&p, &window, dir.path().join("Song.aif")));
        let file = prowave_engine::AudioFile::open(&path).unwrap();
        // One bar at 120 bpm: 2 s.
        assert_eq!((file.sample_rate, file.frames), (44_100, 88_200));
        let peak = prowave_export::level::peak(&file.read_stereo().unwrap());
        assert!(peak > 0.999, "normalized: {peak}");
    }

    #[test]
    fn the_audio_tail_keeps_the_release_after_the_range_and_nothing_new() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = two_tracks();
        // A second note that starts after the range: it must not be in the tail.
        let mut later = p.tracks[1].regions[0].clone();
        later.start_bar = 3.0;
        p.tracks[1].regions.push(later);
        p.tracks[0].regions[0].notes[0].len = 4.0;
        let mut window = Window {
            track: None,
            start_bar: 1.0,
            end_bar: 2.0,
            choices: Choices {
                rate: Some(44_100),
                realtime: false,
                tail: false,
                ..Choices::default()
            },
        };
        let frames = |path: &PathBuf| prowave_engine::AudioFile::open(path).unwrap().frames;
        let cut = run(p.clone(), request(&p, &window, dir.path().join("cut.wav")));
        window.choices.tail = true;
        let tail = run(p.clone(), request(&p, &window, dir.path().join("tail.wav")));
        assert_eq!(frames(&cut), 88_200);
        let extra = frames(&tail) - frames(&cut);
        assert!(extra > 100, "the release rings on: {extra}");
        assert!(
            extra < 44_100 * 2,
            "and the note at bar 3 is not there: {extra}"
        );
    }
}
