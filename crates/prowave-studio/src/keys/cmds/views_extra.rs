//! View commands: the Piano Roll's note colours, the parts of the track headers and the Flex
//! mode of audio regions.
use super::common::selection;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::model::HeaderPart;
pub use crate::model::Project;
use crate::piano_color::NoteColor;
use crate::ViewState;
use prowave_engine::FlexMode;

/// In the order of [`NoteColor::ALL`].
const COLORS: [(&str, &str); 5] = [
    ("piano.color_velocity", "Color Notes by Velocity"),
    ("piano.color_pitch", "Color Notes by Pitch"),
    ("piano.color_region", "Color Notes by Region Color"),
    ("piano.color_channel", "Color Notes by MIDI Channel"),
    ("piano.color_articulation", "Color Notes by Articulation"),
];

/// In the order of [`HeaderPart::ALL`].
const PARTS: [(&str, &str); 6] = [
    ("track.header_number", "Show/Hide Track Numbers"),
    ("track.header_icon", "Show/Hide Track Header Icons"),
    ("track.header_name", "Show/Hide Track Header Names"),
    ("track.header_buttons", "Show/Hide Track Header Buttons"),
    ("track.header_volume", "Show/Hide Track Header Volume"),
    ("track.header_pan", "Show/Hide Track Header Pan"),
];

/// In the order of [`FlexMode::ALL`].
const FLEX: [(&str, &str); 6] = [
    ("flex.slicing", "Flex Mode: Slicing"),
    ("flex.rhythmic", "Flex Mode: Rhythmic"),
    ("flex.monophonic", "Flex Mode: Monophonic"),
    ("flex.polyphonic", "Flex Mode: Polyphonic"),
    ("flex.speed", "Flex Mode: Speed"),
    ("flex.tempophone", "Flex Mode: Tempophone"),
];

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "Piano Roll", Scope::PianoRoll);
    for (n, (id, title)) in (0..).zip(COLORS) {
        reg.arg(id, title, color_notes, n);
    }
    let mut reg = Reg::new(out, "Tracks", Scope::Global);
    for (n, (id, title)) in (0..).zip(PARTS) {
        reg.arg(id, title, header_part, n);
    }
    let mut reg = Reg::new(out, "Regions", Scope::Tracks);
    for (n, (id, title)) in (0..).zip(FLEX) {
        reg.arg(id, title, flex_mode, n);
    }
}

fn color_notes(_: &mut Project, s: &mut ViewState, n: u16) {
    if let Some(&color) = NoteColor::ALL.get(usize::from(n)) {
        s.piano.extras.color = color;
    }
}

fn header_part(p: &mut Project, _: &mut ViewState, n: u16) {
    let Some(&part) = HeaderPart::ALL.get(usize::from(n)) else {
        return;
    };
    match p.header_hidden.iter().position(|&h| h == part) {
        Some(at) => {
            p.header_hidden.remove(at);
        }
        None => p.header_hidden.push(part),
    }
}

fn flex_mode(p: &mut Project, s: &mut ViewState, n: u16) {
    let Some(&mode) = FlexMode::ALL.get(usize::from(n)) else {
        return;
    };
    for (t, r) in selection(p, s) {
        if p.tracks[t].regions[r].audio.is_some() {
            crate::flex_edit::set_mode(p, t, r, mode);
            p.song_rev += 1;
        }
    }
}
