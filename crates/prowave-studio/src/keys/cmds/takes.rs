//! Take folder commands.
use super::common::select;
use super::common::selection;
use super::common::span;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::model::Region;
use crate::model::Take;
use crate::model::TakeFolder;
use crate::ViewState;

const GROUP: &str = "Takes";
const ALT: Modifiers = Modifiers::ALT;
const ALT_SHIFT: Modifiers = Modifiers { shift: true, ..ALT };
const SHIFT_CMD: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::COMMAND
};
const CTRL_CMD: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::COMMAND
};
const CTRL_SHIFT_CMD: Modifiers = Modifiers {
    ctrl: true,
    ..SHIFT_CMD
};

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Tracks);
    reg.cmd("take.flatten", "Flatten Take Folder", flatten)
        .key(ALT_SHIFT, Key::U);
    reg.cmd("take.merge", "Flatten and Merge Take Folder", merge)
        .key(ALT, Key::U);
    reg.cmd("take.disclose", "Open or Close Take Folder", |p, s| {
        folders(p, s, |p, (t, r)| {
            if let Some(f) = &mut p.tracks[t].regions[r].folder {
                f.open = !f.open;
            }
        });
    })
    .key(ALT, Key::F);
    reg.cmd("take.previous", "Select Previous Take", |p, s| {
        choose(p, s, false);
    })
    .key(SHIFT_CMD, Key::ArrowUp);
    reg.cmd("take.next", "Select Next Take", |p, s| choose(p, s, true))
        .key(SHIFT_CMD, Key::ArrowDown);
    reg.cmd(
        "take.unpack_new",
        "Unpack Take Folder to New Tracks",
        |p, s| folders(p, s, |p, at| unpack(p, at, true)),
    )
    .mac_key(CTRL_SHIFT_CMD, Key::U);
    reg.cmd(
        "take.unpack_existing",
        "Unpack Take Folder to Existing Tracks",
        |p, s| folders(p, s, |p, at| unpack(p, at, false)),
    )
    .mac_key(CTRL_CMD, Key::U);
    reg.cmd("take.pack", "Pack Take Folder", pack)
        .mac_key(CTRL_SHIFT_CMD, Key::F);
}

/// Runs `change` on every selected take folder, the last on a track first.
fn folders(p: &mut Project, s: &ViewState, change: impl Fn(&mut Project, (usize, usize))) {
    let mut picked: Vec<(usize, usize)> = selection(p, s)
        .into_iter()
        .filter(|&(t, r)| p.tracks[t].regions[r].folder.is_some())
        .collect();
    picked.sort_unstable();
    for &at in picked.iter().rev() {
        change(p, at);
        p.song_rev += 1;
    }
}

/// The region that plays take `take` of the folder region `of`, over the folder's length.
fn region_of(of: &Region, take: &Take) -> Region {
    let mut region = of.clone();
    region.folder = None;
    region.notes = take.notes.clone();
    region.controls = take.controls.clone();
    if take.audio.is_some() {
        region.audio = take.audio.clone();
    }
    region
}

/// The comp becomes one ordinary region.
fn merge(p: &mut Project, s: &mut ViewState) {
    folders(p, s, |p, (t, r)| {
        let region = &mut p.tracks[t].regions[r];
        if let Some(folder) = region.folder.take() {
            folder.apply(&mut region.notes, &mut region.controls);
        }
    });
}

/// Each stretch of the comp becomes its own region, playing its take.
fn flatten(p: &mut Project, s: &mut ViewState) {
    let mut made = Vec::new();
    let picked: Vec<(usize, usize)> = selection(p, s)
        .into_iter()
        .filter(|&(t, r)| p.tracks[t].regions[r].folder.is_some())
        .collect();
    for (t, r) in picked {
        let region = p.tracks[t].regions[r].clone();
        let Some(folder) = &region.folder else {
            continue;
        };
        let (start, _) = span(p, (t, r));
        let mut pieces: Vec<Region> = folder
            .comp
            .iter()
            .filter_map(|seg| {
                let take = folder.takes.get(seg.take)?;
                let inside = |at: f32| at >= seg.start - 1e-4 && at < seg.end - 1e-4;
                let mut piece = region_of(&region, take);
                piece.notes.retain(|n| inside(n.start));
                piece.controls.retain(|c| inside(c.start));
                piece.notes.iter_mut().for_each(|n| n.start -= seg.start);
                piece.controls.iter_mut().for_each(|c| c.start -= seg.start);
                let from = start + f64::from(seg.start);
                let bar = p.beats_to_bar(from);
                piece.start_bar = bar as f32 + 1.0;
                piece.len_bars = (p.beats_to_bar(start + f64::from(seg.end)) - bar) as f32;
                Some(piece)
            })
            .collect();
        if pieces.is_empty() {
            continue;
        }
        p.tracks[t].regions[r] = pieces.remove(0);
        made.push((t, r));
        for piece in pieces {
            p.tracks[t].regions.push(piece);
            made.push((t, p.tracks[t].regions.len() - 1));
        }
        p.song_rev += 1;
    }
    if !made.is_empty() {
        select(p, s, &made);
    }
}

/// The whole folder plays the take before (or after) the one it starts with.
fn choose(p: &mut Project, s: &mut ViewState, forward: bool) {
    let picked = selection(p, s);
    for (t, r) in picked {
        let Some(folder) = &mut p.tracks[t].regions[r].folder else {
            continue;
        };
        let count = folder.takes.len();
        let now = folder.comp.first().map_or(0, |c| c.take);
        let next = if forward {
            (now + 1).min(count.saturating_sub(1))
        } else {
            now.saturating_sub(1)
        };
        let len = folder.len;
        folder.swipe(next, 0.0, len);
        s.status = crate::audio_takes::apply(p, t, r);
    }
}

/// Every take becomes a region on its own track: new ones below, or those that follow.
fn unpack(p: &mut Project, (t, r): (usize, usize), new_tracks: bool) {
    let region = p.tracks[t].regions[r].clone();
    let Some(folder) = &region.folder else {
        return;
    };
    let kind = p.tracks[t].kind;
    p.tracks[t].regions.remove(r);
    for (i, take) in folder.takes.iter().enumerate() {
        let existing = t + i;
        let fits = p.tracks.get(existing).is_some_and(|x| x.kind == kind);
        let to = if i == 0 {
            t
        } else if !new_tracks && fits {
            existing
        } else {
            let mut track = p.tracks[t].clone();
            track.regions.clear();
            track.name = format!("{} {}", track.name, i + 1);
            let at = existing.min(p.tracks.len());
            p.tracks.insert(at, track);
            p.vca_inserted(at);
            at
        };
        p.tracks[to].regions.push(region_of(&region, take));
    }
}

/// The selected regions of a track become the takes of one folder.
fn pack(p: &mut Project, s: &mut ViewState) {
    let mut picked = selection(p, s);
    picked.sort_unstable();
    let Some(&(t, first)) = picked.first() else {
        return;
    };
    let mine: Vec<usize> = picked
        .iter()
        .filter(|&&(x, r)| x == t && p.tracks[x].regions[r].folder.is_none())
        .map(|&(_, r)| r)
        .collect();
    if mine.len() < 2 {
        return;
    }
    let spans: Vec<(f64, f64)> = mine.iter().map(|&r| span(p, (t, r))).collect();
    let start = spans.iter().fold(f64::INFINITY, |a, s| a.min(s.0));
    let end = spans.iter().fold(0.0f64, |a, s| a.max(s.1));
    let takes: Vec<Take> = mine
        .iter()
        .zip(&spans)
        .map(|(&r, &(from, _))| {
            let region = &p.tracks[t].regions[r];
            let by = (from - start) as f32;
            let mut notes = region.notes.clone();
            notes.iter_mut().for_each(|n| n.start += by);
            let mut controls = region.controls.clone();
            controls.iter_mut().for_each(|c| c.start += by);
            Take {
                notes,
                controls,
                audio: region.audio.clone(),
            }
        })
        .collect();
    let folder = TakeFolder::new(takes, (end - start) as f32);
    let mut region = p.tracks[t].regions[first].clone();
    folder.apply(&mut region.notes, &mut region.controls);
    region.audio = folder.takes.last().and_then(|take| take.audio.clone());
    region.folder = Some(folder);
    let bar = p.beats_to_bar(start);
    region.start_bar = bar as f32 + 1.0;
    region.len_bars = (p.beats_to_bar(end) - bar) as f32;
    for &r in mine.iter().rev() {
        p.tracks[t].regions.remove(r);
    }
    p.tracks[t].regions.insert(first, region);
    p.song_rev += 1;
    select(p, s, &[(t, first)]);
}
