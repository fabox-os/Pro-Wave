//! The Event list's toolbar (its Edit, Functions and View menus and Catch Playhead) and the
//! Quantize box above the columns.
use crate::event_edit::At;
use crate::event_edit::Source;
use crate::event_ops;
use crate::i18n::trf;
pub use crate::model::Project;
use crate::note_edit::GRIDS;
use crate::ViewState;

/// What a menu entry or a key asks of the selected events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    Invert,
    DeselectAll,
    Quantize,
    DeleteDuplicates,
    RemoveOverlaps,
    Legato,
    Transform,
}

/// Runs `command`. `rows` are the events the list shows of the selected region (or track).
pub fn run(p: &mut Project, s: &mut ViewState, command: Command, rows: &[At]) {
    let selected = s.lists.selected.clone();
    let target = crate::sysex::target(p, s.tracks.selected);
    // The regions a command on whole regions works in.
    let regions = || {
        let mut of: Vec<(usize, usize)> = selected.iter().map(|at| at.0).collect();
        of.sort_unstable();
        of.dedup();
        if of.is_empty() {
            of.extend(target);
        }
        of
    };
    let mut changed = 0;
    match command {
        Command::Cut | Command::Copy => {
            if !selected.is_empty() {
                s.lists.clipboard = event_ops::copy(p, &selected);
            }
            if command == Command::Cut {
                changed = event_ops::delete(p, &selected);
                s.lists.selected.clear();
            }
        }
        Command::Paste => {
            if let Some(into) = target {
                let at = p.position_beats;
                s.lists.selected = event_ops::paste(p, into, at, &s.lists.clipboard);
                changed = s.lists.selected.len();
            }
        }
        Command::Delete => {
            changed = event_ops::delete(p, &selected);
            s.lists.selected.clear();
        }
        Command::SelectAll => s.lists.selected = rows.to_vec(),
        Command::Invert => {
            s.lists.selected = rows
                .iter()
                .copied()
                .filter(|at| !selected.contains(at))
                .collect();
        }
        Command::DeselectAll => s.lists.selected.clear(),
        Command::Quantize => {
            let grid = GRIDS[s.lists.quantize.min(GRIDS.len() - 1)].1;
            let which = if selected.is_empty() { rows } else { &selected };
            changed = event_ops::quantize(p, which, grid);
            s.status = Some(trf("Quantized {} events", &[&changed]));
        }
        Command::DeleteDuplicates => {
            for of in regions() {
                changed += event_ops::delete_duplicates(p, of);
            }
            // Indices have moved.
            s.lists.selected.clear();
            s.status = Some(trf("Deleted {} duplicate events", &[&changed]));
        }
        Command::RemoveOverlaps => {
            for of in regions() {
                changed += event_ops::remove_overlaps(p, of);
            }
            s.status = Some(trf("{} notes changed", &[&changed]));
        }
        Command::Legato => {
            let which = if selected.is_empty() { rows } else { &selected };
            changed = event_ops::legato(p, which);
            s.status = Some(trf("{} notes changed", &[&changed]));
        }
        Command::Transform => {
            // The window works on the Piano Roll's selection.
            if let Some(of) = target {
                s.piano.selected = selected
                    .iter()
                    .filter_map(|&(r, source)| match source {
                        Source::Note(i) if r == of => Some(i),
                        _ => None,
                    })
                    .collect();
            }
            s.transform.open_with(None);
        }
    }
    if changed > 0 {
        p.song_rev += 1;
    }
}
