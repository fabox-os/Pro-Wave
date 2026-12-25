//! Mix > Group (Logic Pro: the Group slot of the channel strip): the selected tracks become a new
//! mix group, and the group window opens to set what their controls share.
use crate::i18n::trf;
use crate::menu_features::Feature;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::model::MAX_GROUPS;
use crate::ViewState;

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply,
    ..Feature::NONE
};

const LABELS: &[&str] = &["Group"];

/// The selected tracks that have a channel strip to group.
fn members(p: &Project, s: &ViewState) -> Vec<usize> {
    s.tracks
        .selected_tracks(p)
        .into_iter()
        .filter(|&i| !matches!(p.tracks[i].kind, TrackKind::Folder | TrackKind::Vca))
        .collect()
}

/// Whether `tracks` already are exactly one group.
fn is_a_group(p: &Project, tracks: &[usize]) -> bool {
    let Some(group) = tracks.first().and_then(|&i| p.tracks[i].group) else {
        return false;
    };
    p.tracks
        .iter()
        .enumerate()
        .all(|(i, t)| (t.group == Some(group)) == tracks.contains(&i))
}

fn enabled(_label: &str, p: &Project, s: &ViewState) -> bool {
    let tracks = members(p, s);
    !tracks.is_empty() && p.groups.len() < MAX_GROUPS && !is_a_group(p, &tracks)
}

fn apply(_label: &str, p: &mut Project, s: &mut ViewState) {
    let tracks = members(p, s);
    let name = trf("Group {}", &[&(p.groups.len() + 1)]);
    let Some(group) = p.add_group(&name) else {
        return;
    };
    for i in tracks {
        p.assign_group(i, Some(group));
    }
    p.song_rev += 1;
    s.show_groups = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selected_tracks_become_one_group_and_the_group_window_opens() {
        let mut p = Project::demo();
        let mut s = ViewState::new();
        s.tracks.click_track(&mut p, 0, false, false);
        p.selected_track = 0;
        s.tracks.click_track(&mut p, 1, true, false);
        assert!(enabled("Group", &p, &s));
        apply("Group", &mut p, &mut s);
        assert!(s.show_groups);
        assert_eq!(p.groups.len(), 1);
        assert_eq!(p.tracks[0].group, Some(0));
        assert_eq!(p.tracks[1].group, Some(0));
        assert!(!enabled("Group", &p, &s), "they are a group already");
    }
}
