//! Hiding tracks and groups from view, and track alternatives.
use super::naming::ask;
use super::naming::What;
use super::Reg;
use crate::i18n::tr;
use crate::i18n::trf;
use crate::keys::command::Command;
use crate::keys::command::Scope;
pub use crate::model::Project;
use crate::ViewState;

const GROUP: &str = "Tracks";

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    hiding(&mut reg);
    alternatives(&mut reg);
}

fn hiding(reg: &mut Reg) {
    reg.cmd(
        "track.hide_selected",
        "Hide/Show Selected Tracks",
        hide_selected,
    );
    reg.cmd("track.unhide_all", "Unhide All Tracks", |p, _| {
        p.tracks.iter_mut().for_each(|t| t.extra.hidden = false);
        p.extras.hidden_groups = 0;
    });
    reg.cmd("track.hide_view", "Toggle Hide View", |p, s| {
        p.extras.hide_view = !p.extras.hide_view;
        if p.extras.hide_view && !p.tracks.iter().any(|t| t.extra.hidden) {
            s.status = Some(tr("No track is marked as hidden").into());
        }
    });
    reg.numbered(
        "group.toggle_hide_",
        "Toggle Hide Group {}",
        1..=9,
        |n| n.to_string(),
        |p, s, n| {
            if !p.toggle_hidden_group(usize::from(n) - 1) {
                s.status = Some(trf("There is no group {}", &[&n]));
            }
            keep_selection_visible(p, s);
        },
    );
}

/// Hides the selected tracks, or shows them again when they are all hidden already.
fn hide_selected(p: &mut Project, s: &mut ViewState) {
    let picked = s.tracks.selected_tracks(p);
    let hide = picked.iter().any(|&t| !p.tracks[t].extra.hidden);
    for &t in &picked {
        p.tracks[t].extra.hidden = hide;
    }
    if hide {
        p.extras.hide_view = true;
        keep_selection_visible(p, s);
    }
}

/// When the selected track has left the screen, selects the next one still on it.
fn keep_selection_visible(p: &mut Project, s: &mut ViewState) {
    let count = p.tracks.len();
    if count == 0 || !p.hidden_by_view(p.selected_track.min(count - 1)) {
        return;
    }
    let from = p.selected_track.min(count - 1);
    let next = (from..count)
        .chain((0..from).rev())
        .find(|&t| !p.row_hidden(t));
    if let Some(t) = next {
        p.selected_track = t;
        s.tracks.track_extra.clear();
        s.tracks.clear_selection();
    }
}

/// Runs `change` on the selected track; its regions' indices may mean others afterwards, so the
/// region selection is dropped when it says it changed them.
fn on_track(p: &mut Project, s: &mut ViewState, change: impl FnOnce(&mut Project, usize) -> bool) {
    let t = p.selected_track;
    if change(p, t) {
        s.tracks.clear_selection();
    } else {
        s.status = Some(tr("This track has no such alternative").into());
    }
}

fn alternatives(reg: &mut Reg) {
    reg.cmd("track.alternative_new", "New Track Alternative", |p, s| {
        on_track(p, s, |p, t| p.new_alternative(t, false));
    });
    reg.cmd(
        "track.alternative_duplicate",
        "Duplicate Track Alternative",
        |p, s| on_track(p, s, |p, t| p.new_alternative(t, true)),
    );
    reg.cmd(
        "track.alternative_delete",
        "Delete Inactive Track Alternatives",
        |p, s| on_track(p, s, |p, t| p.delete_inactive_alternatives(t)),
    );
    reg.cmd(
        "track.alternative_rename",
        "Rename Track Alternative",
        |p, s| {
            if p.selected_track < p.tracks.len() {
                let name = p.alternative_name(p.selected_track);
                ask(s, What::Alternative(p.selected_track), name);
            }
        },
    );
    reg.cmd(
        "track.alternatives_show",
        "Show/Hide Inactive Track Alternatives",
        |p, s| {
            if let Some(t) = p.tracks.get_mut(p.selected_track) {
                t.extra.show_alternatives = !t.extra.show_alternatives;
                if t.extra.alternatives.is_empty() {
                    s.status = Some(tr("This track has no such alternative").into());
                }
            }
        },
    );
    reg.cmd(
        "track.alternative_next",
        "Activate Next Track Alternative",
        |p, s| on_track(p, s, |p, t| p.step_alternative(t, true)),
    );
    reg.cmd(
        "track.alternative_previous",
        "Activate Previous Track Alternative",
        |p, s| on_track(p, s, |p, t| p.step_alternative(t, false)),
    );
}
