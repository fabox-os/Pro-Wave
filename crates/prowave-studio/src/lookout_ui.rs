//! Lookout, Show Spectrogram (an audio region's right-click menu): a window with the region's
//! spectrogram, time left to right, frequency bottom to top and loudness as colour, so a
//! picture made with Inkwave (Paint Image to Audio) can be seen, and any recording looked into.
//! The spectrum is measured on a worker thread (`prowave_engine::lookout`, Hann frames); the
//! frequency axis (logarithmic or linear), the colours and the range shown are changed at once,
//! from the measurement already made.
use crate::i18n::tr;
use crate::picture::Picture;
use prowave_engine::LookoutMap;
use std::sync::mpsc::Receiver;

/// How levels are coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colors {
    Magma,
    Viridis,
    Grey,
}

impl Colors {
    pub const ALL: [Colors; 3] = [Colors::Magma, Colors::Viridis, Colors::Grey];

    pub fn name(self) -> &'static str {
        match self {
            Colors::Magma => tr("Magma"),
            Colors::Viridis => tr("Viridis"),
            Colors::Grey => tr("Grey"),
        }
    }
}

/// What the picture is drawn with: when one of these changes it is drawn again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub log: bool,
    pub colors: Colors,
    pub range_db: f32,
}

/// The open Lookout window.
pub struct Window {
    pub title: String,
    /// The measurement while it is being made.
    pub pending: Option<Receiver<Result<LookoutMap, String>>>,
    pub map: Option<LookoutMap>,
    pub error: Option<String>,
    pub look: Look,
    pub texture: Option<(Look, Picture)>,
    /// The region's length, known before it is measured.
    pub secs: f64,
}

/// The Lookout window, while one is open.
#[derive(Default)]
pub struct LookoutView {
    pub window: Option<Window>,
}

impl LookoutView {
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }

    pub fn close(&mut self) {
        self.window = None;
    }
}
