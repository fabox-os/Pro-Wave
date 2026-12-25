//! What the Live Loops key commands do around the focused scene (the column lit in the grid).
use super::cell;
use super::set_cell;
use super::LiveCell;
use super::Mode;
use super::MAX_SCENES;
pub use crate::model::Project;
use crate::ViewState;

/// How many scenes the grid has, counting every cell.
pub fn scenes(p: &Project) -> u8 {
    let used = p.tracks.iter().map(|t| t.live.len()).max().unwrap_or(0);
    p.live.scenes.max(used.min(usize::from(MAX_SCENES)) as u8)
}

fn focus(p: &Project, s: &ViewState) -> u8 {
    s.live.focus.min(scenes(p).saturating_sub(1))
}

/// Moves the focus to the next or previous scene.
pub fn step_scene(p: &Project, s: &mut ViewState, forward: bool) {
    s.live.open = true;
    let at = focus(p, s);
    s.live.focus = if forward {
        (at + 1).min(scenes(p).saturating_sub(1))
    } else {
        at.saturating_sub(1)
    };
}

/// Triggers the cell of the selected track in the focused scene.
pub fn trigger_cell(p: &mut Project, s: &mut ViewState) {
    let (track, scene) = (p.selected_track, focus(p, s));
    s.live.press(p, track, scene);
    s.live.release(p);
}

pub fn trigger_scene(p: &mut Project, s: &mut ViewState) {
    let scene = focus(p, s);
    s.live.start_scene(p, scene);
}

/// Insert Empty Scene: an empty column at the focus; the later ones move right.
pub fn insert_scene(p: &mut Project, s: &mut ViewState) {
    let at = usize::from(focus(p, s));
    if scenes(p) >= MAX_SCENES {
        return;
    }
    p.live.scenes = scenes(p) + 1;
    for track in &mut p.tracks {
        if at < track.live.len() {
            track.live.insert(at, None);
            track.live.truncate(usize::from(MAX_SCENES));
        }
    }
    p.song_rev += 1;
}

/// Copy Playing Cells Here: the cells that play now, into the focused scene.
pub fn copy_playing(p: &mut Project, s: &mut ViewState) {
    let to = focus(p, s);
    let playing: Vec<(usize, u8)> = s
        .live
        .rows
        .iter()
        .enumerate()
        .filter_map(|(t, row)| row.playing.map(|(scene, _)| (t, scene)))
        .collect();
    let mut copied = false;
    for (t, from) in playing {
        if from == to {
            continue;
        }
        if let Some(found) = cell(p, t, from).cloned() {
            set_cell(p, t, to, Some(found));
            copied = true;
        }
    }
    if copied {
        p.song_rev += 1;
    }
}

/// Select Playing Cells: the focus and the track selection move to what plays.
pub fn select_playing(p: &mut Project, s: &mut ViewState) {
    let found = s
        .live
        .rows
        .iter()
        .enumerate()
        .find_map(|(t, row)| row.playing.or(row.queued_start()).map(|(c, _)| (t, c)));
    if let Some((track, scene)) = found {
        s.live.open = true;
        s.live.focus = scene;
        if track < p.tracks.len() {
            p.selected_track = track;
        }
    }
}

/// Add Scene: one more empty column.
pub fn add_scene(p: &mut Project) {
    if p.live.scenes < MAX_SCENES {
        p.live.scenes += 1;
    }
}

/// Play Mode of a cell's menu.
pub fn set_mode(p: &mut Project, track: usize, scene: u8, mode: Mode) {
    let changed = cell(p, track, scene).cloned().map(|mut c| {
        c.mode = mode;
        c
    });
    set_cell(p, track, scene, changed);
}

/// Starts or ends writing the performance to the Tracks area.
pub fn toggle_recording(p: &mut Project, s: &mut ViewState) {
    if !s.live.recording() {
        s.live.record(p);
    } else if s.live.end_record(p) {
        s.tracks.clear_selection();
    }
}

/// Copy to Live Loops Scene: the selected regions, each into its track's cell of the focused
/// scene.
pub fn copy_regions(p: &mut Project, s: &mut ViewState) {
    let scene = focus(p, s);
    let mut copied = false;
    for (t, r) in s.tracks.selection() {
        let Some(region) = p.tracks.get(t).and_then(|x| x.regions.get(r)) else {
            continue;
        };
        if region.folder.is_some() {
            continue;
        }
        let beats = p.region_len_beats(region).max(1.0 / 16.0);
        let mut region = region.clone();
        region.start_bar = 1.0;
        let found = LiveCell {
            region,
            mode: Mode::default(),
            beats,
        };
        set_cell(p, t, scene, Some(found));
        copied = true;
    }
    if copied {
        p.live.scenes = p.live.scenes.max(scene + 1);
        p.song_rev += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_become_cells_and_scenes_are_inserted_before_them() {
        let mut p = Project::empty();
        let t = p.add_track(crate::model::TrackKind::Instrument);
        let r = p.add_midi_region(t, 1.0, 2.0).unwrap();
        let mut s = ViewState::new();
        s.tracks.select_only(t, r);
        p.selected_track = t;
        copy_regions(&mut p, &mut s);
        assert_eq!(cell(&p, t, 0).unwrap().beats, 8.0);
        insert_scene(&mut p, &mut s);
        assert!(cell(&p, t, 0).is_none() && cell(&p, t, 1).is_some());
        assert_eq!(p.live.scenes, 9);
        step_scene(&p, &mut s, true);
        trigger_cell(&mut p, &mut s);
        select_playing(&mut p, &mut s);
        assert_eq!((s.live.focus, p.playing), (1, true));
        step_scene(&p, &mut s, false);
        trigger_scene(&mut p, &mut s);
        assert!(!s.live.ops.is_empty());
    }
}
