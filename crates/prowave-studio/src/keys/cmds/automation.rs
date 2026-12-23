//! Automation commands: the modes, the points and what the lanes show.
use super::Reg;
use crate::automation_lanes::LaneKind;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::model::AutoMode;
use crate::model::AutoPoint;
use crate::model::AutoTarget;
pub use crate::model::Project;
use crate::ViewState;

const GROUP: &str = "Automation";
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_CMD: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::COMMAND
};
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL
};
const CTRL_SHIFT_CMD: Modifiers = Modifiers {
    shift: true,
    ..CTRL_CMD
};

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    modes(&mut reg);
    points(&mut reg);
}

fn modes(reg: &mut Reg) {
    reg.cmd(
        "automation.toggle_read",
        "Toggle Selected Tracks Automation Off/Read",
        |p, s| toggle(p, s, AutoMode::Off),
    )
    .mac_key(CTRL_CMD, Key::O);
    reg.cmd(
        "automation.toggle_latch",
        "Toggle Selected Tracks Automation Latch/Read",
        |p, s| toggle(p, s, AutoMode::Latch),
    )
    .mac_key(CTRL_CMD, Key::A);
    reg.cmd(
        "automation.selected_off",
        "Set Selected Tracks to Automation Off",
        |p, s| selected(p, s, AutoMode::Off),
    );
    reg.cmd(
        "automation.selected_read",
        "Set Selected Tracks to Automation Read",
        |p, s| selected(p, s, AutoMode::Read),
    );
    reg.cmd(
        "automation.selected_touch",
        "Set Selected Tracks to Automation Touch",
        |p, s| selected(p, s, AutoMode::Touch),
    );
    reg.cmd(
        "automation.selected_latch",
        "Set Selected Tracks to Automation Latch",
        |p, s| selected(p, s, AutoMode::Latch),
    );
    reg.cmd(
        "automation.selected_write",
        "Set Selected Tracks to Automation Write",
        |p, s| selected(p, s, AutoMode::Write),
    );
    reg.cmd(
        "automation.all_off",
        "Set All Tracks to Automation Off",
        |p, _| {
            all(p, AutoMode::Off);
        },
    )
    .mac_key(CTRL_SHIFT_CMD, Key::O);
    reg.cmd(
        "automation.all_read",
        "Set All Tracks to Automation Read",
        |p, _| {
            all(p, AutoMode::Read);
        },
    )
    .mac_key(CTRL_SHIFT_CMD, Key::R);
    reg.cmd(
        "automation.all_touch",
        "Set All Tracks to Automation Touch",
        |p, _| {
            all(p, AutoMode::Touch);
        },
    )
    .mac_key(CTRL_SHIFT_CMD, Key::T);
    reg.cmd(
        "automation.all_latch",
        "Set All Tracks to Automation Latch",
        |p, _| {
            all(p, AutoMode::Latch);
        },
    )
    .mac_key(CTRL_SHIFT_CMD, Key::L);
    reg.cmd(
        "automation.all_write",
        "Set All Tracks to Automation Write",
        |p, _| {
            all(p, AutoMode::Write);
        },
    );
    reg.cmd(
        "automation.cycle_parameters",
        "Automation: Cycle Through Used Parameters",
        cycle_parameters,
    )
    .mac_key(Modifiers::COMMAND, Key::Y);
    reg.cmd(
        "automation.display_off",
        "Automation: Display Off",
        |_, s| {
            s.auto_lanes.shown = None;
        },
    )
    .key(
        Modifiers {
            shift: true,
            ..Modifiers::COMMAND
        },
        Key::Y,
    );
    reg.cmd(
        "automation.show_volume",
        "Automation: Show Volume",
        |p, s| {
            show(p, s, AutoTarget::Volume);
        },
    );
    reg.cmd("automation.show_pan", "Automation: Show Pan", |p, s| {
        show(p, s, AutoTarget::Pan);
    });
}

fn points(reg: &mut Reg) {
    reg.cmd(
        "automation.every_border_1",
        "Create 1 Track Automation Point at Every Region Border",
        |p, s| every_border(p, s, false),
    )
    .mac_key(CTRL_CMD, Key::Num1);
    reg.cmd(
        "automation.every_border_2",
        "Create 2 Track Automation Points at Every Region Border",
        |p, s| every_border(p, s, true),
    )
    .mac_key(CTRL_CMD, Key::Num2);
    reg.cmd(
        "automation.delete_redundant",
        "Delete Redundant Automation Points",
        |p, s| lanes(p, s, delete_redundant),
    )
    .mac_key(CTRL, Key::Delete);
    reg.cmd(
        "automation.delete_visible",
        "Delete Visible Automation on Selected Track",
        |p, s| {
            for t in s.tracks.selected_tracks(p) {
                let shown = p.tracks[t].auto.shown;
                p.tracks[t].auto.lane_mut(shown).clear();
                p.tracks[t].auto.prune();
            }
        },
    )
    .mac_key(CTRL_CMD, Key::Delete);
    reg.cmd(
        "automation.delete_all",
        "Delete All Automation on Selected Track",
        |p, s| {
            for t in s.tracks.selected_tracks(p) {
                let auto = &mut p.tracks[t].auto;
                auto.volume.clear();
                auto.pan.clear();
                auto.fx.clear();
                auto.sends.clear();
            }
        },
    )
    .mac_key(CTRL_SHIFT_CMD, Key::Delete);
    reg.cmd(
        "automation.delete_orphaned",
        "Delete Orphaned Automation on Selected Track",
        delete_orphaned,
    )
    .mac_key(CTRL_SHIFT, Key::Delete);
    reg.cmd(
        "automation.select_all",
        "Select All Automation of the Shown Parameter",
        |p, s| {
            let t = p.selected_track;
            s.auto_lanes
                .selection
                .set_range(Some(((t, None), 0.0, f64::MAX)));
            s.auto_lanes.shown = Some(LaneKind::Track);
        },
    );
    reg.cmd("automation.up", "Nudge Automation Up 1 Step", |p, s| {
        nudge_values(p, s, 1.0);
    })
    .repeats();
    reg.cmd("automation.down", "Nudge Automation Down 1 Step", |p, s| {
        nudge_values(p, s, -1.0);
    })
    .repeats();
    reg.cmd(
        "automation.up_10",
        "Nudge Automation Up 10 Steps",
        |p, s| {
            nudge_values(p, s, 10.0);
        },
    )
    .repeats();
    reg.cmd(
        "automation.down_10",
        "Nudge Automation Down 10 Steps",
        |p, s| {
            nudge_values(p, s, -10.0);
        },
    )
    .repeats();
}

fn selected(p: &mut Project, s: &mut ViewState, mode: AutoMode) {
    let beat = p.position_beats;
    for t in s.tracks.selected_tracks(p) {
        crate::automation::set_mode(&mut p.tracks[t], mode, beat);
    }
}

fn all(p: &mut Project, mode: AutoMode) {
    let beat = p.position_beats;
    for t in &mut p.tracks {
        crate::automation::set_mode(t, mode, beat);
    }
}

/// Between `other` and Read, going by the focused track.
fn toggle(p: &mut Project, s: &mut ViewState, other: AutoMode) {
    let now = p.tracks.get(p.selected_track).map(|t| t.auto.mode);
    let to = if now == Some(other) {
        AutoMode::Read
    } else {
        other
    };
    selected(p, s, to);
}

/// Shows the next parameter the selected track automates.
fn cycle_parameters(p: &mut Project, s: &mut ViewState) {
    let Some(t) = p.tracks.get_mut(p.selected_track) else {
        return;
    };
    let used: Vec<AutoTarget> = t
        .auto
        .lanes()
        .filter(|(_, points)| !points.is_empty())
        .map(|(target, _)| target)
        .collect();
    let next = match used.iter().position(|&x| x == t.auto.shown) {
        Some(i) => used.get((i + 1) % used.len()),
        None => used.first(),
    };
    if let Some(&next) = next {
        t.auto.shown = next;
        s.auto_lanes.shown = Some(LaneKind::Track);
    }
}

fn show(p: &mut Project, s: &mut ViewState, target: AutoTarget) {
    for t in s.tracks.selected_tracks(p) {
        p.tracks[t].auto.shown = target;
    }
    s.auto_lanes.shown = Some(LaneKind::Track);
}

fn every_border(p: &mut Project, s: &mut ViewState, pairs: bool) {
    let regions: Vec<(usize, usize)> = s
        .tracks
        .selected_tracks(p)
        .into_iter()
        .flat_map(|t| (0..p.tracks[t].regions.len()).map(move |r| (t, r)))
        .collect();
    crate::automation_menu::create_points_at(p, s, &regions, pairs);
}

/// Runs `change` on every lane of the selected tracks.
fn lanes(p: &mut Project, s: &mut ViewState, change: fn(&mut Vec<AutoPoint>)) {
    for t in s.tracks.selected_tracks(p) {
        let targets: Vec<AutoTarget> = p.tracks[t].auto.lanes().map(|x| x.0).collect();
        for target in targets {
            change(p.tracks[t].auto.lane_mut(target));
        }
        p.tracks[t].auto.prune();
    }
}

/// A point between two of the same value, on a straight stretch, changes nothing.
fn delete_redundant(points: &mut Vec<AutoPoint>) {
    let mut i = 1;
    while i + 1 < points.len() {
        let value = points[i].value;
        if points[i - 1].value == value && points[i + 1].value == value {
            points.remove(i);
        } else {
            i += 1;
        }
    }
}

/// Deletes the points that lie under no region of their track.
fn delete_orphaned(p: &mut Project, s: &mut ViewState) {
    for t in s.tracks.selected_tracks(p) {
        let spans: Vec<(f64, f64)> = p.tracks[t]
            .regions
            .iter()
            .map(|r| (p.region_start_beats(r), p.region_end_beats(r)))
            .collect();
        let targets: Vec<AutoTarget> = p.tracks[t].auto.lanes().map(|x| x.0).collect();
        for target in targets {
            p.tracks[t].auto.lane_mut(target).retain(|x| {
                spans
                    .iter()
                    .any(|&(a, b)| x.beat >= a - 1e-6 && x.beat <= b + 1e-6)
            });
        }
        p.tracks[t].auto.prune();
    }
}

/// Moves the selected automation points `steps` of 127 up.
fn nudge_values(p: &mut Project, s: &mut ViewState, steps: f32) {
    let Some(((t, region), from, to)) = s.auto_lanes.selection.range() else {
        s.status = Some(crate::i18n::tr("Select automation first").into());
        return;
    };
    let Some(track) = p.tracks.get_mut(t) else {
        return;
    };
    let target = track.auto.shown;
    let points = match region {
        None => track.auto.lane_mut(target),
        Some(r) => match track.regions.get_mut(r) {
            Some(r) => r.auto.lane_mut(target),
            None => return,
        },
    };
    for x in points.iter_mut() {
        if x.beat >= from && x.beat <= to {
            let frac = crate::automation::frac_of(target, x.value) + steps / 127.0;
            x.value = crate::automation::value_of(target, frac.clamp(0.0, 1.0));
        }
    }
}
