//! The windows and views the egui app has that the shell cannot show yet. A command that opens
//! one says so in the status line, and the window is closed again: nothing is left open unseen,
//! and nothing happens silently.

use prowave_document::i18n::{tr, trf};
use prowave_studio::editor_pane::Pane;
use prowave_studio::{Bottom, ViewState};

/// A window or view: whether the view state asks for it, and how to take the request back.
struct Gap {
    name: &'static str,
    open: fn(&ViewState) -> bool,
    close: fn(&mut ViewState),
}

macro_rules! flag {
    ($name:literal, $($field:ident).+) => {
        Gap {
            name: $name,
            open: |s| s.$($field).+,
            close: |s| s.$($field).+ = false,
        }
    };
}

macro_rules! option {
    ($name:literal, $($field:ident).+) => {
        Gap {
            name: $name,
            open: |s| s.$($field).+.is_some(),
            close: |s| s.$($field).+ = None,
        }
    };
}

macro_rules! gap {
    ($name:literal, $open:expr, $close:expr) => {
        Gap {
            name: $name,
            open: $open,
            close: $close,
        }
    };
}

const GAPS: &[Gap] = &[
    flag!("Undo History", show_undo_history),
    option!("Drum Machine", show_drum_machine),
    option!("Deepwater", show_deepwater),
    option!("Sampler", instruments.sampler),
    option!("Quick Sampler", instruments.quick),
    option!("Drum Kit Designer", instruments.kit),
    flag!("Lantern", lantern.open),
    flag!("Tidegauge", tidegauge.open),
    flag!("Capstone", capstone.open),
    gap!("Musical Typing", |s| s.typing.open, |s| {
        s.typing.open = false;
        s.typing.release_all();
    }),
    flag!("Ripplegrid", ripple.open),
    flag!("Aria", aria.open),
    gap!("Spectrogram", |s| s.lookout.is_open(), |s| s
        .lookout
        .close()),
    option!("Stem Splitter", stems.target),
    flag!("Mastering", mastering.open),
    flag!("Video", movie.window),
    option!("Video", movie.ask),
    option!("Inkwave", inkwave.dialog),
    flag!("Inkwave", inkwave.pick),
    flag!("Web Remote", remote.open),
    flag!("Live Loops", live.open),
];

/// Takes back every request for something the shell cannot show and says in the status line
/// what the first was. Rename Track is taken in the header before this.
pub(super) fn report(s: &mut ViewState) {
    let mut named = None;
    for gap in GAPS {
        if (gap.open)(s) {
            (gap.close)(s);
            named.get_or_insert(gap.name);
        }
    }
    // An editor docked in the bottom pane that is not ported.
    match s.bottom {
        Bottom::Pane(
            Pane::SmartControls
            | Pane::Score
            | Pane::Steps
            | Pane::Session
            | Pane::Performers
            | Pane::SmartTempo
            | Pane::AudioEditor,
        )
        | Bottom::Mixer
        | Bottom::PianoRoll => {}
        Bottom::Pane(pane) => {
            s.bottom = Bottom::Mixer;
            named.get_or_insert(pane.title());
        }
    }
    if let Some(name) = named {
        s.status = Some(trf("{} is not available in this version yet", &[&tr(name)]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_session_asks_for_nothing_the_shell_lacks() {
        let mut s = ViewState::new();
        for gap in GAPS {
            assert!(!(gap.open)(&s), "{}", gap.name);
        }
        report(&mut s);
        assert_eq!(s.status, None);
    }

    #[test]
    fn a_window_asked_for_is_taken_back_and_named() {
        let mut s = ViewState::new();
        s.show_undo_history = true;
        s.bottom = Bottom::Pane(Pane::Movie);
        report(&mut s);
        assert!(!s.show_undo_history);
        assert_eq!(s.bottom, Bottom::Mixer);
        assert_eq!(
            s.status.as_deref(),
            Some("Undo History is not available in this version yet")
        );
    }
}
