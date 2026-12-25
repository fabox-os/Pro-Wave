//! The tracks of a project as a mixer: names, groups, VCAs, buses, mute, solo and nesting.
use super::*;

impl Project {
    /// Appends a new track of `kind` (named "Aux 1", "Inst 3"...), selects it and tells the
    /// engine the song changed. Returns its index.
    /// Whether an Aux strip listens to `bus`.
    pub fn bus_has_aux(&self, bus: u16) -> bool {
        bus != 0 && (0..self.tracks.len()).any(|i| self.aux_bus_of(i) == bus)
    }

    /// Logic's answer to a send to a bus nothing listens to: a new Aux strip whose input is
    /// that bus. The selected track stays the one it was. Returns the Aux strip's place, or
    /// `None` when the bus already has one (or is no bus).
    pub fn add_aux_for_bus(&mut self, bus: u16) -> Option<usize> {
        if bus == 0 || usize::from(bus) > prowave_engine::MAX_BUSES || self.bus_has_aux(bus) {
            return None;
        }
        let selected = self.selected_track;
        let i = self.add_track(TrackKind::Aux);
        self.tracks[i].aux_bus = bus;
        self.selected_track = selected;
        Some(i)
    }

    pub fn add_track(&mut self, kind: TrackKind) -> usize {
        let n = self.tracks.iter().filter(|t| t.kind == kind).count() + 1;
        let name = match kind {
            TrackKind::Instrument => format!("Inst {n}"),
            TrackKind::Audio => format!("Audio {n}"),
            TrackKind::Drummer => format!("Drummer {n}"),
            TrackKind::Aux => format!("Aux {n}"),
            TrackKind::Folder => format!("Folder {n}"),
            TrackKind::Vca => format!("VCA {n}"),
            TrackKind::ExternalMidi => format!("External MIDI {n}"),
            TrackKind::Aria => format!("Aria {n}"),
            TrackKind::Bus => format!("Bus {n}"),
            TrackKind::Output => format!("Output {n}"),
        };
        self.tracks.push(Track::new(name, kind));
        self.selected_track = self.tracks.len() - 1;
        self.song_rev += 1;
        self.selected_track
    }

    /// The channel name the Inspector shows for track `i`: "Audio 2", "Aux 1" or "Inst 3",
    /// counting the tracks of the same class up to and including it.
    pub fn channel_name(&self, i: usize) -> String {
        let class = |k: TrackKind| match k {
            TrackKind::Audio => 0,
            TrackKind::Aux => 1,
            _ => 2,
        };
        let c = class(self.tracks[i].kind);
        let nth = self.tracks[..=i]
            .iter()
            .filter(|t| class(t.kind) == c)
            .count();
        let label = ["Audio", "Aux", "Inst"][c];
        format!("{label} {nth}")
    }

    /// Keeps VCA assignments pointing at the right tracks after a track was inserted at `at`.
    pub fn vca_inserted(&mut self, at: usize) {
        for t in &mut self.tracks {
            if let Some(v) = t.vca.as_mut() {
                if *v >= at {
                    *v += 1;
                }
            }
        }
    }

    /// Keeps VCA assignments right after track `removed` was taken out: tracks that were
    /// assigned to it have no VCA any more.
    pub fn vca_removed(&mut self, removed: usize) {
        for t in &mut self.tracks {
            t.vca = match t.vca {
                Some(v) if v == removed => None,
                Some(v) if v > removed => Some(v - 1),
                other => other,
            };
        }
    }

    /// The VCA track that controls track `i`, if it has one.
    pub fn vca_of(&self, i: usize) -> Option<&Track> {
        let t = self.tracks.get(i)?;
        let vca = self.tracks.get(t.vca?)?;
        (vca.kind == TrackKind::Vca && t.kind != TrackKind::Vca).then_some(vca)
    }

    /// Assigns track `i` to the VCA track `vca` (or to none). Only a track that is not a VCA
    /// itself can be assigned, and only to a VCA track; returns whether it changed.
    pub fn assign_vca(&mut self, i: usize, vca: Option<usize>) -> bool {
        let valid =
            vca.is_none_or(|v| self.tracks.get(v).is_some_and(|t| t.kind == TrackKind::Vca));
        match self.tracks.get(i) {
            Some(t) if valid && t.kind != TrackKind::Vca && t.vca != vca => {
                self.tracks[i].vca = vca;
                true
            }
            _ => false,
        }
    }

    /// Takes group `g` away; its tracks are left without one, and the groups after it move up.
    pub fn delete_group(&mut self, g: usize) {
        if g >= self.groups.len() {
            return;
        }
        self.groups.remove(g);
        for t in self.tracks.iter_mut() {
            t.group = match t.group {
                Some(x) if x == g => None,
                Some(x) if x > g => Some(x - 1),
                other => other,
            };
        }
    }

    /// The other tracks of track `i`'s group, when the group has the attribute `attr` (a
    /// function of the group).
    pub fn group_mates(&self, i: usize, attr: impl Fn(&MixGroup) -> bool) -> Vec<usize> {
        let Some(g) = self.tracks.get(i).and_then(|t| t.group) else {
            return Vec::new();
        };
        if self.groups_off || !self.groups.get(g).is_some_and(attr) {
            return Vec::new();
        }
        (0..self.tracks.len())
            .filter(|j| *j != i && self.tracks[*j].group == Some(g))
            .collect()
    }

    /// Sets Mute on track `i` and on the tracks of its group, if the group has Mute.
    pub fn set_mute(&mut self, i: usize, on: bool) {
        for j in std::iter::once(i).chain(self.group_mates(i, |g| g.mute)) {
            if let Some(t) = self.tracks.get_mut(j) {
                t.mute = on;
            }
        }
    }

    /// Sets Solo on track `i` and on the tracks of its group, if the group has Solo.
    pub fn set_solo(&mut self, i: usize, on: bool) {
        for j in std::iter::once(i).chain(self.group_mates(i, |g| g.solo)) {
            if let Some(t) = self.tracks.get_mut(j) {
                t.solo = on;
            }
        }
    }

    /// The bus an Aux strip listens to: an Aux strip made for a bus says which, the others
    /// take the bus of their rank among them (Aux 1 takes Bus 1, the next Aux Bus 2, and so on
    /// up to [`prowave_engine::MAX_BUSES`]). 0 for any other strip, and for an Aux strip past
    /// that.
    pub fn aux_bus_of(&self, i: usize) -> u16 {
        match self.tracks.get(i) {
            // An Aux strip made for a bus (a send to a bus nothing listened to) says which.
            Some(t) if t.kind == TrackKind::Aux && t.aux_bus != 0 => t.aux_bus,
            // A Drum Machine's stack listens to the bus its pads' tracks play into.
            Some(t) if crate::drum_tracks::is_drum_stack(t) => t.aux_bus,
            Some(t) if t.kind == TrackKind::Aux => {
                let n = self.tracks[..=i]
                    .iter()
                    .filter(|t| t.kind == TrackKind::Aux && t.aux_bus == 0)
                    .count();
                if n <= prowave_engine::MAX_BUSES {
                    n as u16
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    /// Makes Aux strip `i` listen to `bus` (its Input slot's Bus menu). The Aux strips that
    /// listen to the bus of their rank are counted by rank, so they get their buses written
    /// down first: picking a bus for one of them does not move the others.
    pub fn set_aux_bus(&mut self, i: usize, bus: u16) {
        let is_aux = |t: &Track| t.kind == TrackKind::Aux;
        if !self.tracks.get(i).is_some_and(is_aux)
            || !(1..=prowave_engine::MAX_BUSES as u16).contains(&bus)
        {
            return;
        }
        let ranked: Vec<(usize, u16)> = (0..self.tracks.len())
            .filter(|&j| j != i && is_aux(&self.tracks[j]) && self.tracks[j].aux_bus == 0)
            .map(|j| (j, self.aux_bus_of(j)))
            .collect();
        for (j, listens) in ranked {
            self.tracks[j].aux_bus = listens;
        }
        self.tracks[i].aux_bus = bus;
    }

    /// Whether track `i` is muted, by its own Mute or by its VCA's.
    pub fn is_muted(&self, i: usize) -> bool {
        self.tracks.get(i).is_some_and(|t| t.mute) || self.vca_of(i).is_some_and(|v| v.mute)
    }

    /// Whether track `i` is soloed, by its own Solo or by its VCA's. A VCA track is never
    /// soloed itself: it makes no sound, its Solo reaches the tracks assigned to it.
    pub fn is_soloed(&self, i: usize) -> bool {
        self.tracks
            .get(i)
            .is_some_and(|t| t.kind != TrackKind::Vca && t.solo)
            || self.vca_of(i).is_some_and(|v| v.solo)
    }

    /// Whether any track is soloed (the others then fall silent).
    pub fn any_solo(&self) -> bool {
        (0..self.tracks.len()).any(|i| self.is_soloed(i))
    }

    /// What the engine mixes track `i` with: its level plus its VCA's, and Mute and Solo from
    /// the track or its VCA. A VCA track itself is left at unity: it has no sound.
    pub fn track_mix_of(&self, i: usize) -> (f32, bool, bool) {
        let Some(t) = self.tracks.get(i) else {
            return (0.0, false, false);
        };
        if t.kind == TrackKind::Vca {
            return (0.0, false, false);
        }
        let vca_db = self.vca_of(i).map_or(0.0, |v| v.volume_db);
        let folder_db = self.folder_db_of(i);
        let (mute, solo) = self.drum_mute_solo(i);
        (
            t.volume_db + vca_db + folder_db,
            self.is_muted(i) || mute,
            self.is_soloed(i) || solo,
        )
    }

    /// The level the folder tracks around track `i` add to it: the volume of each folder track
    /// (Logic: a folder's fader scales everything inside it). A Summing Stack's fader is the
    /// level of its own bus, so it adds nothing here.
    pub fn folder_db_of(&self, i: usize) -> f32 {
        let Some(t) = self.tracks.get(i) else {
            return 0.0;
        };
        let mut level = t.indent;
        let mut db = 0.0;
        for j in (0..i).rev() {
            if level == 0 {
                break;
            }
            let u = &self.tracks[j];
            if u.indent < level {
                if u.kind == TrackKind::Folder {
                    db += u.volume_db;
                }
                level = u.indent;
            }
        }
        db
    }

    /// Track > Delete Track: removes track `i` with its regions. Deleting a folder keeps the
    /// tracks inside it (as Release Track Stack does). The last track cannot be deleted, so
    /// there is always a selected track; returns false then and when `i` does not exist.
    pub fn delete_track(&mut self, i: usize) -> bool {
        if i >= self.tracks.len() || self.tracks.len() == 1 {
            return false;
        }
        if crate::drum_tracks::is_drum_stack(&self.tracks[i]) {
            return self.delete_drum_stack(i);
        }
        if self.tracks[i].is_stack_parent() {
            return self.release_track_stack(i);
        }
        self.empty_pad_of(i);
        self.tracks.remove(i);
        self.vca_removed(i);
        if self.selected_track > i {
            self.selected_track -= 1;
        }
        self.selected_track = self.selected_track.min(self.tracks.len() - 1);
        self.normalize_nesting();
        self.song_rev += 1;
        true
    }

    /// Sets Mute and/or Solo on folder `i` and on every track inside it, as a folder's M and S
    /// buttons do.
    pub fn set_folder_flags(&mut self, i: usize, mute: Option<bool>, solo: Option<bool>) {
        let end = self.folder_end(i);
        for t in &mut self.tracks[i..end] {
            t.mute = mute.unwrap_or(t.mute);
            t.solo = solo.unwrap_or(t.solo);
        }
    }

    /// Repairs folder nesting: a track can sit at most one level below the track before it,
    /// and only when that one is a `Folder`. Run after loading a file that may be hand-edited.
    pub fn normalize_nesting(&mut self) {
        let mut allowed = 0u8;
        for t in &mut self.tracks {
            t.indent = t.indent.min(allowed);
            allowed = t.indent + u8::from(t.is_stack_parent());
        }
    }
}
