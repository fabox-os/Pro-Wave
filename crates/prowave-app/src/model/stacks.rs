//! Track stacks and folders: which tracks lie inside which, Create Track Stack and releasing
//! one.

use super::*;

impl Project {
    /// Index just past the last track inside folder `i` (a track with a higher nesting level
    /// than the folder, directly after it). For a track that is not a folder this is `i + 1`.
    pub fn folder_end(&self, i: usize) -> usize {
        let level = self.tracks[i].indent;
        let mut end = i + 1;
        while end < self.tracks.len() && self.tracks[end].indent > level {
            end += 1;
        }
        end
    }

    /// Whether track `i` is hidden because a folder around it is folded.
    pub fn hidden_by_fold(&self, i: usize) -> bool {
        let mut level = self.tracks[i].indent;
        for j in (0..i).rev() {
            let t = &self.tracks[j];
            if t.indent < level {
                if t.is_stack_parent() && t.folded {
                    return true;
                }
                level = t.indent;
            }
        }
        false
    }

    /// Track > Create Track Stack: puts the tracks `picked` into a new stack. The parent goes
    /// above the first of them, at the nesting level they had, and each picked track (with the
    /// tracks nested under it) moves in under the parent, one level deeper. A picked track that
    /// lies inside another picked one moves with it. A folder stack (`summing` false) is a
    /// `Folder` track. A Summing Stack is an Aux strip that listens to a bus no other strip
    /// uses, and the picked tracks send their output to that bus. Returns the parent's index
    /// and selects it, or `None` (changing nothing) when no track is picked or no bus is free.
    pub fn create_track_stack(&mut self, picked: &[usize], summing: bool) -> Option<usize> {
        let mut sel: Vec<usize> = picked
            .iter()
            .copied()
            .filter(|&i| i < self.tracks.len())
            .collect();
        sel.sort_unstable();
        sel.dedup();
        let mut blocks: Vec<(usize, usize)> = Vec::new();
        for i in sel {
            if blocks.last().is_some_and(|&(_, end)| i < end) {
                continue;
            }
            blocks.push((i, self.folder_end(i)));
        }
        let at = blocks.first()?.0;
        let level = blocks.iter().map(|&(s, _)| self.tracks[s].indent).min()?;
        let bus = if summing {
            Some(self.free_bus()?)
        } else {
            None
        };
        let len = self.tracks.len();
        let mut in_block = vec![false; len];
        let mut block_root = vec![false; len];
        // How far each block's tracks move in nesting: its first track ends one level under the parent.
        let mut moved_by = vec![0i32; len];
        for &(s, e) in &blocks {
            block_root[s] = true;
            let delta = i32::from(level) + 1 - i32::from(self.tracks[s].indent);
            for j in s..e {
                in_block[j] = true;
                moved_by[j] = delta;
            }
        }
        // The new order: what is before the first block, the parent (None), the blocks, the rest.
        let mut order: Vec<Option<usize>> = (0..at).map(Some).collect();
        order.push(None);
        for &(s, e) in &blocks {
            order.extend((s..e).map(Some));
        }
        order.extend((at..len).filter(|&j| !in_block[j]).map(Some));
        let mut new_index = vec![0usize; len];
        for (k, o) in order.iter().enumerate() {
            if let Some(j) = *o {
                new_index[j] = k;
            }
        }

        // Numbered among the stacks of the same type.
        let n = self
            .tracks
            .iter()
            .filter(|t| {
                if summing {
                    t.summing_stack && t.drums.is_none()
                } else {
                    t.kind == TrackKind::Folder
                }
            })
            .count()
            + 1;
        let mut parent = if summing {
            Track::new(format!("Sub {n}"), TrackKind::Aux)
        } else {
            Track::new(format!("Folder {n}"), TrackKind::Folder)
        };
        parent.indent = level;
        parent.color = STACK_COLOR;
        parent.summing_stack = summing;
        parent.aux_bus = bus.unwrap_or(0);

        let mut old: Vec<Option<Track>> = std::mem::take(&mut self.tracks)
            .into_iter()
            .map(Some)
            .collect();
        let mut tracks: Vec<Track> = Vec::with_capacity(len + 1);
        let mut parent = Some(parent);
        for o in order {
            match o {
                None => tracks.extend(parent.take()),
                Some(j) => {
                    let Some(mut t) = old[j].take() else {
                        continue;
                    };
                    t.indent = (i32::from(t.indent) + moved_by[j]).clamp(0, 255) as u8;
                    t.vca = t.vca.and_then(|v| new_index.get(v).copied());
                    // The children of a summing stack play into its bus. Only strips have an
                    // output to send there: a track stack has no sound of its own.
                    if let (Some(bus), true) = (bus, block_root[j]) {
                        if !matches!(t.kind, TrackKind::Folder | TrackKind::Vca) {
                            t.output = bus;
                        }
                    }
                    tracks.push(t);
                }
            }
        }
        self.tracks = tracks;
        self.selected_track = at;
        self.normalize_nesting();
        self.song_rev += 1;
        Some(at)
    }

    /// A bus number nothing uses yet: no Aux strip listens to it, no track plays into it and no
    /// send goes to it. The highest such number, so the low numbers stay free for the user's own
    /// sends. `None` when every bus is in use.
    pub fn free_bus(&self) -> Option<u16> {
        (1..=prowave_engine::MAX_BUSES as u16).rev().find(|&b| {
            !self.bus_has_aux(b)
                && self
                    .tracks
                    .iter()
                    .all(|t| t.output != b && t.sends.iter().all(|s| s.bus != Some(b)))
        })
    }

    /// Track > Release Track Stack: removes the stack parent `i` (a folder or a Summing Stack) and
    /// lifts the tracks inside it one level. A child of a Summing Stack goes back to Stereo Out.
    /// Returns false (and changes nothing) when `i` is not a stack parent.
    pub fn release_track_stack(&mut self, i: usize) -> bool {
        // A Drum Machine's stack is the instrument itself; it goes with Delete Track.
        let releasable = |t: &Track| t.is_stack_parent() && !crate::drum_tracks::is_drum_stack(t);
        if !self.tracks.get(i).is_some_and(releasable) {
            return false;
        }
        let bus = self.aux_bus_of(i);
        let end = self.folder_end(i);
        for t in &mut self.tracks[i + 1..end] {
            t.indent = t.indent.saturating_sub(1);
            if bus != 0 && t.output == bus {
                t.output = 0;
            }
        }
        self.tracks.remove(i);
        self.vca_removed(i);
        if self.selected_track > i {
            self.selected_track -= 1;
        }
        self.selected_track = self.selected_track.min(self.tracks.len().saturating_sub(1));
        self.song_rev += 1;
        true
    }
}
