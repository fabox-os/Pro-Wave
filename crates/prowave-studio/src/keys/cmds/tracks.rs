//! Track commands: new tracks, stacks, the track selection, heights and sorting.
use super::common::select;
use super::common::selection;
use super::naming::ask;
use super::naming::What;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::model::Track;
pub use crate::model::TrackKind;
use crate::ViewState;

const GROUP: &str = "Tracks";
const SHIFT: Modifiers = Modifiers::SHIFT;
const CMD: Modifiers = Modifiers::COMMAND;
const ALT_CMD: Modifiers = Modifiers { alt: true, ..CMD };
const SHIFT_CMD: Modifiers = Modifiers { shift: true, ..CMD };
const ALT_SHIFT_CMD: Modifiers = Modifiers {
    alt: true,
    shift: true,
    ..CMD
};
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL
};
const CTRL_CMD: Modifiers = Modifiers { ctrl: true, ..CMD };

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    new_tracks(&mut reg);
    let mut reg = Reg::new(out, GROUP, Scope::Tracks);
    arrange(&mut reg);
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    sorting(&mut reg);
}

fn new_tracks(reg: &mut Reg) {
    reg.cmd("track.new", "New Tracks", |_, s| s.new_track.open())
        .key(ALT_CMD, Key::N);
    reg.cmd("track.new_audio", "New Audio Track", |p, _| {
        p.add_track(TrackKind::Audio);
    })
    .key(ALT_CMD, Key::A);
    reg.cmd(
        "track.new_instrument",
        "New Software Instrument Track",
        |p, _| {
            p.add_track(TrackKind::Instrument);
        },
    )
    .key(ALT_CMD, Key::S);
    reg.cmd(
        "track.new_session_player",
        "New Session Player Track",
        |p, _| {
            p.add_track(TrackKind::Drummer);
        },
    )
    .key(ALT_CMD, Key::P);
    reg.cmd("track.search", "Search and Select Track", |_, s| {
        ask(s, What::FindTrack, "");
    })
    .mac_key(CTRL_CMD, Key::T);
    reg.cmd(
        "track.duplicate",
        "New Track with Duplicate Settings",
        |p, _| {
            duplicate(p, false);
        },
    )
    .key(CMD, Key::D);
    reg.cmd(
        "track.duplicate_content",
        "New Track with Duplicate Settings and Content",
        |p, _| {
            duplicate(p, true);
        },
    )
    .key(ALT_SHIFT_CMD, Key::D);
    reg.cmd(
        "track.new_next_channel",
        "New Track with Next MIDI Channel",
        |p, _| {
            if duplicate(p, false) {
                let t = &mut p.tracks[p.selected_track];
                t.midi_channel = t.midi_channel % 16 + 1;
            }
        },
    )
    .mac_key(CTRL, Key::Enter);
    reg.cmd(
        "track.new_same_strip",
        "New Track with Same Channel Strip or Instrument",
        same_strip,
    )
    .mac_key(CTRL_SHIFT, Key::Enter);
    reg.cmd("track.delete_unused", "Delete Unused Tracks", delete_unused)
        .key(ALT_CMD, Key::Delete)
        .key(ALT_CMD, Key::Backspace);
}

fn arrange(reg: &mut Reg) {
    reg.cmd("track.folder_stack", "Create Folder Stack", |p, s| {
        stack(p, s, false);
    })
    .key(SHIFT_CMD, Key::F);
    reg.cmd("track.summing_stack", "Create Summing Stack", |p, s| {
        stack(p, s, true);
    })
    .key(SHIFT_CMD, Key::G);
    reg.cmd("track.open_stack", "Open Track Stack", |p, _| {
        fold(p, false)
    })
    .mac_key(CTRL_CMD, Key::ArrowRight);
    reg.cmd("track.close_stack", "Close Track Stack", |p, _| {
        fold(p, true)
    })
    .mac_key(CTRL_CMD, Key::ArrowLeft);
    reg.cmd("track.extend_up", "Extend Track Selection Up", |p, s| {
        extend(p, s, false);
    })
    .key(SHIFT, Key::ArrowUp)
    .repeats();
    reg.cmd(
        "track.extend_down",
        "Extend Track Selection Down",
        |p, s| {
            extend(p, s, true);
        },
    )
    .key(SHIFT, Key::ArrowDown)
    .repeats();
    reg.cmd("track.select_all", "Select All Tracks", |p, s| {
        s.tracks.track_extra = (0..p.tracks.len())
            .filter(|&t| t != p.selected_track)
            .collect();
    });
    reg.cmd("track.select_first", "Select First Track", |p, s| {
        p.selected_track = 0;
        s.tracks.track_extra.clear();
    });
    reg.cmd("track.select_last", "Select Last Track", |p, s| {
        p.selected_track = p.tracks.len().saturating_sub(1);
        s.tracks.track_extra.clear();
    });
    reg.cmd("track.move_up", "Move Track Up", |p, _| {
        move_track(p, false)
    })
    .repeats();
    reg.cmd("track.move_down", "Move Track Down", |p, _| {
        move_track(p, true)
    })
    .repeats();
    reg.cmd(
        "track.move_regions",
        "Move Selected Regions to Focused Track",
        move_regions,
    )
    .mac_key(CTRL_SHIFT, Key::T);
    reg.cmd(
        "track.zoom_toggle",
        "Toggle Individual Track Zoom",
        |p, _| {
            if let Some(t) = p.tracks.get_mut(p.selected_track) {
                t.height = if t.height > 1.0 { 1.0 } else { 2.0 };
            }
        },
    )
    .key(ALT_CMD, Key::Z);
    reg.cmd(
        "track.zoom_reset_all",
        "Individual Track Zoom Reset for All Tracks",
        |p, _| p.tracks.iter_mut().for_each(|t| t.height = 1.0),
    )
    .key(ALT_SHIFT_CMD, Key::Delete);
    reg.cmd(
        "track.group_volume_reset",
        "Set All Volume Faders to 0 dB",
        |p, _| {
            p.tracks.iter_mut().for_each(|t| t.volume_db = 0.0);
        },
    );
    reg.cmd("track.center_all", "Center All Pan Knobs", |p, _| {
        p.tracks.iter_mut().for_each(|t| t.pan = 0.0);
    });
    reg.cmd(
        "track.disarm_all",
        "Disable Record for All Tracks",
        |p, _| {
            p.tracks.iter_mut().for_each(|t| t.rec = false);
        },
    );
}

fn sorting(reg: &mut Reg) {
    reg.cmd("track.sort_name", "Sort Tracks by Name", |p, _| {
        sort(p, |t| (0, t.name.to_lowercase()));
    });
    reg.cmd(
        "track.sort_midi_channel",
        "Sort Tracks by MIDI Channel",
        |p, _| {
            sort(p, |t| (u32::from(t.midi_channel), String::new()));
        },
    );
    reg.cmd(
        "track.sort_audio_channel",
        "Sort Tracks by Audio Channel",
        |p, _| {
            sort(p, |t| (input_order(t), String::new()));
        },
    );
    reg.cmd(
        "track.sort_output",
        "Sort Tracks by Output Channel",
        |p, _| {
            sort(p, |t| (u32::from(t.output), String::new()));
        },
    );
    reg.cmd(
        "track.sort_instrument",
        "Sort Tracks by Instrument Name",
        |p, _| {
            sort(p, |t| match t.instrument {
                Some(name) => (0, name.to_lowercase()),
                None => (1, String::new()),
            });
        },
    );
    reg.cmd(
        "track.sort_used",
        "Sort Tracks by Used and Unused",
        |p, _| {
            sort(p, |t| (u32::from(t.regions.is_empty()), String::new()));
        },
    );
    reg.cmd("track.sort_kind", "Sort Tracks by Type", |p, _| {
        sort(p, |t| (t.kind as u32, String::new()));
    });
}

fn input_order(t: &Track) -> u32 {
    use prowave_engine::InputSource;
    match t.input {
        InputSource::Mono(c) | InputSource::Stereo(c) => u32::from(c),
        InputSource::Bus(b) => 0x1_0000 + u32::from(b),
        InputSource::None => u32::MAX,
    }
}

/// Puts the top-level tracks (a stack with what is in it) in the order of `key`.
fn sort(p: &mut Project, key: impl Fn(&Track) -> (u32, String)) {
    let mut blocks: Vec<(usize, usize)> = Vec::new();
    let mut at = 0;
    while at < p.tracks.len() {
        let end = p.folder_end(at);
        blocks.push((at, end));
        at = end;
    }
    let mut sorted = blocks.clone();
    sorted.sort_by_cached_key(|&(from, _)| key(&p.tracks[from]));
    if sorted != blocks {
        let order: Vec<usize> = sorted.into_iter().flat_map(|(a, b)| a..b).collect();
        reorder(p, &order);
    }
}

/// Makes `order[i]` (an index as it is now) track `i`, keeping what points at tracks right.
fn reorder(p: &mut Project, order: &[usize]) {
    let mut place = vec![0; order.len()];
    for (new, &old) in order.iter().enumerate() {
        place[old] = new;
    }
    let mut old: Vec<Option<Track>> = std::mem::take(&mut p.tracks)
        .into_iter()
        .map(Some)
        .collect();
    p.tracks = order.iter().filter_map(|&i| old[i].take()).collect();
    for t in &mut p.tracks {
        t.vca = t.vca.and_then(|v| place.get(v).copied());
    }
    p.selected_track = place.get(p.selected_track).copied().unwrap_or(0);
    p.spotlight = None;
    p.song_rev += 1;
}

/// The selected track changes places with the one above or below it, a stack as a whole.
fn move_track(p: &mut Project, down: bool) {
    let from = p.selected_track;
    let Some(indent) = p.tracks.get(from).map(|t| t.indent) else {
        return;
    };
    let end = p.folder_end(from);
    let other = if down {
        let next = (end < p.tracks.len() && p.tracks[end].indent == indent).then_some(end);
        next.map(|n| (n, p.folder_end(n)))
    } else {
        (0..from)
            .rev()
            .find(|&i| p.tracks[i].indent <= indent)
            .filter(|&i| p.tracks[i].indent == indent)
            .map(|i| (i, from))
    };
    let Some((a, b)) = other else { return };
    let mut order: Vec<usize> = (0..p.tracks.len()).collect();
    let (first, middle, last) = if down { (from, a, b) } else { (a, from, end) };
    order[first..last].rotate_left(middle - first);
    reorder(p, &order);
}

/// A copy of the selected track (a stack's own strip only) under it, with or without its
/// regions.
fn duplicate(p: &mut Project, content: bool) -> bool {
    let i = p.selected_track;
    // A Drum Machine is copied with its pads' tracks.
    if p.duplicate_drum_stack(i, content) {
        return true;
    }
    let Some(source) = p.tracks.get(i) else {
        return false;
    };
    let mut track = source.clone();
    // A copy of a pad's track is an ordinary track.
    track.pad = None;
    if !content {
        track.regions.clear();
        track.live.clear();
    }
    if source.is_stack_parent() {
        return false;
    }
    let taken: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
    let name = (2..)
        .map(|n| format!("{} {n}", track.name))
        .find(|name| !taken.contains(&name.as_str()));
    if let Some(name) = name {
        track.name = name;
    }
    let at = i + 1;
    p.tracks.insert(at, track);
    p.vca_inserted(at);
    p.selected_track = at;
    p.song_rev += 1;
    true
}

/// A new track with the selected one's instrument and effects, at default level and pan.
fn same_strip(p: &mut Project, _: &mut ViewState) {
    if duplicate(p, false) {
        let t = &mut p.tracks[p.selected_track];
        (t.volume_db, t.pan, t.mute, t.solo) = (0.0, 0.0, false, false);
        t.auto = Default::default();
    }
}

fn delete_unused(p: &mut Project, s: &mut ViewState) {
    for i in (0..p.tracks.len()).rev() {
        let t = &p.tracks[i];
        let used = !t.regions.is_empty()
            || !t.live.is_empty()
            || !matches!(
                t.kind,
                TrackKind::Instrument
                    | TrackKind::Audio
                    | TrackKind::Drummer
                    | TrackKind::ExternalMidi
                    | TrackKind::Aria
            );
        if !used && p.delete_track(i) {
            s.tracks.clear_selection();
            s.tracks.track_extra.clear();
        }
    }
}

fn stack(p: &mut Project, s: &mut ViewState, summing: bool) {
    let picked = s.tracks.selected_tracks(p);
    if p.create_track_stack(&picked, summing).is_some() {
        s.tracks.clear_selection();
        s.tracks.track_extra.clear();
    }
}

fn fold(p: &mut Project, folded: bool) {
    if let Some(t) = p.tracks.get_mut(p.selected_track) {
        if t.is_stack_parent() {
            t.folded = folded;
        }
    }
}

/// Adds the track above or below the selected ones to the selection.
fn extend(p: &mut Project, s: &mut ViewState, down: bool) {
    let picked = s.tracks.selected_tracks(p);
    let next = if down {
        picked.iter().max().map(|&t| t + 1)
    } else {
        picked.iter().min().and_then(|&t| t.checked_sub(1))
    };
    if let Some(next) = next.filter(|&t| t < p.tracks.len()) {
        if !s.tracks.track_extra.contains(&next) {
            s.tracks.track_extra.push(next);
        }
    }
}

fn move_regions(p: &mut Project, s: &mut ViewState) {
    let to = p.selected_track;
    let Some(kind) = p.tracks.get(to).map(|t| t.kind) else {
        return;
    };
    let mut picked = selection(p, s);
    picked.sort_unstable();
    let mut moved = Vec::new();
    for &(t, r) in picked.iter().rev() {
        let audio = p.tracks[t].regions[r].audio.is_some();
        if t != to && kind.has_regions() && audio == (kind == TrackKind::Audio) {
            moved.push(p.tracks[t].regions.remove(r));
        }
    }
    if moved.is_empty() {
        return;
    }
    let first = p.tracks[to].regions.len();
    moved.reverse();
    let count = moved.len();
    p.tracks[to].regions.extend(moved);
    p.song_rev += 1;
    let now: Vec<(usize, usize)> = (first..first + count).map(|r| (to, r)).collect();
    select(p, s, &now);
    p.selected_track = to;
}
