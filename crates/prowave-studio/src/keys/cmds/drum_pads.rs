//! Drum Machine commands, on the selected pad.
use super::Reg;
use crate::drum_kit::ops;
use crate::keys::command::Command;
use crate::keys::command::Scope;

const GROUP: &str = "Drum Machine";

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    reg.cmd("drum.next_pad", "Select Next Pad", |p, s| {
        ops::select_step(p, s, true);
    });
    reg.cmd("drum.previous_pad", "Select Previous Pad", |p, s| {
        ops::select_step(p, s, false);
    });
    reg.cmd("drum.preview_pad", "Preview Pad", ops::preview);
    reg.cmd("drum.mute_pad", "Mute Pad", |p, s| ops::toggle(p, s, false));
    reg.cmd("drum.solo_pad", "Solo Pad", |p, s| ops::toggle(p, s, true));
    reg.cmd("drum.resample_pad", "Resample Pad", ops::resample);
    reg.cmd("drum.clear_pad", "Clear Pad", ops::clear);
    reg.cmd(
        "drum.group_off",
        "Assign to Exclusive Group: Off",
        |p, s| {
            ops::exclusive_group(p, s, 0);
        },
    );
    reg.numbered(
        "drum.group_",
        "Assign to Exclusive Group: {}",
        1..=8,
        |n| n.to_string(),
        |p, s, n| ops::exclusive_group(p, s, u8::try_from(n).unwrap_or(0)),
    );
}
