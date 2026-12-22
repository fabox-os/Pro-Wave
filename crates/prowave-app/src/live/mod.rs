//! Live Loops (Logic Pro equivalent): a grid of loops beside the tracks, a row for each track and
//! a column for each scene. A cell starts and stops on the musical grid, the performance can be
//! written to the Tracks area, and the Remix FX pads play with the mix. The loops themselves are
//! played by the engine's launcher (`prowave_engine::live`).
//!
//! View > Show Live Loops.
mod add;
pub(crate) mod cells;
pub(crate) mod clips;
pub(crate) mod control;
pub(crate) mod doc;
mod feed;
mod pads;
mod record;
mod window;

use crate::menu_features::Feature;
use crate::model::{Project, Region};
use egui::{Key, KeyboardShortcut, Modifiers};

/// The most scenes a grid has.
pub const MAX_SCENES: u8 = 64;

/// How a cell plays when it is clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// A click starts it, another stops it.
    #[default]
    StartStop,
    /// It plays while the mouse button is held.
    Momentary,
    /// It plays once.
    OneShot,
    /// Every click starts it again from the beginning.
    Retrigger,
}

impl Mode {
    pub const ALL: [Mode; 4] = [
        Mode::StartStop,
        Mode::Momentary,
        Mode::OneShot,
        Mode::Retrigger,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Mode::StartStop => "Start/Stop",
            Mode::Momentary => "Momentary",
            Mode::OneShot => "One Shot",
            Mode::Retrigger => "Retrigger",
        }
    }
}

/// When a cell starts and stops: on the next point of this grid.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Quantize {
    Off,
    Sixteenth,
    Eighth,
    Quarter,
    Half,
    #[default]
    Bar,
    TwoBars,
    FourBars,
}

impl Quantize {
    pub const ALL: [Quantize; 8] = [
        Quantize::Off,
        Quantize::Sixteenth,
        Quantize::Eighth,
        Quantize::Quarter,
        Quantize::Half,
        Quantize::Bar,
        Quantize::TwoBars,
        Quantize::FourBars,
    ];

    /// The name in the interface's language (note values need no translation).
    pub fn shown(self) -> &'static str {
        match self {
            Quantize::Off | Quantize::Bar | Quantize::TwoBars | Quantize::FourBars => {
                crate::i18n::tr(self.label())
            }
            _ => self.label(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Quantize::Off => "Off",
            Quantize::Sixteenth => "1/16",
            Quantize::Eighth => "1/8",
            Quantize::Quarter => "1/4",
            Quantize::Half => "1/2",
            Quantize::Bar => "1 Bar",
            Quantize::TwoBars => "2 Bars",
            Quantize::FourBars => "4 Bars",
        }
    }

    /// The first point of the grid at or after `beat`.
    pub fn next(self, p: &Project, beat: f64) -> f64 {
        const EPS: f64 = 1e-6;
        let notes = |step: f64| ((beat / step - EPS).ceil() * step).max(0.0);
        let bars = |every: f64| {
            let bar = (p.beats_to_bar(beat) / every - EPS).ceil() * every;
            p.bar_to_beats(bar.max(0.0))
        };
        match self {
            Quantize::Off => beat,
            Quantize::Sixteenth => notes(0.25),
            Quantize::Eighth => notes(0.5),
            Quantize::Quarter => notes(1.0),
            Quantize::Half => notes(2.0),
            Quantize::Bar => bars(1.0),
            Quantize::TwoBars => bars(2.0),
            Quantize::FourBars => bars(4.0),
        }
    }
}

/// One loop of the grid.
#[derive(Clone)]
pub struct LiveCell {
    /// What it plays. Its place in the song means nothing.
    pub region: Region,
    pub mode: Mode,
    /// The length of the loop in beats.
    pub beats: f64,
}

/// A track's row: its cells by scene.
pub type Cells = Vec<Option<Box<LiveCell>>>;

/// The grid's settings, kept with the project.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub quantize: Quantize,
    pub scenes: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            quantize: Quantize::Bar,
            scenes: 8,
        }
    }
}

/// The cell of `track` in `scene`.
pub fn cell(p: &Project, track: usize, scene: u8) -> Option<&LiveCell> {
    p.tracks
        .get(track)?
        .live
        .get(usize::from(scene))?
        .as_deref()
}

/// Puts `cell` (or nothing) in `scene` of `track`.
pub fn set_cell(p: &mut Project, track: usize, scene: u8, cell: Option<LiveCell>) {
    let Some(t) = p.tracks.get_mut(track) else {
        return;
    };
    if scene >= MAX_SCENES {
        return;
    }
    let at = usize::from(scene);
    if t.live.len() <= at {
        t.live.resize_with(at + 1, || None);
    }
    t.live[at] = cell.map(Box::new);
    while t.live.last().is_some_and(Option::is_none) {
        t.live.pop();
    }
}

pub(crate) use feed::drive;

/// The texts the grid translates from its tables.
#[cfg(test)]
pub(crate) fn all_texts() -> impl Iterator<Item = &'static str> {
    let words = [
        Quantize::Off,
        Quantize::Bar,
        Quantize::TwoBars,
        Quantize::FourBars,
    ];
    Mode::ALL
        .into_iter()
        .map(Mode::label)
        .chain(words.into_iter().map(Quantize::label))
        .chain(pads::NAMES)
}

const LABELS: &[&str] = &["Show Live Loops"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.live.open,
    apply: |_, _, s| s.live.open = !s.live.open,
    // Logic's key command for showing Live Loops.
    shortcut: |_| Some(KeyboardShortcut::new(Modifiers::ALT, Key::L)),
    show: window::show,
    ..Feature::NONE
};

#[cfg(test)]
mod tests;
