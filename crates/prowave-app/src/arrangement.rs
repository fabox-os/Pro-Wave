//! The sections of the Arrangement track (Intro, Verse, Chorus…) and what Logic lets you do
//! with them. A section is a whole number of bars; sections never overlap. Moving, copying,
//! swapping or deleting one takes its content along (`arrangement_ripple.rs`). The track is
//! drawn and edited in `arrangement_track.rs`.
use crate::arrangement_ripple::{self as ripple, Piece};
use crate::model::{Project, MARKER_COLORS};
use egui::Color32;

/// Logic's length of a new section, in bars.
pub const NEW_LEN: u32 = 8;
/// The most sections a project keeps.
pub const MAX_SECTIONS: usize = 512;
/// The last bar a section may reach.
pub const MAX_BAR: u32 = 100_000;

#[derive(Clone, PartialEq, Debug)]
pub struct Section {
    /// First bar, counted from 0.
    pub start_bar: u32,
    pub len_bars: u32,
    pub name: String,
    pub color: Color32,
}

impl Section {
    /// The bar after the last one.
    pub fn end_bar(&self) -> u32 {
        self.start_bar + self.len_bars
    }
}

impl Project {
    /// The section that holds bar `bar` (counted from 0).
    pub fn section_at(&self, bar: u32) -> Option<usize> {
        self.arrangement
            .iter()
            .position(|s| s.start_bar <= bar && bar < s.end_bar())
    }

    /// The bar after the last section.
    pub fn arrangement_end(&self) -> u32 {
        self.arrangement
            .iter()
            .map(Section::end_bar)
            .max()
            .unwrap_or(0)
    }

    /// Adds a section from `bar`, or after the last one, [`NEW_LEN`] bars long or up to the
    /// next section. Returns its index (`None` when the bar is taken or there is no room).
    pub fn add_section(&mut self, bar: Option<u32>, name: &str) -> Option<usize> {
        let bar = bar.unwrap_or_else(|| self.arrangement_end());
        if self.arrangement.len() >= MAX_SECTIONS
            || bar >= MAX_BAR
            || self.section_at(bar).is_some()
        {
            return None;
        }
        let next = self
            .arrangement
            .iter()
            .map(|s| s.start_bar)
            .filter(|s| *s > bar)
            .min()
            .unwrap_or(MAX_BAR);
        let i = self.arrangement.partition_point(|s| s.start_bar < bar);
        let color = MARKER_COLORS[self.arrangement.len() % MARKER_COLORS.len()];
        self.arrangement.insert(
            i,
            Section {
                start_bar: bar,
                len_bars: NEW_LEN.min(next - bar),
                name: name.to_string(),
                color,
            },
        );
        Some(i)
    }

    /// Sets the length of section `i`, as far as the next one. The content stays where it is.
    pub fn resize_section(&mut self, i: usize, len: u32) {
        let next = self.arrangement.get(i + 1).map_or(MAX_BAR, |s| s.start_bar);
        if let Some(s) = self.arrangement.get_mut(i) {
            s.len_bars = len.clamp(1, (next - s.start_bar).max(1));
        }
    }

    /// Sorts the sections and drops what cannot be: empty, overlapping, too many.
    pub fn tidy_arrangement(&mut self) {
        self.arrangement
            .retain(|s| s.len_bars > 0 && s.start_bar < MAX_BAR);
        self.arrangement.sort_by_key(|s| s.start_bar);
        let mut end = 0;
        self.arrangement.retain_mut(|s| {
            if s.start_bar < end {
                return false;
            }
            s.len_bars = s.len_bars.min(MAX_BAR - s.start_bar);
            end = s.end_bar();
            true
        });
        self.arrangement.truncate(MAX_SECTIONS);
    }
}

/// The span of section `i`, when there is one.
fn span(p: &Project, i: usize) -> Option<(u32, u32)> {
    p.arrangement.get(i).map(|s| (s.start_bar, s.end_bar()))
}

/// Whether `bar` is inside a section, away from its edges.
fn splits_a_section(p: &Project, bar: u32) -> bool {
    p.arrangement
        .iter()
        .any(|s| s.start_bar < bar && bar < s.end_bar())
}

/// Moves section `i` and what is in it to bar `to`: what was there and after moves right, and
/// the gap the section leaves closes. Returns whether anything moved.
pub(crate) fn move_section(p: &mut Project, i: usize, to: u32) -> bool {
    let Some((s, e)) = span(p, i) else {
        return false;
    };
    if (s..=e).contains(&to) || splits_a_section(p, to) {
        return false;
    }
    let (pieces, tail) = if to < s {
        ([Piece(0, to), Piece(s, e), Piece(to, s)], e)
    } else {
        ([Piece(0, s), Piece(e, to), Piece(s, e)], to)
    };
    ripple::rearrange(p, &pieces, tail);
    true
}

/// Puts a copy of section `i` and what is in it at bar `to`; what was there and after moves
/// right.
pub(crate) fn copy_section(p: &mut Project, i: usize, to: u32) -> bool {
    let Some((s, e)) = span(p, i) else {
        return false;
    };
    if splits_a_section(p, to) || to + (e - s) >= MAX_BAR || p.arrangement.len() >= MAX_SECTIONS {
        return false;
    }
    ripple::rearrange(p, &[Piece(0, to), Piece(s, e)], to);
    true
}

/// Sections `i` and `j` change places, content and all.
pub(crate) fn swap_sections(p: &mut Project, i: usize, j: usize) -> bool {
    let (i, j) = (i.min(j), i.max(j));
    let (Some((s1, e1)), Some((s2, e2))) = (span(p, i), span(p, j)) else {
        return false;
    };
    if i == j {
        return false;
    }
    let pieces = [Piece(0, s1), Piece(s2, e2), Piece(e1, s2), Piece(s1, e1)];
    ripple::rearrange(p, &pieces, e2);
    true
}

/// Removes section `i` with what is in it; what follows moves left.
pub(crate) fn delete_section(p: &mut Project, i: usize) -> bool {
    let Some((s, e)) = span(p, i) else {
        return false;
    };
    ripple::rearrange(p, &[Piece(0, s)], e);
    true
}

/// Whether any region plays inside section `i`.
pub(crate) fn has_regions(p: &Project, i: usize) -> bool {
    let Some((s, e)) = span(p, i) else {
        return false;
    };
    let (from, to) = (p.bar_to_beats(f64::from(s)), p.bar_to_beats(f64::from(e)));
    p.tracks
        .iter()
        .flat_map(|t| &t.regions)
        .any(|r| p.region_start_beats(r) < to - 1e-6 && p.region_loop_end_beats(r) > from + 1e-6)
}

/// Empties section `i`: its regions go, the rest of the song stays.
pub(crate) fn clear_section(p: &mut Project, i: usize) -> bool {
    let Some((s, e)) = span(p, i) else {
        return false;
    };
    if !has_regions(p, i) {
        return false;
    }
    ripple::clear(p, s, e);
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::chords::Chord;
    use crate::model::{AutoTarget, Note, TrackKind};

    /// Three sections of two bars (A, B, C); a region, a marker and a chord at the start of
    /// each, a volume point in each.
    fn song() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        for (i, name) in ["A", "B", "C"].into_iter().enumerate() {
            let bar = i as u32 * 2;
            p.add_section(Some(bar), name).unwrap();
            p.resize_section(i, 2);
            let ri = p.add_midi_region(0, bar as f32 + 1.0, 2.0).unwrap();
            let r = &mut p.tracks[0].regions[ri];
            r.name = name.into();
            r.notes = vec![Note {
                start: 0.0,
                len: 1.0,
                pitch: 60 + i as u8,
                vel: 100,
                art: 0,
                chan: 0,
            }];
            let beat = f64::from(bar) * 4.0;
            p.add_marker(beat);
            p.markers[i].name = name.into();
            p.chords.push(Chord::parse("C", beat, 4.0).unwrap());
            p.chords[i].root = i as u8;
            p.tracks[0]
                .auto
                .set_point(AutoTarget::Volume, beat + 1.0, -(i as f32));
        }
        p
    }

    fn order(p: &Project) -> String {
        let mut regions: Vec<_> = p.tracks[0].regions.iter().collect();
        regions.sort_by(|a, b| a.start_bar.total_cmp(&b.start_bar));
        regions
            .iter()
            .map(|r| format!("{}@{} ", r.name, r.start_bar))
            .collect()
    }

    fn names(p: &Project) -> String {
        p.arrangement
            .iter()
            .map(|s| format!("{}@{} ", s.name, s.start_bar))
            .collect()
    }

    #[test]
    fn chords_and_sections_are_saved_with_the_project() {
        let p = song();
        let (doc, _) = crate::project_io::to_doc(&p);
        let text = serde_json::to_string(&doc).unwrap();
        let back = serde_json::from_str(&text).unwrap();
        let ctx = egui::Context::default();
        let (loaded, _) = crate::project_io::from_doc(&back, std::path::Path::new("."), &ctx);
        assert_eq!(loaded.arrangement, p.arrangement);
        assert_eq!(loaded.chords, p.chords);
        // A project saved before the two tracks has neither; nonsense is left out.
        let old: prowave_project::ProjectDoc = serde_json::from_str("{}").unwrap();
        assert!(old.chords.is_empty() && old.arrangement.is_empty());
        let odd: prowave_project::ProjectDoc = serde_json::from_str(
            r#"{"chords":[{"beat":-1.0,"len":4.0},{"beat":0.0,"len":1e300,"root":250,
                "quality":"??","bass":200}],
                "arrangement":[{"start_bar":4294967295,"len_bars":4294967295},
                {"start_bar":2,"len_bars":0},{"start_bar":3,"len_bars":4294967295}]}"#,
        )
        .unwrap();
        let (loaded, _) = crate::project_io::from_doc(&odd, std::path::Path::new("."), &ctx);
        assert_eq!(loaded.chords.len(), 1);
        assert!(loaded.chords[0].root < 12 && loaded.chords[0].bass < Some(12));
        assert_eq!(loaded.arrangement.len(), 1);
        assert_eq!(loaded.arrangement[0].end_bar(), MAX_BAR);
    }

    #[test]
    fn a_section_is_eight_bars_or_up_to_the_next() {
        let mut p = Project::empty();
        assert_eq!(p.add_section(None, "Intro"), Some(0));
        assert_eq!(p.add_section(None, "Verse"), Some(1));
        assert_eq!(p.arrangement[1].start_bar, 8);
        assert_eq!(p.add_section(Some(20), "End"), Some(2));
        assert_eq!(p.add_section(Some(17), "Bridge"), Some(2));
        assert_eq!(p.arrangement[2].len_bars, 3);
        assert_eq!(p.add_section(Some(1), "No"), None, "taken");
        p.resize_section(0, 30);
        assert_eq!(p.arrangement[0].len_bars, 8, "up to the next one");
        p.resize_section(0, 0);
        assert_eq!(p.arrangement[0].len_bars, 1);
    }

    #[test]
    fn moving_a_section_takes_its_content_and_closes_the_gap() {
        let mut p = song();
        assert!(move_section(&mut p, 2, 0));
        assert_eq!(order(&p), "C@1 A@3 B@5 ");
        assert_eq!(names(&p), "C@0 A@2 B@4 ");
        let markers: Vec<(&str, f64)> = p
            .markers
            .iter()
            .map(|m| (m.name.as_str(), m.beat))
            .collect();
        assert_eq!(markers, vec![("C", 0.0), ("A", 8.0), ("B", 16.0)]);
        let chords: Vec<(u8, f64)> = p.chords.iter().map(|c| (c.root, c.beat)).collect();
        assert_eq!(chords, vec![(2, 0.0), (0, 8.0), (1, 16.0)]);
        let volume = |beat| prowave_engine::lane_value(&p.tracks[0].auto.volume, beat).unwrap();
        assert_eq!((volume(1.0), volume(9.0), volume(17.0)), (-2.0, 0.0, -1.0));
        // Back again, moving right.
        assert!(move_section(&mut p, 0, 6));
        assert_eq!(order(&p), "A@1 B@3 C@5 ");
        assert_eq!(names(&p), "A@0 B@2 C@4 ");
        // Onto itself, or into the middle of another: nothing.
        assert!(!move_section(&mut p, 1, 2) && !move_section(&mut p, 1, 4));
        assert!(!move_section(&mut p, 0, 5));
    }

    #[test]
    fn copying_a_section_makes_room_for_it() {
        let mut p = song();
        assert!(copy_section(&mut p, 0, 4));
        assert_eq!(order(&p), "A@1 B@3 A@5 C@7 ");
        assert_eq!(names(&p), "A@0 B@2 A@4 C@6 ");
        assert_eq!(p.markers.len(), 4);
        assert_eq!(p.chords.len(), 4);
        assert_eq!(p.tracks[0].regions.len(), 4);
    }

    #[test]
    fn sections_swap_and_delete_with_their_content() {
        let mut p = song();
        assert!(swap_sections(&mut p, 0, 2));
        assert_eq!(order(&p), "C@1 B@3 A@5 ");
        assert_eq!(names(&p), "C@0 B@2 A@4 ");
        assert!(delete_section(&mut p, 1));
        assert_eq!(order(&p), "C@1 A@3 ");
        assert_eq!(names(&p), "C@0 A@2 ");
        assert_eq!(p.chords.len(), 2);
    }

    #[test]
    fn clearing_a_section_removes_its_regions_only() {
        let mut p = song();
        assert!(has_regions(&p, 1));
        assert!(clear_section(&mut p, 1));
        assert_eq!(order(&p), "A@1 C@5 ");
        assert_eq!(names(&p), "A@0 B@2 C@4 ");
        assert_eq!(p.markers.len(), 3);
        assert!(!has_regions(&p, 1) && !clear_section(&mut p, 1));
    }

    #[test]
    fn a_region_over_a_boundary_is_cut_there() {
        let mut p = song();
        p.tracks[0].regions.clear();
        let ri = p.add_midi_region(0, 2.0, 2.0).unwrap();
        p.tracks[0].regions[ri].notes = vec![
            Note {
                start: 0.0,
                len: 1.0,
                pitch: 60,
                vel: 100,
                art: 0,
                chan: 0,
            },
            Note {
                start: 5.0,
                len: 1.0,
                pitch: 62,
                vel: 100,
                art: 0,
                chan: 0,
            },
        ];
        // The region runs over A's and B's boundary; B goes to the end.
        assert!(move_section(&mut p, 1, 6));
        let mut spans: Vec<(f32, f32, u8)> = p.tracks[0]
            .regions
            .iter()
            .map(|r| (r.start_bar, r.len_bars, r.notes[0].pitch))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(spans, vec![(2.0, 1.0, 60), (5.0, 1.0, 62)]);
    }

    #[test]
    fn a_looped_region_over_a_boundary_is_unrolled() {
        let mut p = song();
        p.tracks[0].regions.truncate(1);
        p.tracks[0].regions[0].len_bars = 1.0;
        // Loops over bars 1 to 5.
        p.tracks[0].regions[0].params.loop_beats = 16.0;
        assert!(move_section(&mut p, 0, 6));
        let mut starts: Vec<f32> = p.tracks[0].regions.iter().map(|r| r.start_bar).collect();
        starts.sort_by(f32::total_cmp);
        assert_eq!(starts, vec![1.0, 2.0, 3.0, 5.0, 6.0]);
        assert!(p.tracks[0]
            .regions
            .iter()
            .all(|r| r.params.loop_beats == 0.0));
    }

    #[test]
    fn signatures_and_tempo_travel_with_their_bars() {
        let mut p = song();
        // B is in 3/4 and faster.
        p.set_signature_from(3, (3, 4));
        p.set_signature_from(5, (4, 4));
        p.tempo_changes = vec![
            crate::model::TempoPoint {
                beat: 8.0,
                bpm: 150.0,
                ramp: false,
            },
            crate::model::TempoPoint {
                beat: 14.0,
                bpm: 120.0,
                ramp: false,
            },
        ];
        p.tempo = 120.0;
        assert!(move_section(&mut p, 1, 0));
        assert_eq!(p.sig, (3, 4));
        assert_eq!(p.signature_of_bar(1), (3, 4));
        assert_eq!(p.signature_of_bar(2), (4, 4));
        assert_eq!(p.tempo, 150.0);
        assert_eq!(p.tempo_at(5.0), 150.0);
        assert_eq!(p.tempo_at(6.5), 120.0, "A keeps its tempo after B");
        assert_eq!(p.tempo_at(100.0), 120.0);
    }
}
