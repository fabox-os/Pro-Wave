//! Window > Aria: the window of [`crate::aria_track`], which writes the words and shapes the
//! voice of the selected Aria region.
use crate::aria_voice::AriaVoice;
use crate::i18n::tr;
use crate::menu_features::Feature;

const LABELS: &[&str] = &["Aria"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| s.aria.open = true,
    ..Feature::NONE
};

/// A slider of the voice: its name (not yet translated), what it moves, its range and unit.
pub type VoiceRow = (
    &'static str,
    fn(&mut AriaVoice) -> &mut f32,
    f32,
    f32,
    &'static str,
);

pub const VOICE_ROWS: [VoiceRow; 7] = [
    ("Female", |v| &mut v.female, 0.0, 100.0, " %"),
    ("Child", |v| &mut v.child, 0.0, 100.0, " %"),
    (
        "Vibrato Depth",
        |v| &mut v.vibrato_depth,
        0.0,
        100.0,
        " cents",
    ),
    ("Vibrato Rate", |v| &mut v.vibrato_rate, 3.0, 9.0, " Hz"),
    ("Breathiness", |v| &mut v.breathiness, 0.0, 100.0, " %"),
    ("Brightness", |v| &mut v.brightness, 0.0, 100.0, " %"),
    ("Ring", |v| &mut v.ring, 0.0, 100.0, " %"),
];

/// What the window says under the voice.
pub fn state_text(singing: bool, notes: usize) -> &'static str {
    if singing {
        tr("Singing…")
    } else if notes == 0 {
        tr("No notes yet: draw some in the Piano Roll.")
    } else {
        tr("Ready")
    }
}

#[cfg(test)]
mod tests {
    use crate::model::Project;
    use crate::ViewState;

    #[test]
    fn the_window_entry_opens_the_aria_window() {
        let mut p = Project::demo();
        let mut s = ViewState::new();
        assert!(crate::menus::enabled("Aria", &p, &s));
        crate::menus::apply("Aria", &mut p, &mut s);
        assert!(s.aria.open);
    }
}
