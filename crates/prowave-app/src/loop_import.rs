//! Non-destructive tempo and key matching for explicitly tagged browser loops.
//! The tag's beat count is the same quarter-note beat convention used by the browser BPM.
//! No audio analysis guesses a tempo/key for ordinary files or unknown loop metadata.
use crate::{apple_loops::LoopTags, flex_edit::FlexEdit, model::Project};
use prowave_engine::{AudioFile, FlexMode, PitchShift, TempoMap, WarpPoint};

const MAX_BEATS: u32 = 512;
const MAX_SECONDS: f64 = 120.0;
// Limit both decoded and rendered stereo lengths (roughly 46 MiB each).
const MAX_FRAMES: u64 = 5_760_000;
const MIN_RATIO: f64 = 0.5;
const MAX_RATIO: f64 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scale {
    Major,
    Minor,
    Both,
}

fn pitch_class(root: &str) -> Option<i8> {
    let mut chars = root.trim().chars();
    let natural = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let accidental = match chars.next() {
        None => 0,
        Some('#' | '♯') => 1,
        Some('b' | '♭') => -1,
        _ => return None,
    };
    if chars.next().is_some() {
        return None;
    }
    Some((natural + accidental as i8).rem_euclid(12))
}

fn project_key(key: &str) -> Option<(i8, Scale)> {
    if let Some(root) = key.strip_suffix("maj") {
        Some((pitch_class(root)?, Scale::Major))
    } else if let Some(root) = key.strip_suffix("min") {
        Some((pitch_class(root)?, Scale::Minor))
    } else {
        None
    }
}

/// Whole-loop transposition cannot turn major thirds into minor thirds. When the source and
/// destination modes differ, use the relative major/minor, which has the same pitch classes
/// as the project's key signature. Explicitly unknown/non-tonal tags are never guessed.
fn transpose(tags: &LoopTags, key: &str) -> Option<(i8, bool)> {
    let from = pitch_class(&tags.key)?;
    let source = match tags.key_type.trim().to_ascii_lowercase().as_str() {
        "major" => Scale::Major,
        "minor" => Scale::Minor,
        "both" => Scale::Both,
        _ => return None,
    };
    let (to, dest) = project_key(key)?;
    let (target, relative) = match (source, dest) {
        (Scale::Major, Scale::Minor) => (to + 3, true),
        (Scale::Minor, Scale::Major) => (to - 3, true),
        _ => (to, false),
    };
    // Smallest signed shift, with a consistent downward choice at a tritone.
    Some(((target - from + 6).rem_euclid(12) - 6, relative))
}

/// An entirely metadata-based plan. Tempo follows the map at the region's actual position.
/// A known, already-compatible key is Some(0); None means no key match was made.
#[derive(Clone, Debug)]
pub struct Plan {
    pub tempo_matched: bool,
    pub target_beats: Option<u32>,
    pub key_shift: Option<i8>,
    pub relative_key: bool,
    pub target_seconds: f64,
    mode: FlexMode,
    markers: Vec<WarpPoint>,
    pitch: Vec<PitchShift>,
    source_frames: u64,
    sample_rate: u32,
}

impl Plan {
    fn unchanged(file: &AudioFile) -> Self {
        Self {
            tempo_matched: false,
            target_beats: None,
            key_shift: None,
            relative_key: false,
            target_seconds: file.duration_secs(),
            mode: FlexMode::Polyphonic,
            markers: Vec::new(),
            pitch: Vec::new(),
            source_frames: file.frames,
            sample_rate: file.sample_rate,
        }
    }

    pub fn changes_sound(&self) -> bool {
        !self.markers.is_empty() || !self.pitch.is_empty()
    }

    /// Off-thread audition helper. Never apply a complete loop's map to a truncated preview.
    /// Input and output are interleaved stereo frames at the file's native sample rate.
    pub fn render(&self, file: &AudioFile, input: Vec<f32>) -> Vec<f32> {
        if !self.changes_sound()
            || self.source_frames != file.frames
            || self.sample_rate != file.sample_rate
            || file.frames.checked_mul(2) != Some(input.len() as u64)
            || !bounded(file.duration_secs(), file.sample_rate)
            || !bounded(self.target_seconds, file.sample_rate)
        {
            return input;
        }
        let timed = if self.markers.is_empty() {
            input
        } else {
            prowave_engine::warp(&input, file.sample_rate, &self.markers, self.mode)
        };
        if self.pitch.is_empty() {
            timed
        } else {
            prowave_engine::shift_pitch_keeping(&timed, file.sample_rate, &self.pitch, false)
        }
    }
}

fn bounded(seconds: f64, sample_rate: u32) -> bool {
    sample_rate > 0
        && seconds.is_finite()
        && (0.05..=MAX_SECONDS).contains(&seconds)
        && seconds * f64::from(sample_rate) <= MAX_FRAMES as f64
}

pub fn plan_for(
    file: &AudioFile,
    tags: &LoopTags,
    map: &TempoMap,
    origin_beat: f64,
    key: &str,
    match_tempo: bool,
    match_key: bool,
) -> Plan {
    let mut out = Plan::unchanged(file);
    let source = file.duration_secs();
    if !bounded(source, file.sample_rate) || !origin_beat.is_finite() || origin_beat < 0.0 {
        return out;
    }
    let category = tags.category.to_ascii_lowercase();
    if category.contains("drum") || category.contains("percussion") {
        out.mode = FlexMode::Rhythmic;
    }
    if match_tempo {
        if let Some(beats) = tags.beats.filter(|b| (1..=MAX_BEATS).contains(b)) {
            let source_beat = source / f64::from(beats);
            let source_bpm = 60.0 / source_beat;
            // Trust the tagged beat count with measured duration, not a malformed or
            // inconsistent BPM tag. A missing cached BPM is fine if the duration is known.
            let tempo_consistent = tags.tempo.is_none_or(|bpm| {
                bpm.is_finite() && (f64::from(bpm) - source_bpm).abs() <= source_bpm * 0.05
            });
            let start_seconds = map.seconds_at(origin_beat);
            let target = map.seconds_at(origin_beat + f64::from(beats)) - start_seconds;
            if (20.0..=400.0).contains(&source_bpm)
                && tempo_consistent
                && bounded(target, file.sample_rate)
            {
                let frame = 1.0 / f64::from(file.sample_rate);
                let mut points = vec![WarpPoint { src: 0.0, dst: 0.0 }];
                let mut previous = 0.0;
                let mut valid = true;
                for beat in 1..=beats {
                    let seconds = map.seconds_at(origin_beat + f64::from(beat)) - start_seconds;
                    let ratio = (seconds - previous) / source_beat;
                    if !ratio.is_finite() || !(MIN_RATIO..=MAX_RATIO).contains(&ratio) {
                        valid = false;
                        break;
                    }
                    previous = seconds;
                    // Engine Flex leaves the tail after the last interior marker at natural
                    // speed. The final interior point one frame before EOF compensates for that
                    // tail, achieving exactly target seconds instead of dropping an EOF marker.
                    let marker = if beat == beats {
                        WarpPoint {
                            src: source - frame,
                            dst: target - frame,
                        }
                    } else {
                        WarpPoint {
                            src: source_beat * f64::from(beat),
                            dst: seconds,
                        }
                    };
                    if marker.src - points.last().unwrap().src <= 0.001
                        || marker.dst - points.last().unwrap().dst <= 0.001
                    {
                        valid = false;
                        break;
                    }
                    // Remove collinear intermediate points: a constant-tempo loop only
                    // requires one end marker instead of independently stretching every beat.
                    if points.len() >= 2 {
                        let a = points[points.len() - 2];
                        let b = points[points.len() - 1];
                        let expected =
                            a.dst + (marker.dst - a.dst) * (b.src - a.src) / (marker.src - a.src);
                        if (expected - b.dst).abs() <= frame / 2.0 {
                            points.pop();
                        }
                    }
                    points.push(marker);
                }
                if valid {
                    out.tempo_matched = true;
                    out.target_beats = Some(beats);
                    out.target_seconds = target;
                    if points.iter().any(|m| (m.src - m.dst).abs() > frame / 2.0) {
                        out.markers = points.into_iter().skip(1).collect();
                    }
                }
            }
        }
    }
    if match_key {
        if let Some((shift, relative)) = transpose(tags, key) {
            out.key_shift = Some(shift);
            out.relative_key = relative;
            if shift != 0 {
                out.pitch.push(PitchShift {
                    start: 0.0,
                    end: out.target_seconds,
                    semitones: f32::from(shift),
                });
            }
        }
    }
    out
}

pub fn plan(
    file: &AudioFile,
    tags: &LoopTags,
    project: &Project,
    origin_beat: f64,
    match_tempo: bool,
    match_key: bool,
) -> Plan {
    plan_for(
        file,
        tags,
        &project.tempo_map(),
        origin_beat,
        project.key,
        match_tempo,
        match_key,
    )
}

/// Apply only to the whole, unedited region just created by the normal browser import.
/// Existing Flex edits and split regions remain untouched. Its original file is retained
/// for save/reopen, Undo, and Remove Flex; the existing renderer makes the new sound off-thread.
pub fn adapt_region(
    project: &mut Project,
    track: usize,
    region: usize,
    tags: &LoopTags,
    match_tempo: bool,
    match_key: bool,
) -> Option<Plan> {
    let r = project.tracks.get(track)?.regions.get(region)?;
    let a = r.audio.as_ref()?;
    if a.flex.is_some() || a.plays_part() {
        return None;
    }
    let origin = project.region_start_beats(r);
    let plan = plan(&a.file, tags, project, origin, match_tempo, match_key);
    let bars = plan.target_beats.map(|beats| {
        (project.beats_to_bar(origin + f64::from(beats)) - (f64::from(r.start_bar) - 1.0)) as f32
    });
    let r = &mut project.tracks[track].regions[region];
    if let Some(bars) = bars.filter(|x| x.is_finite() && *x > 0.0) {
        r.len_bars = bars;
    }
    if plan.changes_sound() {
        let a = r.audio.as_mut().unwrap();
        let mut edit = FlexEdit::new(a.file.clone(), plan.mode);
        edit.markers.clone_from(&plan.markers);
        edit.pitch.clone_from(&plan.pitch);
        a.flex = Some(edit);
    }
    if plan.changes_sound() || bars.is_some() {
        project.song_rev = project.song_rev.wrapping_add(1);
    }
    Some(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(seconds: f64) -> AudioFile {
        AudioFile {
            path: "loop.wav".into(),
            sample_rate: 44_100,
            frames: (seconds * 44_100.0).round() as u64,
            channels: 2,
        }
    }
    fn tags(root: &str, scale: &str, beats: u32) -> LoopTags {
        LoopTags {
            key: root.into(),
            key_type: scale.into(),
            beats: Some(beats),
            ..Default::default()
        }
    }

    #[test]
    fn pitch_classes_and_modes_never_guess_unknown_key() {
        for (root, pc) in [
            ("C", 0),
            ("B#", 0),
            ("D♭", 1),
            ("C#", 1),
            ("Eb", 3),
            ("F♯", 6),
            ("Cb", 11),
        ] {
            assert_eq!(pitch_class(root), Some(pc));
        }
        assert_eq!(pitch_class("H"), None);
        assert_eq!(pitch_class("C##"), None);
        assert_eq!(transpose(&tags("Bb", "major", 4), "Cmaj"), Some((2, false)));
        assert_eq!(transpose(&tags("C", "major", 4), "Amin"), Some((0, true)));
        assert_eq!(transpose(&tags("A", "minor", 4), "Dmaj"), Some((2, true)));
        assert_eq!(transpose(&tags("B", "both", 4), "Cmin"), Some((1, false)));
        assert_eq!(transpose(&tags("C", "unknown", 4), "Dmaj"), None);
        assert_eq!(transpose(&tags("", "major", 4), "Dmaj"), None);
        assert_eq!(transpose(&tags("C", "major", 4), "unknown"), None);
    }

    #[test]
    fn tempo_map_and_meter_place_tagged_beats_at_actual_origin() {
        let mut p = Project::empty();
        p.tempo = 120.0;
        p.add_tempo_change(4.0, 60.0);
        let file = file(4.0);
        let plan = plan(&file, &tags("C", "major", 8), &p, 0.0, true, false);
        assert_eq!(plan.target_beats, Some(8));
        assert!((plan.target_seconds - 6.0).abs() < 0.0001);
        assert!(plan
            .markers
            .iter()
            .any(|m| (m.src - 2.0).abs() < 0.0001 && (m.dst - 2.0).abs() < 0.0001));
        let input = vec![0.0; file.frames as usize * 2];
        let timed = plan.render(&file, input);
        assert_eq!(timed.len(), 6 * 44_100 * 2);
        // Starting after the change means eight seconds, not the initial project BPM.
        let later = super::plan(&file, &tags("C", "major", 8), &p, 4.0, true, false);
        assert!((later.target_seconds - 8.0).abs() < 0.0001);
    }

    #[test]
    fn unknown_invalid_extreme_and_truncated_preview_are_unchanged() {
        let p = Project::empty();
        let file = file(4.0);
        let unknown = plan(&file, &LoopTags::default(), &p, 0.0, true, true);
        assert!(!unknown.changes_sound());
        assert_eq!(unknown.target_beats, None);
        assert_eq!(unknown.key_shift, None);
        let invalid = plan(&file, &tags("C", "major", 5000), &p, 0.0, true, false);
        assert!(!invalid.changes_sound());
        let extreme = plan(&file, &tags("C", "major", 1), &p, 0.0, true, false);
        assert!(!extreme.changes_sound());
        let mut p = Project::empty();
        p.tempo = 90.0;
        let matched = plan(&file, &tags("C", "major", 8), &p, 0.0, true, false);
        assert!(matched.changes_sound());
        let excerpt = vec![0.1; 200];
        assert_eq!(matched.render(&file, excerpt.clone()), excerpt);
    }

    #[test]
    fn adapted_region_saves_original_and_flex_and_can_be_undone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("loop.wav");
        // Silent, synthetic test fixture (no external or protected musical material).
        prowave_engine::write_wav(&path, &vec![0.0; 44_100 * 4 * 2], 44_100).unwrap();
        let mut p = Project::empty();
        p.tempo = 90.0;
        p.sig = (3, 4);
        p.key = "Dmaj";
        let ctx = egui::Context::default();
        crate::import::import_audio(&mut p, &path, &ctx).unwrap();
        let track = p.selected_track;
        let mut history = crate::undo::History::new(&p);
        let original_len = p.tracks[track].regions[0].len_bars;
        let adjusted = adapt_region(&mut p, track, 0, &tags("C", "major", 8), true, true).unwrap();
        assert_eq!(adjusted.target_beats, Some(8));
        assert_eq!(adjusted.key_shift, Some(2));
        let r = &p.tracks[track].regions[0];
        assert!((r.len_bars - 8.0 / 3.0).abs() < 0.0001);
        let f = r.audio.as_ref().unwrap().flex.as_ref().unwrap();
        assert_eq!(f.original.path, path);
        assert!((f.length() - adjusted.target_seconds).abs() < 0.0001);
        let (doc, media) = crate::project_io::to_doc(&p);
        assert_eq!(media[0].source, path);
        let saved = doc.tracks[track].regions[0].flex.as_ref().unwrap();
        assert!(!saved.markers.is_empty());
        assert_eq!(saved.pitch[0].semitones, 2.0);
        let (mut reopened, warnings) =
            crate::project_io::from_doc_by(&doc, &|_| path.clone(), &ctx);
        assert!(warnings.is_empty(), "{warnings:?}");
        let reread = reopened.tracks[track].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert_eq!(reread.original.path, path);
        assert!((reread.length() - adjusted.target_seconds).abs() < 0.0001);
        crate::flex_edit::remove(&mut reopened, track, 0, &ctx);
        let original = &reopened.tracks[track].regions[0];
        assert!((original.len_bars - original_len).abs() < 0.0001);
        assert_eq!(original.audio.as_ref().unwrap().file.path, path);
        assert!(original.audio.as_ref().unwrap().flex.is_none());
        history.record(&p);
        assert!(history.undo(&mut p));
        let r = &p.tracks[track].regions[0];
        assert_eq!(r.len_bars, original_len);
        assert!(r.audio.as_ref().unwrap().flex.is_none());
    }
}
