//! The commands that show and hide the rows of the Mixer's channel strips.
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::mixer::components::Hidden;
use crate::mixer::components::Part;
pub use crate::model::Project;
use crate::ViewState;

const TITLES: [(&str, &str); 12] = [
    ("mixer.row_setting", "Mixer: Show/Hide Setting Row"),
    (
        "mixer.row_gain_reduction",
        "Mixer: Show/Hide Gain Reduction Row",
    ),
    ("mixer.row_eq", "Mixer: Show/Hide EQ Row"),
    ("mixer.row_midi_fx", "Mixer: Show/Hide MIDI FX Row"),
    ("mixer.row_input", "Mixer: Show/Hide Input Row"),
    ("mixer.row_audio_fx", "Mixer: Show/Hide Audio FX Rows"),
    ("mixer.row_sends", "Mixer: Show/Hide Send Rows"),
    ("mixer.row_output", "Mixer: Show/Hide Output Row"),
    ("mixer.row_group", "Mixer: Show/Hide Group Row"),
    ("mixer.row_automation", "Mixer: Show/Hide Automation Row"),
    ("mixer.row_icon", "Mixer: Show/Hide Track Icon Row"),
    ("mixer.row_pan", "Mixer: Show/Hide Pan Knob Row"),
];

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "Mixer", Scope::Global);
    for (n, (id, title)) in (0..).zip(TITLES) {
        reg.arg(id, title, toggle, n);
    }
    reg.cmd(
        "mixer.rows_all",
        "Mixer: Show All Channel Strip Components",
        |_, s| s.mixer.hidden = Hidden::default(),
    );
}

fn toggle(_: &mut Project, s: &mut ViewState, n: u16) {
    if let Some(&part) = Part::ALL.get(usize::from(n)) {
        s.mixer.hidden.toggle(part);
    }
}
