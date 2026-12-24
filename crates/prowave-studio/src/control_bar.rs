//! What the buttons of the control bar do that is more than a menu entry or a flag, and the
//! display modes of its LCD. Both interfaces draw the bar; what a button does is written here.

use std::path::PathBuf;

use crate::editor_pane::{self, Pane};
use crate::model::Project;
use crate::{Bottom, ViewState};

/// Whether the region chosen in the Tracks area holds audio: its editor is the Audio Track
/// Editor, that of the others the Piano Roll.
fn audio_chosen(p: &Project, s: &ViewState) -> bool {
    s.tracks.selected.is_some_and(|(t, r)| {
        p.tracks
            .get(t)
            .and_then(|t| t.regions.get(r))
            .is_some_and(|r| r.audio.is_some())
    })
}

/// Whether the Editors button is lit: an editor is in the bottom pane.
pub fn editors_on(s: &ViewState) -> bool {
    s.bottom == Bottom::PianoRoll || editor_pane::docked(s, Pane::AudioEditor)
}

/// The Editors button: the editor of the region chosen, or back to the Mixer's place.
pub fn toggle_editors(p: &Project, s: &mut ViewState) {
    s.bottom = if editors_on(s) {
        Bottom::Mixer
    } else if audio_chosen(p, s) {
        Bottom::Pane(Pane::AudioEditor)
    } else {
        Bottom::PianoRoll
    };
}

pub fn mixer_on(s: &ViewState) -> bool {
    s.show_mixer && s.bottom == Bottom::Mixer
}

/// The Mixer button: shows the Mixer, in place of an editor if one is up, or hides it.
pub fn toggle_mixer(s: &mut ViewState) {
    s.show_mixer = !mixer_on(s);
    s.bottom = Bottom::Mixer;
}

pub fn smart_controls_on(s: &ViewState) -> bool {
    editor_pane::docked(s, Pane::SmartControls)
}

/// The Smart Controls button; with Option it switches the menus between dark and light.
pub fn smart_controls_click(s: &mut ViewState, option: bool) {
    if option {
        s.light_menus = !s.light_menus;
    } else {
        editor_pane::toggle(s, Pane::SmartControls);
    }
}

/// The Low Latency Mode button, which is remembered.
pub fn toggle_low_latency(s: &mut ViewState) {
    s.low_latency.on = !s.low_latency.on;
    s.low_latency.save();
}

/// What the LCD shows (Logic: the pop-up menu at its right end).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LcdMode {
    BeatsAndProject,
    BeatsAndTime,
    Beats,
    Time,
    /// Position in both formats, locators, tempo, signature, MIDI activity and the loads: what
    /// the egui app shows.
    #[default]
    Custom,
}

impl LcdMode {
    /// In the order of Logic's menu.
    pub const ALL: [LcdMode; 5] = [
        LcdMode::BeatsAndProject,
        LcdMode::BeatsAndTime,
        LcdMode::Beats,
        LcdMode::Time,
        LcdMode::Custom,
    ];

    /// Its name in English, as Logic's menu has it.
    pub fn name(self) -> &'static str {
        match self {
            LcdMode::BeatsAndProject => "Beats & Project",
            LcdMode::BeatsAndTime => "Beats & Time",
            LcdMode::Beats => "Beats",
            LcdMode::Time => "Time",
            LcdMode::Custom => "Custom",
        }
    }

    /// The mode kept in `text`; the default when it names none.
    pub fn from_text(text: &str) -> Self {
        let text = text.trim();
        LcdMode::ALL
            .into_iter()
            .find(|mode| mode.name() == text)
            .unwrap_or_default()
    }

    /// The mode as it was left.
    pub fn load() -> Self {
        lcd_file()
            .and_then(|f| crate::settings_store::read(&f, 256).ok())
            .map_or_else(LcdMode::default, |text| LcdMode::from_text(&text))
    }

    /// Best effort. Tests write nothing.
    pub fn save(self) {
        if cfg!(any(test, feature = "test-support")) {
            return;
        }
        let Some(file) = lcd_file() else { return };
        if let Err(e) = crate::settings_store::write(&file, &format!("{}\n", self.name())) {
            tracing::warn!("could not save the display mode of the LCD: {e}");
        }
    }
}

fn lcd_file() -> Option<PathBuf> {
    crate::settings_store::file("lcd.txt")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_editors_button_opens_the_editor_of_the_region_chosen_and_closes_it() {
        let (mut p, mut s) = (Project::empty(), ViewState::new());
        toggle_editors(&p, &mut s);
        assert_eq!(s.bottom, Bottom::PianoRoll);
        assert!(editors_on(&s));
        toggle_editors(&p, &mut s);
        assert_eq!(s.bottom, Bottom::Mixer);

        let t = p.add_track(crate::model::TrackKind::Instrument);
        let r = p.add_midi_region(t, 0.0, 1.0).unwrap();
        s.tracks.selected = Some((t, r));
        toggle_editors(&p, &mut s);
        assert_eq!(s.bottom, Bottom::PianoRoll);
    }

    #[test]
    fn the_mixer_button_takes_the_pane_back_from_an_editor() {
        let mut s = ViewState::new();
        assert!(mixer_on(&s));
        toggle_mixer(&mut s);
        assert!(!mixer_on(&s) && !s.show_mixer);
        s.bottom = Bottom::PianoRoll;
        s.show_mixer = true;
        toggle_mixer(&mut s);
        assert!(mixer_on(&s));
    }

    #[test]
    fn option_on_smart_controls_switches_the_menus_and_leaves_the_pane() {
        let mut s = ViewState::new();
        smart_controls_click(&mut s, true);
        assert!(s.light_menus && !smart_controls_on(&s));
        smart_controls_click(&mut s, false);
        assert!(s.light_menus && smart_controls_on(&s));
    }

    #[test]
    fn a_display_mode_is_read_back_and_nonsense_is_the_default() {
        for mode in LcdMode::ALL {
            assert_eq!(LcdMode::from_text(&format!("{}\n", mode.name())), mode);
        }
        assert_eq!(LcdMode::from_text("nonsense"), LcdMode::Custom);
    }
}
