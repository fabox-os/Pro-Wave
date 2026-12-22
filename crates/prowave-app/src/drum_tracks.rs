//! The track stack of a Drum Machine (Logic: Drum Machine Designer): every pad with a sound has a
//! subtrack of its own, a real channel strip with effects, sends, output, groups and automation.
//! The Drum Machine's track is the stack's main track: the subtracks play into its bus, so its
//! strip is the sum of the pads.
//!
//! [`Project::sync_pad_tracks`] keeps the subtracks in step with the pads; it runs before every
//! frame's history snapshot and engine sync.

use prowave_engine::drum_machine::{PadKind, PadSettings, NO_CHANNEL, PADS};

use crate::drum_kit::DrumsUse;
use crate::model::{Project, Track, TrackKind};

/// Whether a track can carry a Drum Machine (and so the stack of its pads).
fn plays_drums(t: &Track) -> bool {
    t.drums.is_some() && matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer)
}

/// The main track of a pad stack: a Drum Machine whose pads have their subtracks.
pub fn is_drum_stack(t: &Track) -> bool {
    plays_drums(t) && t.summing_stack
}

/// Whether the pad has a sound, and so a subtrack.
fn has_sound(kit: &DrumsUse, pad: usize) -> bool {
    kit.pads
        .get(pad)
        .is_some_and(|p| p.settings.kind != PadKind::Empty)
}

impl Project {
    /// The Drum Machine track whose stack track `i` is in, for a pad subtrack.
    pub fn drum_parent_of(&self, i: usize) -> Option<usize> {
        let t = self.tracks.get(i)?;
        t.pad?;
        let level = t.indent.checked_sub(1)?;
        let parent = (0..i).rev().find(|&j| self.tracks[j].indent <= level)?;
        let p = &self.tracks[parent];
        (p.indent == level && is_drum_stack(p)).then_some(parent)
    }

    /// The subtrack of pad `pad` of the Drum Machine on track `parent`.
    pub fn pad_track(&self, parent: usize, pad: usize) -> Option<usize> {
        self.pad_tracks(parent)
            .find(|&(_, p)| p == pad)
            .map(|(t, _)| t)
    }

    /// The subtracks of the Drum Machine on track `parent`: `(track, pad)`.
    pub fn pad_tracks(&self, parent: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let end = match self.tracks.get(parent) {
            Some(t) if is_drum_stack(t) => self.folder_end(parent),
            _ => parent,
        };
        let level = self.tracks.get(parent).map_or(0, |t| t.indent);
        (parent + 1..end).filter_map(move |i| {
            let t = &self.tracks[i];
            t.pad
                .filter(|_| t.indent == level.saturating_add(1))
                .map(|p| (i, usize::from(p)))
        })
    }

    /// The strip each pad of the Drum Machine on track `parent` plays into, for the engine.
    pub fn drum_channels(&self, parent: usize) -> [u16; PADS] {
        let mut channels = [NO_CHANNEL; PADS];
        for (track, pad) in self.pad_tracks(parent) {
            if let Some(c) = channels.get_mut(pad) {
                *c = u16::try_from(track).unwrap_or(NO_CHANNEL);
            }
        }
        channels
    }

    /// Mute and Solo of track `i` as its pad stack adds to them: a muted Drum Machine silences
    /// its pads, a soloed one sounds them all, and a soloed pad is heard through it.
    pub(crate) fn drum_mute_solo(&self, i: usize) -> (bool, bool) {
        let Some(t) = self.tracks.get(i) else {
            return (false, false);
        };
        if let Some(parent) = self.drum_parent_of(i) {
            return (self.is_muted(parent), self.is_soloed(parent));
        }
        let soloed_pad = is_drum_stack(t) && self.pad_tracks(i).any(|(c, _)| self.is_soloed(c));
        (false, soloed_pad)
    }

    /// Puts `kit` on track `ti`, renaming the subtracks that are still named after their pads'
    /// old sounds.
    pub fn set_drums(&mut self, ti: usize, kit: DrumsUse) {
        let old = self.tracks.get(ti).and_then(|t| t.drums.clone());
        let renamed: Vec<(usize, String)> = match &old {
            Some(old) => self
                .pad_tracks(ti)
                .filter(|&(t, pad)| self.tracks[t].name == old.pad_label(pad))
                .map(|(t, pad)| (t, kit.pad_label(pad)))
                .collect(),
            None => Vec::new(),
        };
        for (t, name) in renamed {
            self.tracks[t].name = name;
        }
        if let Some(t) = self.tracks.get_mut(ti) {
            t.drums = Some(kit);
        }
    }

    /// Brings up to date what follows from the rest of the project: the pads' tracks and the
    /// notes of Pattern and Drummer regions.
    pub fn follow(&mut self) -> &mut Self {
        self.sync_pad_tracks();
        self.refresh_generated();
        self
    }

    /// Makes every Drum Machine's stack match its pads. Returns whether anything changed.
    pub fn sync_pad_tracks(&mut self) -> bool {
        // Nothing to do in a project without drum machines or their leftovers.
        if !self
            .tracks
            .iter()
            .any(|t| t.pad.is_some() || t.drums.is_some() || is_old_drum_stack(t))
        {
            return false;
        }
        let mut changed = self.unstack_lost_drums();
        changed |= self.make_drum_stacks();
        changed |= self.bring_back_strays();
        let mut i = 0;
        while i < self.tracks.len() {
            if is_drum_stack(&self.tracks[i]) {
                changed |= self.match_pads(i);
            }
            i += 1;
        }
        if changed {
            self.normalize_nesting();
            self.song_rev += 1;
        }
        changed
    }

    /// A stack whose Drum Machine was taken away: its empty pad tracks go, the others stay as
    /// ordinary tracks.
    fn unstack_lost_drums(&mut self) -> bool {
        let mut changed = false;
        let mut i = 0;
        while i < self.tracks.len() {
            if !is_old_drum_stack(&self.tracks[i]) {
                i += 1;
                continue;
            }
            let bus = self.tracks[i].aux_bus;
            let level = self.tracks[i].indent;
            let end = self.folder_end(i);
            for j in (i + 1..end).rev() {
                let t = &mut self.tracks[j];
                if t.pad.take().is_none() {
                    continue;
                }
                if t.output == bus {
                    t.output = 0;
                }
                if t.regions.is_empty() {
                    self.remove_track_at(j);
                } else {
                    self.tracks[j].indent = level;
                }
            }
            let t = &mut self.tracks[i];
            (t.summing_stack, t.aux_bus, t.folded) = (false, 0, false);
            changed = true;
            i += 1;
        }
        changed
    }

    /// Gives every new Drum Machine its bus and makes its track a stack.
    pub(crate) fn make_drum_stacks(&mut self) -> bool {
        let mut changed = false;
        for i in 0..self.tracks.len() {
            let t = &self.tracks[i];
            if !plays_drums(t) || (t.summing_stack && t.aux_bus != 0) {
                continue;
            }
            let Some(bus) = self.free_bus() else {
                continue;
            };
            let t = &mut self.tracks[i];
            (t.summing_stack, t.aux_bus, t.folded) = (true, bus, true);
            changed = true;
        }
        changed
    }

    /// Pad tracks that were dragged out of their stack go back into it (the stack whose bus
    /// they play into, or the only one there is); a track with no stack left is an ordinary
    /// one.
    fn bring_back_strays(&mut self) -> bool {
        let mut changed = false;
        let mut i = 0;
        while i < self.tracks.len() {
            if self.tracks[i].pad.is_none() || self.drum_parent_of(i).is_some() {
                i += 1;
                continue;
            }
            let output = self.tracks[i].output;
            let stacks: Vec<usize> = (0..self.tracks.len())
                .filter(|&j| is_drum_stack(&self.tracks[j]))
                .collect();
            let home = stacks
                .iter()
                .copied()
                .find(|&j| output != 0 && self.tracks[j].aux_bus == output)
                .or_else(|| (stacks.len() == 1).then(|| stacks[0]));
            changed = true;
            let Some(home) = home else {
                self.tracks[i].pad = None;
                continue;
            };
            let level = self.tracks[home].indent.saturating_add(1);
            let end = self.folder_end(home);
            let at = if i < end { end - 1 } else { end };
            self.tracks[i].indent = level;
            self.move_track_to(i, at);
            // The tracks between moved down one; look at this place again.
            if at == i {
                i += 1;
            }
        }
        changed
    }

    /// One track per pad with a sound under the Drum Machine on track `parent`.
    fn match_pads(&mut self, parent: usize) -> bool {
        let mut changed = false;
        let mut have = [false; PADS];
        let found: Vec<(usize, usize)> = self.pad_tracks(parent).collect();
        for &(t, pad) in &found {
            // A pad's track given an instrument of its own plays that: it is an ordinary
            // track of the stack, and the pad is left empty.
            if has_own_instrument(&self.tracks[t]) {
                self.empty_pad_of(t);
                self.tracks[t].pad = None;
                changed = true;
                continue;
            }
            match have.get_mut(pad) {
                Some(seen) if !*seen => *seen = true,
                // A second track for one pad is an ordinary track.
                _ => {
                    self.tracks[t].pad = None;
                    changed = true;
                }
            }
        }
        // Which pads have a sound. (The kit is not cloned: this runs every frame.)
        let Some(kit) = &self.tracks[parent].drums else {
            return changed;
        };
        let sound: [bool; PADS] = std::array::from_fn(|p| has_sound(kit, p));
        for &(t, pad) in found.iter().rev() {
            let track = &self.tracks[t];
            let silent = sound.get(pad) != Some(&true);
            if track.pad.is_some() && silent && track.regions.is_empty() {
                self.remove_track_at(t);
                changed = true;
            }
        }
        let bus = self.tracks[parent].aux_bus;
        for pad in (0..PADS).filter(|&p| !have[p] && sound[p]) {
            let at = self
                .pad_tracks(parent)
                .find(|&(_, p)| p > pad)
                .map_or_else(|| self.folder_end(parent), |(t, _)| t);
            let name = self.tracks[parent]
                .drums
                .as_ref()
                .map_or_else(String::new, |k| k.pad_label(pad));
            let mut t = Track::new(name, TrackKind::Instrument);
            t.indent = self.tracks[parent].indent.saturating_add(1);
            t.color = self.tracks[parent].color;
            t.pad = u8::try_from(pad).ok();
            t.output = bus;
            self.insert_track_at(at, t);
            changed = true;
        }
        changed
    }

    /// Puts `t` at `at`, keeping what points at tracks right.
    fn insert_track_at(&mut self, at: usize, t: Track) {
        self.tracks.insert(at, t);
        self.vca_inserted(at);
        if self.selected_track >= at {
            self.selected_track += 1;
        }
    }

    fn remove_track_at(&mut self, at: usize) {
        self.tracks.remove(at);
        self.vca_removed(at);
        if self.selected_track > at {
            self.selected_track -= 1;
        }
        self.selected_track = self.selected_track.min(self.tracks.len().saturating_sub(1));
    }

    /// Moves track `from` so that it ends up at `to`.
    fn move_track_to(&mut self, from: usize, to: usize) {
        if from == to {
            return;
        }
        let selected = self.selected_track == from;
        let t = self.tracks.remove(from);
        let place = |v: usize| {
            if v == from {
                return to;
            }
            let after = v - usize::from(v > from);
            after + usize::from(after >= to)
        };
        self.tracks.insert(to, t);
        for t in &mut self.tracks {
            t.vca = t.vca.map(place);
        }
        self.selected_track = if selected {
            to
        } else {
            place(self.selected_track)
        };
    }

    /// Deleting a pad's subtrack empties the pad.
    pub(crate) fn empty_pad_of(&mut self, i: usize) {
        let Some(parent) = self.drum_parent_of(i) else {
            return;
        };
        let Some(pad) = self.tracks[i].pad.map(usize::from) else {
            return;
        };
        if let Some(p) = self.tracks[parent]
            .drums
            .as_mut()
            .and_then(|k| k.pads.get_mut(pad))
        {
            p.settings = PadSettings {
                choke: 0,
                ..PadKind::Empty.settings()
            };
            p.sampler = None;
        }
    }

    /// Track > Delete Track on a Drum Machine's stack: the pads' tracks go with it, except those
    /// with regions, which stay as ordinary tracks.
    pub(crate) fn delete_drum_stack(&mut self, parent: usize) -> bool {
        let bus = self.tracks[parent].aux_bus;
        let level = self.tracks[parent].indent;
        let end = self.folder_end(parent);
        if end - parent >= self.tracks.len()
            && self.tracks[parent + 1..end]
                .iter()
                .all(|t| t.regions.is_empty())
        {
            return false;
        }
        for j in (parent + 1..end).rev() {
            let pad_track = self.tracks[j].pad.take().is_some();
            if pad_track && self.tracks[j].regions.is_empty() {
                self.remove_track_at(j);
                continue;
            }
            let t = &mut self.tracks[j];
            t.indent = t.indent.saturating_sub(1).max(level);
            if t.output == bus {
                t.output = 0;
            }
        }
        self.remove_track_at(parent);
        self.normalize_nesting();
        self.song_rev += 1;
        true
    }

    /// A copy of the Drum Machine on track `parent` with its pads' tracks, under it, playing
    /// into a bus of its own. `content` also copies the regions.
    pub(crate) fn duplicate_drum_stack(&mut self, parent: usize, content: bool) -> bool {
        if !self.tracks.get(parent).is_some_and(is_drum_stack) {
            return false;
        }
        let Some(bus) = self.free_bus() else {
            return false;
        };
        let old = self.tracks[parent].aux_bus;
        let end = self.folder_end(parent);
        let mut copies: Vec<Track> = self.tracks[parent..end].to_vec();
        for t in &mut copies {
            if t.output == old {
                t.output = bus;
            }
            if !content {
                t.regions.clear();
                t.live.clear();
            }
        }
        if let Some(main) = copies.first_mut() {
            main.aux_bus = bus;
            let taken: Vec<&str> = self.tracks.iter().map(|t| t.name.as_str()).collect();
            let name = (2..)
                .map(|n| format!("{} {n}", main.name))
                .find(|name| !taken.contains(&name.as_str()));
            if let Some(name) = name {
                main.name = name;
            }
        }
        for (k, t) in copies.into_iter().enumerate() {
            self.insert_track_at(end + k, t);
        }
        self.selected_track = end;
        self.song_rev += 1;
        true
    }
}

impl Track {
    /// A copy of a pad's track is an ordinary track: two tracks cannot play one pad.
    pub fn without_pad(self) -> Self {
        Self { pad: None, ..self }
    }
}

fn has_own_instrument(t: &Track) -> bool {
    t.hosted_instrument != 0
        || t.acoustic.is_some()
        || t.drums.is_some()
        || t.deepwater.is_some()
        || t.sampler.is_some()
        || t.epiano.is_some()
        || t.soundfont.is_some()
        || t.synth.is_some()
}

/// A stack that was made for a Drum Machine that is gone.
fn is_old_drum_stack(t: &Track) -> bool {
    t.summing_stack && t.kind != TrackKind::Aux && !plays_drums(t)
}

#[cfg(test)]
mod tests;
