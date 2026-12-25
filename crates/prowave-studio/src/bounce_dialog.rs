//! The window of File > Bounce > Project or Section… and File > Export > Track as Audio File…:
//! what to bounce and how to write it. "Bounce…" asks where the file goes and leaves a request
//! that the app starts (it owns the engine).
use crate::bounce;
use crate::bounce::Settings;
use crate::bounce_output::FileKind;
use crate::bounce_output::Output;
use crate::file_dialog::{FileDialogSpec, Picker};
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::ViewState;
use prowave_export::Dither;
use prowave_export::Normalize;
use prowave_export::Resolution;
use std::path::PathBuf;
pub const TRACK: &str = "Track as Audio File…";
const LABELS: &[&str] = &["Project or Section…", "Track as Audio File…"];

/// The sample rates offered for an offline bounce.
pub const RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];

/// A browser has no file system: the bounce goes to the user's downloads.
pub const IN_BROWSER: bool = cfg!(target_arch = "wasm32");

/// What was chosen, kept for the next time.
#[derive(Clone, Copy)]
pub struct Choices {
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
pub struct Window {
    /// The track to bounce alone; `None` for the whole mix.
    pub track: Option<usize>,
    /// The range, as positions in bars (1 is the start of the song).
    pub start_bar: f64,
    pub end_bar: f64,
    pub choices: Choices,
}

/// A bounce the app has been asked to start.
pub struct Request {
    pub track: Option<usize>,
    pub start_beat: f64,
    pub end_beat: f64,
    pub path: PathBuf,
    pub settings: Settings,
}

#[derive(Default)]
pub struct State {
    pub window: Option<Window>,
    pub last: Option<Choices>,
    pub request: Option<Request>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }

    pub fn take_request(&mut self) -> Option<Request> {
        self.request.take()
    }
}

impl Window {
    pub fn title(&self, p: &Project) -> String {
        match self.track.and_then(|t| p.tracks.get(t)) {
            Some(track) => trf("Export Track “{}”", &[&track.name]),
            None => tr("Bounce").to_string(),
        }
    }

    /// Whether "Bounce…" can be pressed: there is a range and the file type can be written.
    pub fn ready(&self) -> bool {
        self.end_bar > self.start_bar
            && crate::bounce_encode::blocked(&self.choices.output).is_none()
    }

    /// The name the file has unless another is typed: the track's or the project's.
    pub fn file_name(&self, p: &Project) -> String {
        let name = match self.track.and_then(|t| p.tracks.get(t)) {
            Some(track) => &track.name,
            None => &p.name,
        };
        format!(
            "{}.{}",
            crate::render_queue::file_stem(name),
            self.choices.output.kind.extension()
        )
    }

    /// The Save dialog that asks where the file goes.
    pub fn destination(&self, p: &Project) -> FileDialogSpec {
        let kind = self.choices.output.kind;
        FileDialogSpec::new(Picker::SaveFile)
            .filter(kind.name(), kind.extensions())
            .name(self.file_name(p))
    }
}

/// The request for what `window` shows, written to `path`.
pub fn request(p: &Project, window: &Window, path: PathBuf) -> Request {
    let beat = |bar: f64| p.bar_to_beats((bar - 1.0).max(0.0));
    let c = window.choices;
    Request {
        track: window.track,
        start_beat: beat(window.start_bar),
        end_beat: beat(window.end_bar),
        // The file type is the one chosen in the window, whatever was typed.
        path: path.with_extension(c.output.kind.extension()),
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

/// "Bounce…", once the place of the file is known: the window closes and the session starts
/// the bounce on its next tick.
pub fn bounce_to(p: &Project, s: &mut ViewState, path: PathBuf) {
    if let Some(window) = s.file_menu.bounce.window.take() {
        s.file_menu.bounce.request = Some(request(p, &window, path));
        s.bounce_cmd = true;
    }
}

fn open(p: &Project, s: &mut ViewState, track: Option<usize>) {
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

fn enabled(label: &str, p: &Project, s: &ViewState) -> bool {
    !s.bouncing
        && match label {
            TRACK => p
                .tracks
                .get(p.selected_track)
                .is_some_and(|t| !t.regions.is_empty()),
            _ => p.tracks.iter().any(|t| !t.regions.is_empty()),
        }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply: |label, p, s| open(p, s, (label == TRACK).then_some(p.selected_track)),
    window: Some(WindowId::Bounce),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
