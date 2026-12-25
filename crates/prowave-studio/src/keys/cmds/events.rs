//! Event List commands.
use super::Reg;
use crate::event_edit;
use crate::event_edit::At;
use crate::event_edit::Column;
use crate::event_edit::Filter;
use crate::event_edit::Source;
use crate::event_menus::Command as Edit;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::ViewState;

const GROUP: &str = "Event List";
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const PLAIN: Modifiers = Modifiers::NONE;
const CTRL_ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::CTRL
};

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::EventList);
    selecting(&mut reg);
    editing(&mut reg);
    showing(&mut reg);
}

fn selecting(reg: &mut Reg) {
    reg.cmd("events.previous", "Select Previous Event", |p, s| {
        step(p, s, false, false);
    })
    .key(PLAIN, Key::ArrowUp)
    .repeats();
    reg.cmd("events.next", "Select Next Event", |p, s| {
        step(p, s, true, false);
    })
    .key(PLAIN, Key::ArrowDown)
    .repeats();
    reg.cmd("events.add_previous", "Toggle Previous Event", |p, s| {
        step(p, s, false, true);
    })
    .key(SHIFT, Key::ArrowUp)
    .repeats();
    reg.cmd("events.add_next", "Toggle Next Event", |p, s| {
        step(p, s, true, true);
    })
    .key(SHIFT, Key::ArrowDown)
    .repeats();
    reg.cmd("events.first", "Select First Event", |p, s| {
        s.lists.selected = crate::event_list::rows(p, s).into_iter().take(1).collect();
    })
    .key(SHIFT, Key::Home);
    reg.cmd("events.last", "Select Last Event", |p, s| {
        let rows = crate::event_list::rows(p, s);
        s.lists.selected = rows.last().copied().into_iter().collect();
    })
    .key(SHIFT, Key::End);
    reg.cmd("events.select_all", "Select All Events", |p, s| {
        run(p, s, Edit::SelectAll);
    });
    reg.cmd("events.invert", "Invert Event Selection", |p, s| {
        run(p, s, Edit::Invert);
    });
    reg.cmd("events.deselect", "Deselect All Events", |p, s| {
        run(p, s, Edit::DeselectAll);
    })
    .key(SHIFT, Key::D);
}

fn editing(reg: &mut Reg) {
    reg.cmd("events.cut", "Cut Events", |p, s| run(p, s, Edit::Cut));
    reg.cmd("events.copy", "Copy Events", |p, s| run(p, s, Edit::Copy));
    reg.cmd("events.paste", "Paste Events", |p, s| {
        run(p, s, Edit::Paste)
    });
    reg.cmd("events.duplicate", "Duplicate Events", duplicate)
        .repeats();
    reg.cmd("events.delete", "Delete Events", |p, s| {
        run(p, s, Edit::Delete)
    });
    reg.cmd("events.quantize", "Quantize Selected Events", |p, s| {
        run(p, s, Edit::Quantize);
    })
    .key(PLAIN, Key::Q);
    reg.cmd(
        "events.delete_duplicates",
        "Delete Duplicated MIDI Events",
        |p, s| run(p, s, Edit::DeleteDuplicates),
    )
    .key(ALT, Key::D);
    reg.cmd("events.remove_overlaps", "Remove Note Overlaps", |p, s| {
        run(p, s, Edit::RemoveOverlaps);
    })
    .key(PLAIN, Key::Backslash);
    reg.cmd("events.legato", "Legato", |p, s| run(p, s, Edit::Legato));
    reg.cmd("events.transform", "Transform Events", |p, s| {
        run(p, s, Edit::Transform);
    });
    reg.cmd(
        "events.copy_value",
        "Copy Value to All Following Events",
        copy_value,
    )
    .key(SHIFT, Key::V);
}

/// Gives the events listed after the first selected one, and of its kind, its value: the
/// velocity of a note, the value of a controller.
fn copy_value(p: &mut Project, s: &mut ViewState) {
    let rows = crate::event_list::rows(p, s);
    let Some(from) = rows.iter().position(|x| s.lists.selected.contains(x)) else {
        return;
    };
    let ((t, r), source) = rows[from];
    let Some(to) = event_edit::value(&p.tracks[t].regions[r], source, Column::Val) else {
        return;
    };
    let kind = kind_of(p, rows[from]);
    for &at in &rows[from + 1..] {
        if kind_of(p, at) == kind {
            let ((t, r), source) = at;
            event_edit::set(&mut p.tracks[t].regions[r], source, Column::Val, to);
        }
    }
    p.song_rev += 1;
}

/// Notes are one kind; controllers are one kind per controller number.
fn kind_of(p: &Project, ((t, r), source): At) -> Option<u8> {
    match source {
        Source::Note(_) => None,
        Source::Control(first, _) => p.tracks[t].regions[r].controls.get(first).map(|c| c.num),
    }
}

fn showing(reg: &mut Reg) {
    reg.cmd("events.show_notes", "Show/Hide Note Events", |_, s| {
        s.lists.toggle_filter(Filter::Notes);
    });
    reg.cmd(
        "events.show_program",
        "Show/Hide Program Change Events",
        |_, s| s.lists.toggle_filter(Filter::ProgramChange),
    );
    reg.cmd("events.show_bend", "Show/Hide Pitch Bend Events", |_, s| {
        s.lists.toggle_filter(Filter::PitchBend);
    });
    reg.cmd(
        "events.show_controller",
        "Show/Hide Controller Events",
        |_, s| s.lists.toggle_filter(Filter::Controller),
    );
    reg.cmd(
        "events.show_aftertouch",
        "Show/Hide Aftertouch Events",
        |_, s| s.lists.toggle_filter(Filter::Aftertouch),
    );
    reg.cmd(
        "events.show_poly_aftertouch",
        "Show/Hide Poly Aftertouch Events",
        |_, s| s.lists.toggle_filter(Filter::PolyAftertouch),
    );
    reg.cmd(
        "events.show_sysex",
        "Show/Hide System Exclusive Events",
        |_, s| s.lists.toggle_filter(Filter::SysEx),
    );
    reg.cmd("events.show_info", "Show/Hide Additional Info", |_, s| {
        s.lists.toggle_filter(Filter::AdditionalInfo)
    });
    reg.cmd(
        "events.time_positions",
        "Show Event Position and Length as Time or Bars/Beats",
        |_, s| s.lists.time_positions = !s.lists.time_positions,
    )
    .mac_key(CTRL_ALT, Key::R);
    reg.cmd(
        "events.end_positions",
        "Show Length as End Position",
        |_, s| s.lists.end_positions = !s.lists.end_positions,
    );
    reg.cmd("events.catch", "Event List Catch Playhead", |_, s| {
        s.lists.follow = !s.lists.follow;
    });
}

fn run(p: &mut Project, s: &mut ViewState, command: Edit) {
    let rows = crate::event_list::rows(p, s);
    crate::event_menus::run(p, s, command, &rows);
}

/// Selects the row before (or after) the selection, keeping the selection when `add`.
fn step(p: &mut Project, s: &mut ViewState, forward: bool, add: bool) {
    let mut rows: Vec<At> = crate::event_list::rows(p, s);
    if !forward {
        rows.reverse();
    }
    let at = rows.iter().rposition(|x| s.lists.selected.contains(x));
    let next = match at {
        Some(at) => rows.get(at + 1),
        None => rows.first(),
    };
    if let Some(&next) = next {
        if !add {
            s.lists.selected.clear();
        }
        s.lists.selected.push(next);
    }
}

/// Copies the selected events after themselves, in the region of the first one.
fn duplicate(p: &mut Project, s: &mut ViewState) {
    let selected = s.lists.selected.clone();
    let Some(&(into, _)) = selected.first() else {
        return;
    };
    let copied = crate::event_ops::copy(p, &selected);
    let spans: Vec<(f64, f64)> = selected
        .iter()
        .filter_map(|&(of, source)| {
            let r = p.tracks.get(of.0)?.regions.get(of.1)?;
            let (start, len) = match source {
                Source::Note(i) => r.notes.get(i).map(|n| (n.start, n.len))?,
                Source::Control(i, _) => (r.controls.get(i)?.start, 0.0),
            };
            let start = p.region_start_beats(r) + f64::from(start);
            Some((start, start + f64::from(len)))
        })
        .collect();
    let first = spans.iter().fold(f64::INFINITY, |a, x| a.min(x.0));
    let last = spans.iter().fold(0.0f64, |a, x| a.max(x.1));
    if !first.is_finite() {
        return;
    }
    // Events without a length follow one beat later.
    let by = if last > first { last - first } else { 1.0 };
    s.lists.selected = crate::event_ops::paste(p, into, first + by, &copied);
    p.song_rev += 1;
}
