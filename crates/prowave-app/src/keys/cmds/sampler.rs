//! The Sampler's commands: its window and views, and its zones and groups.
use super::Reg;
use crate::instruments::sampler_tab as tab;
use crate::instruments::zone_ops::{self, ACTIONS};
use crate::keys::command::{Command, Scope};
use crate::model::{Project, TrackKind};
use crate::UiState;

pub(super) fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "Sampler", Scope::Global);
    reg.cmd("sampler.open", "Open Sampler of Selected Track", open);
    reg.cmd("sampler.mapping", "Sampler: Show Mapping", |_, s| {
        tab(s, 0);
    });
    reg.cmd("sampler.sound", "Sampler: Show Sound", |_, s| tab(s, 1));
    reg.cmd("sampler.modulation", "Sampler: Show Modulation", |_, s| {
        tab(s, 2);
    });
    for (n, (id, title, _)) in (0..).zip(ACTIONS) {
        reg.arg(id, title, run, n);
    }
    reg.cmd(
        "sampler.revert",
        "Revert Sampler Instrument",
        zone_ops::revert,
    );
}

fn run(p: &mut Project, s: &mut UiState, n: u16) {
    if let Some((_, _, action)) = ACTIONS.get(usize::from(n)) {
        zone_ops::edit(p, s, action);
    }
}

fn open(p: &mut Project, s: &mut UiState) {
    let t = p.selected_track;
    let instrument = p
        .tracks
        .get(t)
        .is_some_and(|t| t.kind == TrackKind::Instrument);
    if instrument {
        crate::instruments::open_sampler(p, s, t);
    }
}
