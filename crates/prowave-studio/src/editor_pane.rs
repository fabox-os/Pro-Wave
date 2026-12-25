//! The editors of the View and Window menus. View > Show … docks one where the Mixer and the
//! Piano Roll are; Window > … gives the Score Editor and the Step Sequencer a window of their
//! own (Smart Tempo, Aria and Video have their own windows). Each editor's menu entries are in
//! its own module; this one holds what they share: the dock, the windows and which region an
//! editor shows.
use crate::i18n::tr;
pub use crate::model::Project;
use crate::model::Region;
use crate::ViewState;

/// What the bottom panel shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bottom {
    Mixer,
    PianoRoll,
    /// An editor of the View menu (see `editor_pane`).
    Pane(Pane),
}

/// What the bottom panel can show besides the Mixer and the Piano Roll.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    SmartControls,
    Score,
    Steps,
    Session,
    Performers,
    SmartTempo,
    Movie,
    AudioEditor,
}

impl Pane {
    pub fn title(self) -> &'static str {
        match self {
            Pane::SmartControls => tr("Smart Controls"),
            Pane::Score => tr("Score Editor"),
            Pane::Steps => tr("Step Sequencer"),
            Pane::Session => tr("Session Player"),
            Pane::Performers => tr("Performers"),
            Pane::SmartTempo => tr("Smart Tempo Editor"),
            Pane::Movie => tr("Movie"),
            Pane::AudioEditor => tr("Audio Track Editor"),
        }
    }
}

/// Whether `pane` is the one docked.
pub fn docked(s: &ViewState, pane: Pane) -> bool {
    s.bottom == Bottom::Pane(pane)
}

/// Docks `pane`, or hides it when it is already there.
pub fn toggle(s: &mut ViewState, pane: Pane) {
    s.bottom = if docked(s, pane) {
        Bottom::Mixer
    } else {
        Bottom::Pane(pane)
    };
}

/// The Score Editor and Step Sequencer windows, each with its own view (scroll, gesture), so
/// that a window and the docked editor do not move each other.
#[derive(Default)]
pub struct Windows {
    pub score: bool,
    pub steps: bool,
    pub audio: bool,
    pub score_view: crate::score::ScoreView,
    pub step_view: crate::step_editor::StepView,
    /// The floating Piano Roll (Logic: Open Piano Roll) and its view, where an interface has one.
    pub piano: bool,
    pub piano_view: crate::piano_roll::PianoView,
    /// The floating Piano Roll has the keyboard, not the docked one.
    pub piano_focused: bool,
    pub raise: Option<Pane>,
}

/// Opens the window of `pane` (the Score Editor or the Step Sequencer) and brings it to the front.
pub fn open_window(s: &mut ViewState, pane: Pane) {
    match pane {
        Pane::Score => s.editors.score = true,
        Pane::Steps => s.editors.steps = true,
        Pane::AudioEditor => s.editors.audio = true,
        _ => return,
    }
    s.editors.raise = Some(pane);
}

/// The region an editor shows: the selected one when `fits` it, and with nothing selected the
/// first one of the selected track that does.
pub fn region_for(
    p: &Project,
    s: &ViewState,
    fits: impl Fn(&Region) -> bool,
) -> Option<(usize, usize)> {
    if let Some((t, r)) = s.tracks.selected {
        if let Some(region) = p.tracks.get(t).and_then(|tr| tr.regions.get(r)) {
            return fits(region).then_some((t, r));
        }
    }
    let t = p.selected_track.min(p.tracks.len().checked_sub(1)?);
    let r = p.tracks[t].regions.iter().position(fits)?;
    Some((t, r))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
