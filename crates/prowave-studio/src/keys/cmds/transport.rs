//! Transport, locator, punch and solo commands.
use super::common::selection;
use super::common::span;
use super::common::transient_beats;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::ViewState;

const GROUP: &str = "Transport";
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const CMD: Modifiers = Modifiers::COMMAND;
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL
};
const CTRL_ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ctrl: true,
    ..CMD
};
const CTRL_ALT_SHIFT_CMD: Modifiers = Modifiers {
    shift: true,
    ..CTRL_ALT_CMD
};
const ALT_SHIFT_CMD: Modifiers = Modifiers {
    alt: true,
    shift: true,
    ..CMD
};

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    reg.cmd("transport.pause", "Pause", |p, _| p.playing = false);
    reg.cmd(
        "transport.play_left_edge",
        "Play from Left Window Edge",
        play_left_edge,
    );
    reg.cmd(
        "transport.play_selection",
        "Play from Selection",
        play_selection,
    )
    .key(SHIFT, Key::Space);
    reg.cmd(
        "transport.selection_start",
        "Go to Selection Start",
        |p, s| {
            if let Some((start, _)) = selected_span(p, s) {
                p.position_beats = start;
            }
        },
    )
    .mac_key(CTRL, Key::Home);
    reg.cmd("transport.selection_end", "Go to Selection End", |p, s| {
        if let Some((_, end)) = selected_span(p, s) {
            p.position_beats = end;
        }
    })
    .mac_key(CTRL, Key::End);
    reg.cmd(
        "transport.last_region_end",
        "Go to End of Last Region",
        end_of_last_region,
    )
    .key(ALT, Key::Enter);
    reg.cmd(
        "transport.forward_transient",
        "Forward by Transient",
        |p, s| step_transient(p, s, true),
    )
    .mac_key(CTRL, Key::Period)
    .repeats();
    reg.cmd(
        "transport.rewind_transient",
        "Rewind by Transient",
        |p, s| step_transient(p, s, false),
    )
    .mac_key(CTRL, Key::Comma)
    .repeats();
    cycle_commands(&mut reg);
    solo_commands(&mut reg);
}

fn cycle_commands(reg: &mut Reg) {
    reg.cmd("transport.double_cycle", "Double Cycle Length", |p, _| {
        resize_cycle(p, 2.0)
    })
    .key(ALT_SHIFT_CMD, Key::Period);
    reg.cmd("transport.halve_cycle", "Halve Cycle Length", |p, _| {
        resize_cycle(p, 0.5);
    })
    .key(ALT_SHIFT_CMD, Key::Comma);
    reg.cmd(
        "transport.locators_exact",
        "Set Locators by Selection and Enable Cycle",
        |p, s| {
            if let Some((start, end)) = selected_span(p, s) {
                (p.cycle_start, p.cycle_end, p.cycle) = (start, end, true);
            }
        },
    )
    .key(CMD, Key::U);
    reg.cmd(
        "transport.punch_in",
        "Set Punch In Locator by Playhead",
        |p, _| punch_in(p, p.position_beats),
    )
    .mac_key(CTRL_ALT_CMD, Key::I);
    reg.cmd(
        "transport.punch_in_rounded",
        "Set Punch In Locator by Rounded Playhead",
        |p, _| punch_in(p, p.bar_start(p.position_beats)),
    )
    .mac_key(CTRL_ALT_SHIFT_CMD, Key::I);
    reg.cmd(
        "transport.punch_out",
        "Set Punch Out Locator by Playhead",
        |p, _| punch_out(p, p.position_beats),
    )
    .mac_key(CTRL_ALT_CMD, Key::O);
    reg.cmd(
        "transport.punch_out_rounded",
        "Set Punch Out Locator by Rounded Playhead",
        |p, _| {
            let at = p.bar_start(p.position_beats);
            let at = if at < p.position_beats - 1e-6 {
                p.next_bar_start(p.position_beats)
            } else {
                at
            };
            punch_out(p, at);
        },
    )
    .mac_key(CTRL_ALT_SHIFT_CMD, Key::O);
    reg.cmd(
        "transport.punch_by_cycle",
        "Set Punch Locators by Cycle Locators",
        |p, _| (p.punch_start, p.punch_end) = (p.cycle_start, p.cycle_end),
    );
    reg.cmd(
        "transport.cycle_by_punch",
        "Set Cycle Locators by Punch Locators",
        |p, _| {
            if p.punch_end > p.punch_start {
                (p.cycle_start, p.cycle_end, p.cycle) = (p.punch_start, p.punch_end, true);
            }
        },
    );
    reg.cmd(
        "transport.swap_locators",
        "Swap Left and Right Locators",
        |p, _| std::mem::swap(&mut p.cycle_start, &mut p.cycle_end),
    );
}

fn solo_commands(reg: &mut Reg) {
    reg.cmd(
        "transport.solo_selected",
        "Solo Tracks of Selected Regions",
        solo_selected,
    )
    .mac_key(CTRL, Key::S);
    reg.cmd("transport.clear_solo", "Clear or Recall Solo", clear_solo)
        .key(ALT, Key::S);
    reg.cmd("transport.mute_off_all", "Mute Off for All", |p, _| {
        p.tracks.iter_mut().for_each(|t| t.mute = false);
    })
    .mac_key(CTRL_SHIFT, Key::M);
    // Named as Logic's: the locators move and the playhead stays in the cycle.
    reg.cmd(
        "transport.cycle_to_next",
        "Set Cycle to Next Section",
        |p, _| cycle_section(p, true),
    )
    .repeats();
    reg.cmd(
        "transport.cycle_to_previous",
        "Set Cycle to Previous Section",
        |p, _| cycle_section(p, false),
    )
    .repeats();
}

/// The stretch the selected regions cover.
pub fn selected_span(p: &Project, s: &ViewState) -> Option<(f64, f64)> {
    selection(p, s)
        .into_iter()
        .map(|at| span(p, at))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

fn play_left_edge(p: &mut Project, s: &mut ViewState) {
    let bar = f64::from(s.tracks.scroll_x / s.tracks.bar_w.max(1.0));
    p.position_beats = p.bar_to_beats(bar.max(0.0));
    p.playing = true;
}

fn play_selection(p: &mut Project, s: &mut ViewState) {
    if let Some((start, _)) = selected_span(p, s) {
        p.position_beats = start;
        p.playing = true;
    }
}

fn end_of_last_region(p: &mut Project, _: &mut ViewState) {
    let end = p
        .tracks
        .iter()
        .flat_map(|t| &t.regions)
        .map(|r| p.region_loop_end_beats(r))
        .fold(0.0, f64::max);
    p.position_beats = end;
}

/// The moments something starts on the selected track: regions, notes, and the transients of
/// audio.
fn transients(p: &Project, s: &mut ViewState) -> Vec<f64> {
    let t = p.selected_track;
    let Some(track) = p.tracks.get(t) else {
        return Vec::new();
    };
    let mut at = Vec::new();
    for (r, region) in track.regions.iter().enumerate() {
        let start = p.region_start_beats(region);
        at.push(start);
        at.push(p.region_end_beats(region));
        at.extend(region.notes.iter().map(|n| start + f64::from(n.start)));
        if region.audio.is_some() {
            at.extend(transient_beats(p, s, (t, r)));
        }
    }
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    at
}

fn step_transient(p: &mut Project, s: &mut ViewState, forward: bool) {
    let at = transients(p, s);
    let from = p.position_beats;
    let next = if forward {
        at.into_iter().find(|&t| t > from + 1e-4)
    } else {
        at.into_iter().rev().find(|&t| t < from - 1e-4)
    };
    if let Some(at) = next {
        p.position_beats = at;
    }
}

fn resize_cycle(p: &mut Project, factor: f64) {
    let length = (p.cycle_end - p.cycle_start) * factor;
    if length >= 1.0 / 16.0 {
        p.cycle_end = p.cycle_start + length;
    }
}

/// The shortest punch range.
const MIN_PUNCH: f64 = 0.25;

fn punch_in(p: &mut Project, at: f64) {
    let length = (p.punch_end - p.punch_start).max(p.bar_len_at(at));
    p.punch_start = at;
    if p.punch_end < at + MIN_PUNCH {
        p.punch_end = at + length;
    }
}

fn punch_out(p: &mut Project, at: f64) {
    let length = (p.punch_end - p.punch_start).max(p.bar_len_at(at));
    p.punch_end = at.max(MIN_PUNCH);
    if p.punch_start > p.punch_end - MIN_PUNCH {
        p.punch_start = (p.punch_end - length).max(0.0);
    }
}

fn solo_selected(p: &mut Project, s: &mut ViewState) {
    let tracks: Vec<usize> = selection(p, s).into_iter().map(|(t, _)| t).collect();
    for t in tracks {
        p.tracks[t].solo = true;
    }
}

fn clear_solo(p: &mut Project, s: &mut ViewState) {
    let memory = &mut s.key_commands.memory.solos;
    if p.tracks.iter().any(|t| t.solo) {
        *memory = (0..p.tracks.len()).filter(|&i| p.tracks[i].solo).collect();
        p.tracks.iter_mut().for_each(|t| t.solo = false);
    } else {
        for &i in memory.iter() {
            if let Some(t) = p.tracks.get_mut(i) {
                t.solo = true;
            }
        }
    }
}

/// Moves the cycle onto the arrangement section (or, with none, the marker stretch) after or
/// before it.
fn cycle_section(p: &mut Project, forward: bool) {
    let mut sections: Vec<(f64, f64)> = p
        .arrangement
        .iter()
        .map(|x| {
            let start = f64::from(x.start_bar);
            (
                p.bar_to_beats(start),
                p.bar_to_beats(start + f64::from(x.len_bars)),
            )
        })
        .collect();
    if sections.is_empty() {
        sections = p
            .markers
            .windows(2)
            .map(|w| (w[0].beat, w[1].beat))
            .collect();
    }
    let next = if forward {
        sections.iter().find(|s| s.0 > p.cycle_start + 1e-6)
    } else {
        sections.iter().rev().find(|s| s.0 < p.cycle_start - 1e-6)
    };
    if let Some(&(start, end)) = next {
        (p.cycle_start, p.cycle_end, p.cycle) = (start, end, true);
    }
}
