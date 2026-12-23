//! Step Editor commands (the lanes of a MIDI region).
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::step_lanes::ops;

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "Step Editor", Scope::Global);
    reg.cmd("lanes.create", "Create Lane", ops::create_lane);
    reg.cmd("lanes.delete", "Delete Lane", ops::delete_lane);
    reg.cmd("lanes.copy", "Copy Lane", ops::copy_lane);
    reg.cmd("lanes.paste", "Paste Lane", ops::paste_lane);
    reg.cmd(
        "lanes.auto_define",
        "Toggle Auto Define",
        ops::toggle_auto_define,
    );
    reg.cmd("lanes.next", "Select Next Lane", |p, s| {
        ops::step_lane(p, s, true);
    })
    .repeats();
    reg.cmd("lanes.previous", "Select Previous Lane", |p, s| {
        ops::step_lane(p, s, false);
    })
    .repeats();
}
