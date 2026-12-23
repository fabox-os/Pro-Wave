//! Marker commands.
use super::common::selection;
use super::naming::ask;
use super::naming::What;
use super::transport::selected_span;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::ViewState;

const GROUP: &str = "Markers";
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const ALT_SHIFT: Modifiers = Modifiers { shift: true, ..ALT };
const CTRL_ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::CTRL
};

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    reg.cmd(
        "marker.create_unrounded",
        "Create Marker Without Rounding",
        |p, _| {
            p.add_marker(p.position_beats);
        },
    )
    .mac_key(CTRL_ALT, Key::Quote);
    reg.cmd(
        "marker.create_for_selection",
        "Create Marker for Region Selection",
        for_selection,
    )
    .key(ALT_SHIFT, Key::Quote);
    reg.cmd("marker.rename", "Rename Marker", |p, s| {
        if let Some(i) = p.marker_at(p.position_beats) {
            ask(s, What::Marker(i), p.markers[i].name.clone());
        }
    })
    .key(SHIFT, Key::Quote);
    reg.cmd("marker.go_number", "Go to Marker Number", |_, s| {
        ask(s, What::MarkerNumber, "");
    })
    .key(ALT, Key::Slash);
    reg.numbered(
        "marker.go_",
        "Go to Marker Number {}",
        1..=19,
        |n| n.to_string(),
        |p, _, n| {
            if let Some(m) = p.markers.get(usize::from(n) - 1) {
                p.position_beats = m.beat;
            }
        },
    );
    locator_commands(&mut reg);
    reg.cmd(
        "marker.move_to_playhead",
        "Move Marker to Playhead",
        |p, _| {
            move_to_playhead(p);
        },
    );
    reg.cmd("marker.delete_all", "Delete All Markers", |p, _| {
        p.markers.clear();
    });
    reg.cmd("marker.open_list", "Open Marker List", |_, s| {
        s.show_lists = true;
        s.lists.tab = crate::event_list::ListTab::Markers;
    });
    reg.cmd(
        "marker.from_arrangement",
        "Create Markers from Arrangement Markers",
        from_arrangement,
    );
    reg.cmd(
        "marker.name_from_region",
        "Name Marker by Region",
        name_from_region,
    );
}

fn locator_commands(reg: &mut Reg) {
    reg.cmd(
        "marker.locators",
        "Set Locators by Marker and Enable Cycle",
        |p, _| locate(p, p.marker_at(p.position_beats)),
    )
    .mac_key(CTRL_ALT, Key::C);
    reg.cmd(
        "marker.locators_previous",
        "Set Locators by Previous Marker and Enable Cycle",
        |p, _| locate(p, marker_beside(p, false)),
    )
    .mac_key(CTRL_ALT, Key::Comma)
    .repeats();
    reg.cmd(
        "marker.locators_next",
        "Set Locators by Next Marker and Enable Cycle",
        |p, _| locate(p, marker_beside(p, true)),
    )
    .mac_key(CTRL_ALT, Key::Period)
    .repeats();
    reg.cmd(
        "marker.go_previous_locators",
        "Go to Previous Marker and Set Locators",
        |p, _| go_and_locate(p, false),
    )
    .repeats();
    reg.cmd(
        "marker.go_next_locators",
        "Go to Next Marker and Set Locators",
        |p, _| go_and_locate(p, true),
    )
    .repeats();
}

/// The marker after (or before) the one the cycle starts at.
fn marker_beside(p: &Project, forward: bool) -> Option<usize> {
    let from = if p.cycle {
        p.cycle_start
    } else {
        p.position_beats
    };
    if forward {
        p.markers.iter().position(|m| m.beat > from + 1e-6)
    } else {
        p.markers.iter().rposition(|m| m.beat < from - 1e-6)
    }
}

/// The cycle covers marker `i`: up to the next marker, or to the end of the song's regions.
fn locate(p: &mut Project, i: Option<usize>) {
    let Some((i, start)) = i.and_then(|i| Some((i, p.markers.get(i)?.beat))) else {
        return;
    };
    let end = p.markers.get(i + 1).map_or_else(
        || {
            let last = p
                .tracks
                .iter()
                .flat_map(|t| &t.regions)
                .map(|r| p.region_end_beats(r))
                .fold(0.0, f64::max);
            last.max(start + p.bar_len_at(start))
        },
        |m| m.beat,
    );
    (p.cycle_start, p.cycle_end, p.cycle) = (start, end, true);
}

fn go_and_locate(p: &mut Project, forward: bool) {
    let next = if forward {
        p.next_marker(p.position_beats)
    } else {
        p.previous_marker(p.position_beats)
    };
    if let Some(beat) = next {
        p.position_beats = beat;
        locate(p, p.marker_at(beat));
    }
}

/// A marker at the start of the selection, named after its first region.
fn for_selection(p: &mut Project, s: &mut ViewState) {
    let Some((start, _)) = selected_span(p, s) else {
        return;
    };
    let name = selection(p, s)
        .into_iter()
        .map(|(t, r)| &p.tracks[t].regions[r])
        .find(|r| (p.region_start_beats(r) - start).abs() < 1e-6)
        .map(|r| r.name.clone());
    let i = p.add_marker(start);
    if let Some(name) = name {
        p.markers[i].name = name;
    }
}

/// The marker the playhead is in (else the next one) starts at the playhead.
fn move_to_playhead(p: &mut Project) {
    let at = p.position_beats;
    let Some(i) = p
        .marker_at(at)
        .or_else(|| (!p.markers.is_empty()).then_some(0))
    else {
        return;
    };
    p.markers[i].beat = at.max(0.0);
    p.tidy_markers();
}

fn from_arrangement(p: &mut Project, _: &mut ViewState) {
    let sections: Vec<(f64, String)> = p
        .arrangement
        .iter()
        .map(|x| (p.bar_to_beats(f64::from(x.start_bar)), x.name.clone()))
        .collect();
    for (beat, name) in sections {
        let i = p.add_marker(beat);
        p.markers[i].name = name;
    }
}

fn name_from_region(p: &mut Project, s: &mut ViewState) {
    let Some(i) = p.marker_at(p.position_beats) else {
        return;
    };
    if let Some(&(t, r)) = selection(p, s).first() {
        p.markers[i].name = p.tracks[t].regions[r].name.clone();
    }
}
