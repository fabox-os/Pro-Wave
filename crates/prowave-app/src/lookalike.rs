//! Lookalike (Edit > Select Similar Regions, Select Equal Regions, Select Same Colored Regions):
//! each one takes the selected regions as its models and selects every region of every track
//! that matches one of them. The models stay selected and the first of them stays the primary
//! one.
//!
//! What matches:
//! - **Similar:** the same kind of region, audio or MIDI (Pattern and Drummer regions are MIDI
//!   regions).
//! - **Equal:** a MIDI region with the same notes and controller events and the same length; an
//!   audio region that plays the same part of the same file (the same file, the same start in
//!   it, the same length).
//! - **Same Colored:** the same colour as drawn: its own, or else its track's.
//!
//! The selection is not part of the project, so none of these makes an undo step.
use crate::model::{Project, Region};
use crate::tracks_area::TracksView;
use crate::UiState;

/// The entries run here.
#[cfg(test)]
const LABELS: &[&str] = &[
    "Select Similar Regions",
    "Select Equal Regions",
    "Select Same Colored Regions",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Match {
    Similar,
    Equal,
    Colored,
}

fn match_of(label: &str) -> Option<Match> {
    match label {
        "Select Similar Regions" => Some(Match::Similar),
        "Select Equal Regions" => Some(Match::Equal),
        "Select Same Colored Regions" => Some(Match::Colored),
        _ => None,
    }
}

/// The selected regions that are there.
fn models(p: &Project, v: &TracksView) -> Vec<(usize, usize)> {
    v.selection()
        .into_iter()
        .filter(|&(t, r)| p.tracks.get(t).is_some_and(|x| r < x.regions.len()))
        .collect()
}

/// Whether the entry can be chosen now (a region is selected); `None` when it is not one of
/// these.
pub(crate) fn enabled(label: &str, p: &Project, s: &UiState) -> Option<bool> {
    match_of(label)?;
    Some(!models(p, &s.tracks).is_empty())
}

/// Lengths within this are the same.
const EPS: f32 = 1e-6;

/// Whether two regions have the same content.
fn equal(a: &Region, b: &Region) -> bool {
    if (a.len_bars - b.len_bars).abs() > EPS {
        return false;
    }
    match (&a.audio, &b.audio) {
        (Some(x), Some(y)) => {
            x.file.path == y.file.path
                && x.start_frame == y.start_frame
                && x.len_frames == y.len_frames
        }
        (None, None) => a.notes == b.notes && a.controls == b.controls,
        _ => false,
    }
}

/// Whether region `(t, r)` matches the model `(mt, mr)`.
fn matches(p: &Project, how: Match, (mt, mr): (usize, usize), (t, r): (usize, usize)) -> bool {
    let (mtrack, track) = (&p.tracks[mt], &p.tracks[t]);
    let (m, x) = (&mtrack.regions[mr], &track.regions[r]);
    match how {
        Match::Similar => m.audio.is_some() == x.audio.is_some(),
        Match::Equal => equal(m, x),
        Match::Colored => {
            m.params.color.unwrap_or(mtrack.color) == x.params.color.unwrap_or(track.color)
        }
    }
}

/// The regions `how` selects: the models first (the primary one first of all), then every
/// region that matches one of them, in track and region order.
fn picked(p: &Project, v: &TracksView, how: Match) -> Vec<(usize, usize)> {
    let models = models(p, v);
    let mut out = models.clone();
    if let Some(primary) = v.selected.filter(|x| models.contains(x)) {
        out.retain(|x| *x != primary);
        out.insert(0, primary);
    }
    for t in 0..p.tracks.len() {
        for r in 0..p.tracks[t].regions.len() {
            if !out.contains(&(t, r)) && models.iter().any(|&m| matches(p, how, m, (t, r))) {
                out.push((t, r));
            }
        }
    }
    out
}

/// Runs `label` if it is one of these; returns whether it was.
pub(crate) fn apply(label: &str, p: &mut Project, s: &mut UiState) -> bool {
    let Some(how) = match_of(label) else {
        return false;
    };
    let sel = picked(p, &s.tracks, how);
    if !sel.is_empty() {
        s.tracks.select_many(&sel);
    }
    true
}

/// Whether `label` is one of the entries run here.
#[cfg(test)]
fn handles(label: &str) -> bool {
    LABELS.contains(&label)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{Note, TrackKind};

    fn note(pitch: u8, start: f32) -> Note {
        Note {
            start,
            len: 0.5,
            pitch,
            vel: 100,
        }
    }

    /// Track 0 (MIDI): "M1" and "M2" with the same notes and length, "M3" with other notes,
    /// "M4" with M1's notes but longer. Track 1 (audio): "A1" and "A2" playing the same part of
    /// a.wav, "A3" a later part of it, "B1" b.wav.
    fn rig(dir: &std::path::Path) -> (Project, UiState) {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_track(TrackKind::Audio);
        p.add_track(TrackKind::Instrument);
        let notes = vec![note(60, 0.0), note(64, 1.0)];
        let midi = |name: &str, bar: f32, len: f32, notes: &[Note]| {
            let mut r = region(name, bar, len);
            r.notes = notes.to_vec();
            r
        };
        p.tracks[0].regions = vec![
            midi("M1", 1.0, 1.0, &notes),
            midi("M2", 5.0, 1.0, &notes),
            midi("M3", 9.0, 1.0, &[note(62, 0.0)]),
            midi("M4", 13.0, 2.0, &notes),
        ];
        let file = |name: &str| {
            let path = dir.join(name);
            prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 2 * 4], 48_000).unwrap();
            prowave_engine::AudioFile::open(&path).unwrap()
        };
        let (a, b) = (file("a.wav"), file("b.wav"));
        let audio = |name: &str, bar: f32, f: &prowave_engine::AudioFile, start: u64| {
            let mut r = region(name, bar, 1.0);
            r.audio = Some(crate::model::AudioRegion {
                file: f.clone(),
                peaks: Default::default(),
                flex: None,
                start_frame: start,
                len_frames: None,
            });
            r
        };
        p.tracks[1].regions = vec![
            audio("A1", 1.0, &a, 0),
            audio("A2", 3.0, &a, 0),
            audio("A3", 5.0, &a, 96_000),
            audio("B1", 7.0, &b, 0),
        ];
        (p, UiState::new())
    }

    fn region(name: &str, bar: f32, len: f32) -> Region {
        Region {
            name: name.into(),
            start_bar: bar,
            len_bars: len,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: crate::model::RegionParams::default(),
            generated: None,
            aria: None,
        }
    }

    fn names(p: &Project, s: &UiState) -> Vec<String> {
        let mut out: Vec<String> = s
            .tracks
            .selection()
            .into_iter()
            .map(|(t, r)| p.tracks[t].regions[r].name.clone())
            .collect();
        out.sort();
        out
    }

    #[test]
    fn equal_selects_the_regions_with_the_same_content() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = rig(dir.path());
        assert!(
            !enabled("Select Equal Regions", &p, &s).unwrap(),
            "nothing selected"
        );
        // M1: the same notes and length (M2); not M3 (other notes) or M4 (longer).
        s.tracks.select_only(0, 0);
        assert!(enabled("Select Equal Regions", &p, &s).unwrap());
        assert!(apply("Select Equal Regions", &mut p, &mut s));
        assert_eq!(names(&p, &s), vec!["M1", "M2"]);
        assert_eq!(s.tracks.selected, Some((0, 0)), "the model stays primary");
        // A2: the same part of the same file (A1); not A3 (later in it) or B1 (another file).
        s.tracks.select_only(1, 1);
        apply("Select Equal Regions", &mut p, &mut s);
        assert_eq!(names(&p, &s), vec!["A1", "A2"]);
        assert_eq!(s.tracks.selected, Some((1, 1)));
        // Two models: the regions equal to either.
        s.tracks.select_many(&[(0, 2), (1, 3)]);
        apply("Select Equal Regions", &mut p, &mut s);
        assert_eq!(names(&p, &s), vec!["B1", "M3"]);
    }

    #[test]
    fn similar_selects_the_regions_of_the_same_kind() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = rig(dir.path());
        s.tracks.select_only(0, 2);
        apply("Select Similar Regions", &mut p, &mut s);
        assert_eq!(names(&p, &s), vec!["M1", "M2", "M3", "M4"]);
        s.tracks.select_only(1, 3);
        apply("Select Similar Regions", &mut p, &mut s);
        assert_eq!(names(&p, &s), vec!["A1", "A2", "A3", "B1"]);
    }

    #[test]
    fn same_colored_selects_the_regions_of_the_tracks_with_the_same_colour() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = rig(dir.path());
        p.tracks[0].color = egui::Color32::from_rgb(200, 90, 30);
        p.tracks[1].color = egui::Color32::from_rgb(30, 120, 200);
        p.tracks[2].color = egui::Color32::from_rgb(200, 90, 30);
        p.tracks[2].regions = vec![region("N1", 1.0, 1.0)];
        s.tracks.select_only(0, 2);
        apply("Select Same Colored Regions", &mut p, &mut s);
        assert_eq!(names(&p, &s), vec!["M1", "M2", "M3", "M4", "N1"]);
        s.tracks.select_only(1, 0);
        apply("Select Same Colored Regions", &mut p, &mut s);
        assert_eq!(names(&p, &s), vec!["A1", "A2", "A3", "B1"]);
    }

    #[test]
    fn they_are_menu_entries_and_make_no_undo_step() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = rig(dir.path());
        for label in LABELS {
            assert!(handles(label));
            assert!(crate::menus::all_entries().contains(label), "{label}");
        }
        assert!(!apply("Select All", &mut p, &mut s), "not one of these");
        s.tracks.select_only(0, 0);
        let mut history = crate::undo::History::new(&p);
        crate::menus::apply("Select Equal Regions", &mut p, &mut s);
        assert_eq!(names(&p, &s), vec!["M1", "M2"]);
        assert!(!history.record(&p));
    }
}
