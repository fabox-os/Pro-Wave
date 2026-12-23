//! File > Print: the arrangement and the selected track's score as a PDF, laid out on the paper
//! of File > Page Setup…, to keep or to hand to the system's printing (`lp` on macOS and Linux,
//! the "Print" verb on Windows).
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use std::sync::mpsc::Receiver;

const LABELS: &[&str] = &["Print"];

#[derive(Default)]
pub struct State {
    pub dialog: Option<Parts>,
    /// The system's print command, running.
    pub sending: Option<Receiver<Result<(), String>>>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.dialog.is_some() || self.sending.is_some()
    }
}

/// What to print.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Parts {
    pub arrangement: bool,
    pub score: bool,
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| {
        s.file_menu.print.dialog = Some(Parts {
            arrangement: true,
            score: false,
        });
    },
    window: Some(WindowId::PrintProject),
    ..Feature::NONE
};
