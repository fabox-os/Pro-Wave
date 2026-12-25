//! The commands of the Quick Sampler and of Drum Kit Designer.
use super::Reg;
use crate::instruments::quick_ops;
use crate::instruments::quick_ops::KIT;
use crate::instruments::quick_ops::QUICK;
use crate::keys::command::Command;
use crate::keys::command::Scope;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::ViewState;

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "Quick Sampler", Scope::Global);
    reg.cmd(
        "quick.open",
        "Open Quick Sampler of Selected Track",
        |p, s| {
            if let Some(t) = instrument(p) {
                crate::instruments::open_quick(p, s, t);
            }
        },
    );
    for (n, (id, title, _)) in (0..).zip(QUICK) {
        reg.arg(id, title, run_quick, n);
    }
    let mut reg = Reg::new(out, "Drum Kit Designer", Scope::Global);
    reg.cmd(
        "kit.open",
        "Open Drum Kit Designer of Selected Track",
        |p, s| {
            if let Some(t) = instrument(p) {
                crate::instruments::open_kit(p, s, t);
            }
        },
    );
    for (n, (id, title, _)) in (0..).zip(KIT) {
        reg.arg(id, title, run_kit, n);
    }
}

fn instrument(p: &Project) -> Option<usize> {
    let t = p.selected_track;
    let kind = p.tracks.get(t).map(|t| t.kind);
    (kind == Some(TrackKind::Instrument)).then_some(t)
}

fn run_quick(p: &mut Project, s: &mut ViewState, n: u16) {
    if let Some((_, _, op)) = QUICK.get(usize::from(n)) {
        quick_ops::quick(p, s, *op);
    }
}

fn run_kit(p: &mut Project, s: &mut ViewState, n: u16) {
    if let Some((_, _, op)) = KIT.get(usize::from(n)) {
        quick_ops::kit(p, s, *op);
    }
}
