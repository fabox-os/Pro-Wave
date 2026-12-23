//! Crest, the note editor for audio (View > Show Flex Editor): the notes Flex Pitch hears in the
//! selected audio region, drawn as bars on a pitch grid (time across, pitch up). Drag a note up
//! or down to move its pitch by whole semitones; double-click a note to put it on the nearest
//! note of the project's key; right-click it to take its change away.
//!
//! The changes are the region's Flex Pitch moves (`FlexEdit::pitch`, saved with the project). The
//! sound is made from them in the background like every Flex edit (see `flex_edit.rs`), so
//! playback plays the made file and nothing new runs on the audio thread; while a note is being
//! dragged the sound is made once it is let go, not for every position on the way there.
use crate::flex_edit::{self, FlexEdit};
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;
use egui::{pos2, vec2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};
use prowave_engine::{DetectedNote, FlexMode, PitchShift};
use std::path::PathBuf;

/// The height of one semitone on the grid, in points.
const ROW_H: f32 = 14.0;
/// The width of the grid, in points.
const WIDTH: f32 = 720.0;
/// Two times this close (seconds) are the same moment.
const SAME: f64 = 1e-6;
/// Semitones shown above and below the notes.
const MARGIN: i32 = 3;

/// The notes found for one region.
struct Heard {
    track: usize,
    region: usize,
    /// The recording they were found in, to check it is still the same region.
    path: PathBuf,
    /// Detected boundaries are in source time, independent of marker edits.
    result: Result<Vec<DetectedNote>, String>,
}

#[derive(Clone, Copy)]
pub(crate) struct NoteDrag {
    /// The widget being dragged, as the interface numbers it.
    id: u64,
    y: f32,
    pitch: f32,
}

impl NoteDrag {
    fn pitch_at(&self, y: f32) -> f32 {
        self.pitch + ((self.y - y) / ROW_H).round()
    }
}

/// The note editor's state.
#[derive(Default)]
pub struct CrestState {
    pub open: bool,
    heard: Option<Heard>,
    /// A note is being dragged.
    drag: Option<NoteDrag>,
}

impl CrestState {
    /// Stores the selected region's completed analysis for the Flex Pitch editor.
    pub fn set_notes(
        &mut self,
        track: usize,
        region: usize,
        path: PathBuf,
        result: Result<Vec<DetectedNote>, String>,
    ) {
        self.heard = Some(Heard {
            track,
            region,
            path,
            result,
        });
    }

    /// Whether Crest is holding a note drag and Flex rendering should wait.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Lends the drag in progress to the Audio Track Editor's grid and takes it back.
    pub(crate) fn take_drag(&mut self) -> Option<NoteDrag> {
        self.drag.take()
    }

    pub(crate) fn put_drag(&mut self, drag: Option<NoteDrag>) {
        self.drag = drag;
    }

    /// The analysis of region `(t, r)` of the recording at `path`, when it is done.
    pub(crate) fn notes_of(
        &self,
        at: (usize, usize),
        path: &std::path::Path,
    ) -> Option<&Result<Vec<DetectedNote>, String>> {
        self.heard_for(at, path).map(|h| &h.result)
    }

    fn heard_for(&self, (t, r): (usize, usize), path: &std::path::Path) -> Option<&Heard> {
        self.heard
            .as_ref()
            .filter(|h| (h.track, h.region) == (t, r) && h.path == path)
    }
}

pub(crate) fn request_notes(p: &Project, s: &mut UiState, (t, r): (usize, usize)) {
    if let Some(a) = flex_edit::audio_of(p, t, r) {
        if s.crest
            .heard_for((t, r), flex_edit::recording_path(a))
            .is_none()
        {
            flex_edit::start(p, s, t, r, flex_edit::Command::FindNotes);
        }
    }
}

/// Maps cached source boundaries into the result time used by Flex Pitch edits.
pub(crate) fn placed_notes(notes: &[DetectedNote], edit: Option<&FlexEdit>) -> Vec<DetectedNote> {
    let place = |src| edit.map_or(src, |f| f.place_of(src));
    notes
        .iter()
        .map(|n| DetectedNote {
            start: place(n.start),
            end: place(n.end),
            ..*n
        })
        .collect()
}

/// The region the editor works on: the selected region, when it is audio.
fn target(p: &Project, s: &UiState) -> Option<(usize, usize)> {
    let (t, r) = s.tracks.selected?;
    p.tracks.get(t)?.regions.get(r)?.audio.as_ref()?;
    Some((t, r))
}

/// View > Show Flex Editor: opens or closes the window; opening finds the notes of the selected
/// audio region.
pub fn toggle(p: &Project, s: &mut UiState) {
    if s.crest.open {
        s.crest.open = false;
        s.crest.drag = None;
        return;
    }
    s.crest.open = true;
    if let Some(tgt) = target(p, s) {
        request_notes(p, s, tgt);
    }
}

/// Whether the menu entry can be chosen: an audio region is selected.
pub fn can_open(p: &Project, s: &UiState) -> bool {
    s.crest.open || target(p, s).is_some()
}

/// The semitones the changes in `pitch` move `note` by (none: 0).
pub(crate) fn shift_of(pitch: &[PitchShift], note: &DetectedNote) -> f32 {
    pitch
        .iter()
        .find(|x| (x.start - note.start).abs() < SAME && (x.end - note.end).abs() < SAME)
        .map_or(0.0, |x| x.semitones)
}

/// Sets the change of `note` to `semitones`: a change that is none is taken away.
fn set_shift(pitch: &mut Vec<PitchShift>, note: &DetectedNote, semitones: f32) {
    pitch.retain(|x| !((x.start - note.start).abs() < SAME && (x.end - note.end).abs() < SAME));
    if semitones.abs() > 0.01 {
        pitch.push(PitchShift {
            start: note.start,
            end: note.end,
            semitones,
        });
        pitch.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
}

/// The pitch of `note` with the change in `pitch`.
pub(crate) fn pitch_now(pitch: &[PitchShift], note: &DetectedNote) -> f32 {
    note.pitch + shift_of(pitch, note)
}

/// Puts the change of `note` of region `(t, r)` at `semitones`, making the region's Flex edit
/// first when it has none. Returns whether anything changed.
pub(crate) fn apply(
    p: &mut Project,
    (t, r): (usize, usize),
    note: &DetectedNote,
    semitones: f32,
) -> bool {
    let mode = p
        .tracks
        .get(t)
        .and_then(|x| x.regions.get(r))
        .and_then(|x| x.audio.as_ref())
        .and_then(|a| a.flex.as_ref())
        .map_or(FlexMode::Monophonic, |f| f.mode);
    crate::flex_edit::set_mode(p, t, r, mode);
    let Some(f) = p
        .tracks
        .get_mut(t)
        .and_then(|x| x.regions.get_mut(r))
        .and_then(|x| x.audio.as_mut())
        .and_then(|a| a.flex.as_mut())
    else {
        return false;
    };
    let before = shift_of(&f.pitch, note);
    if (before - semitones).abs() < 1e-4 {
        return false;
    }
    set_shift(&mut f.pitch, note, semitones);
    true
}

/// The name of MIDI note `m` (60 is C3, as in the Piano Roll).
pub(crate) fn note_name(m: i32) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[m.rem_euclid(12) as usize],
        m.div_euclid(12) - 2
    )
}

/// Once per frame: draws the window while it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.crest.open {
        return;
    }
    let tgt = target(p, s);
    if let Some(tgt) = tgt {
        request_notes(p, s, tgt);
    }
    let mut drag = s.crest.drag.take();
    let was_dragging = drag.is_some();
    let mut open = true;
    egui::Window::new("Crest")
        .id(egui::Id::unique("crest_window"))
        .open(&mut open)
        .default_width(WIDTH + 40.0)
        .show(ctx, |ui| {
            let Some((t, r)) = tgt else {
                ui.label(tr("Flex: this region has no recorded audio"));
                return;
            };
            let Some(a) = flex_edit::audio_of(p, t, r) else {
                return;
            };
            let path = flex_edit::recording_path(a);
            let notes = match s.crest.heard_for((t, r), path).map(|h| &h.result) {
                Some(Ok(notes)) => placed_notes(notes, a.flex.as_ref()),
                Some(Err(e)) => {
                    ui.label(trf("Flex: {}", &[e]));
                    return;
                }
                None => {
                    ui.label(tr("Flex: analysing…"));
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                    return;
                }
            };
            let pitch = a.flex.as_ref().map(|f| f.pitch.clone()).unwrap_or_default();
            let scope = ui.make_persistent_id(((t, r), path));
            let changed = ui
                .push_id(scope, |ui| {
                    canvas(ui, p, &mut drag, (t, r), &notes, &pitch, WIDTH, &mut None)
                })
                .inner;
            s.crest.drag = drag.take();
            if changed {
                p.song_rev += 1;
            }
        });
    if !open {
        s.crest.open = false;
        s.crest.drag = None;
    }
    if was_dragging && !s.crest.dragging() {
        ctx.request_repaint();
    }
}

/// The grid and the notes, `width` wide; a note clicked or dragged becomes `selected`.
/// Returns whether a change was made.
#[allow(clippy::too_many_arguments)]
pub(crate) fn canvas(
    ui: &mut egui::Ui,
    p: &mut Project,
    drag: &mut Option<NoteDrag>,
    tgt: (usize, usize),
    notes: &[DetectedNote],
    pitch: &[PitchShift],
    width: f32,
    selected: &mut Option<usize>,
) -> bool {
    let previous_drag = drag.take();
    if notes.is_empty() {
        ui.label(tr("no notes with a clear pitch found"));
        return false;
    }
    let end = notes.iter().map(|n| n.end).fold(0.0, f64::max).max(1.0);
    let (lo, hi) = notes.iter().fold((f32::MAX, f32::MIN), |(lo, hi), n| {
        let m = pitch_now(pitch, n).min(n.pitch);
        let x = pitch_now(pitch, n).max(n.pitch);
        (lo.min(m), hi.max(x))
    });
    let (low, high) = (lo.floor() as i32 - MARGIN, hi.ceil() as i32 + MARGIN);
    let rows = (high - low + 1) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(width, rows * ROW_H), Sense::hover());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 2.0, Color32::from_gray(0x22));
    let y_of = |m: f32| rect.bottom() - (m - low as f32 + 0.5) * ROW_H;
    let x_of = |t: f64| rect.left() + (t / end) as f32 * rect.width();
    for m in low..=high {
        let y = rect.bottom() - (m - low) as f32 * ROW_H;
        let black = matches!(m.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
        if black {
            g.rect_filled(
                Rect::from_min_max(pos2(rect.left(), y - ROW_H), pos2(rect.right(), y)),
                0.0,
                Color32::from_black_alpha(40),
            );
        }
        g.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, Color32::from_white_alpha(10)),
        );
        if m.rem_euclid(12) == 0 {
            g.text(
                pos2(rect.left() + 3.0, y - ROW_H / 2.0),
                egui::Align2::LEFT_CENTER,
                note_name(m),
                FontId::monospace(10.0),
                Color32::from_gray(0x90),
            );
        }
    }
    let fifths = crate::score::fifths(p.key);
    let mut changed = false;
    for (i, n) in notes.iter().enumerate() {
        let now = pitch_now(pitch, n);
        let r = Rect::from_min_max(
            pos2(x_of(n.start), y_of(now) - ROW_H * 0.4),
            pos2(
                x_of(n.end).max(x_of(n.start) + 3.0),
                y_of(now) + ROW_H * 0.4,
            ),
        );
        if (now - n.pitch).abs() > 0.01 {
            // Where it was, as a faint outline.
            let was = Rect::from_min_max(
                pos2(r.left(), y_of(n.pitch) - ROW_H * 0.4),
                pos2(r.right(), y_of(n.pitch) + ROW_H * 0.4),
            );
            g.rect_stroke(
                was,
                2.0,
                Stroke::new(1.0, Color32::from_white_alpha(60)),
                StrokeKind::Inside,
            );
        }
        let resp = ui.interact(
            r,
            ui.make_persistent_id(("crest_note", i)),
            Sense::click_and_drag(),
        );
        let shade = 0.5 + 0.5 * n.level.clamp(0.0, 1.0);
        let colour = Color32::from_rgb(
            (90.0 * shade) as u8,
            (170.0 * shade) as u8,
            (255.0 * shade) as u8,
        );
        g.rect_filled(
            r,
            2.0,
            if resp.hovered() {
                colour.gamma_multiply(1.25)
            } else {
                colour
            },
        );
        if resp.clicked() || resp.drag_started() {
            *selected = Some(i);
        }
        if *selected == Some(i) {
            g.rect_stroke(
                r,
                2.0,
                Stroke::new(1.5, Color32::WHITE),
                StrokeKind::Outside,
            );
        }
        if resp.dragged() {
            let baseline = if resp.drag_started() {
                ui.input(|input| input.pointer.press_origin())
                    .map(|pt| NoteDrag {
                        id: resp.id.value(),
                        y: pt.y,
                        pitch: now,
                    })
            } else {
                previous_drag
                    .as_ref()
                    .filter(|d| d.id == resp.id.value())
                    .copied()
            };
            if let (Some(baseline), Some(pt)) = (baseline, resp.interact_pointer_pos()) {
                changed |= apply(p, tgt, n, baseline.pitch_at(pt.y) - n.pitch);
                *drag = Some(baseline);
            }
        }
        if resp.double_clicked() {
            // Snap from the displayed pitch, including any earlier move.
            let to = crate::flex_edit::nearest_in_key(now, fifths);
            changed |= apply(p, tgt, n, to - n.pitch);
        }
        if resp.secondary_clicked() {
            changed |= apply(p, tgt, n, 0.0);
        }
    }
    ui.label(trf("Notes: {}", &[&notes.len()]));
    changed
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{AudioRegion, TrackKind};

    fn note(start: f64, end: f64, pitch: f32) -> DetectedNote {
        DetectedNote {
            start,
            end,
            pitch,
            level: 0.8,
        }
    }

    #[test]
    fn a_note_has_one_change_that_is_set_replaced_and_taken_away() {
        let n = note(1.0, 1.5, 60.2);
        let mut pitch = Vec::new();
        assert_eq!(shift_of(&pitch, &n), 0.0);
        set_shift(&mut pitch, &n, 2.0);
        assert_eq!(shift_of(&pitch, &n), 2.0);
        assert!((pitch_now(&pitch, &n) - 62.2).abs() < 1e-5);
        set_shift(&mut pitch, &n, -1.0);
        assert_eq!(pitch.len(), 1, "replaced, not added");
        assert_eq!(shift_of(&pitch, &n), -1.0);
        // Another note's change is not this one's.
        let other = note(2.0, 2.5, 64.0);
        set_shift(&mut pitch, &other, 3.0);
        assert_eq!(pitch.len(), 2);
        assert_eq!(shift_of(&pitch, &n), -1.0);
        assert!(pitch[0].start < pitch[1].start, "kept in time order");
        set_shift(&mut pitch, &n, 0.0);
        assert_eq!(pitch.len(), 1, "a change of none is taken away");
    }

    #[test]
    fn note_names_count_octaves_as_the_piano_roll_does() {
        assert_eq!(note_name(60), "C3");
        assert_eq!(note_name(61), "C#3");
        assert_eq!(note_name(36), "C1");
        assert_eq!(note_name(0), "C-2");
    }

    /// A project with one audio track holding one audio region of a short file.
    fn rig(dir: &std::path::Path) -> (Project, UiState) {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Audio);
        let path = dir.join("a.wav");
        prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 2 * 2], 48_000).unwrap();
        let file = prowave_engine::AudioFile::open(&path).unwrap();
        p.tracks[0].regions.push(crate::model::Region {
            name: "A".into(),
            start_bar: 1.0,
            len_bars: 1.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: Some(AudioRegion {
                file,
                peaks: Default::default(),
                flex: None,
                follow: None,
                start_frame: 0,
                len_frames: None,
            }),
            params: Default::default(),
            generated: None,
            aria: None,
            ..Default::default()
        });
        (p, UiState::new())
    }

    #[test]
    fn moving_a_note_makes_the_flex_edit_and_sets_its_pitch_move() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _) = rig(dir.path());
        let n = note(0.5, 1.0, 60.0);
        assert!(apply(&mut p, (0, 0), &n, 2.0));
        let f = p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert_eq!(f.pitch.len(), 1);
        assert_eq!(f.pitch[0].semitones, 2.0);
        assert_eq!(f.mode, FlexMode::Monophonic);
        // The same move again changes nothing; back to none takes it away.
        assert!(!apply(&mut p, (0, 0), &n, 2.0));
        assert!(apply(&mut p, (0, 0), &n, 0.0));
        assert!(p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap()
            .pitch
            .is_empty());
    }

    #[test]
    fn cached_notes_follow_the_current_marker_map() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = rig(dir.path());
        flex_edit::set_mode(&mut p, 0, 0, FlexMode::Monophonic);
        let a = p.tracks[0].regions[0].audio.as_mut().unwrap();
        let path = flex_edit::recording_path(a).to_path_buf();
        let f = a.flex.as_mut().unwrap();
        let source = [note(0.5, 1.0, 60.0)];
        s.crest.set_notes(0, 0, path.clone(), Ok(source.to_vec()));
        f.markers = flex_edit::markers_from([(1.0, 2.0)]);
        let notes = || {
            s.crest
                .heard_for((0, 0), &path)
                .unwrap()
                .result
                .as_ref()
                .unwrap()
        };
        assert_eq!(placed_notes(notes(), Some(f)), [note(1.0, 2.0, 60.0)]);
        f.markers[0].dst = 3.0;
        assert_eq!(placed_notes(notes(), Some(f)), [note(1.5, 3.0, 60.0)]);
        assert_eq!(placed_notes(notes(), None), source);
    }

    #[test]
    fn stationary_pointer_does_not_keep_moving_the_note_after_grid_growth() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _) = rig(dir.path());
        let n = note(0.2, 0.8, 60.0);
        let mut drag = None;
        let mut harness = crate::ui_test::Harness::new(800.0, 480.0);
        let mut start = egui::Pos2::ZERO;
        harness.settle(|ui| {
            start = ui.cursor().min + vec2(WIDTH * 0.5, ROW_H * (MARGIN as f32 + 0.5));
            canvas(ui, &mut p, &mut drag, (0, 0), &[n], &[], WIDTH, &mut None);
        });
        let mut frame = |ui: &mut egui::Ui| {
            let pitch = flex_edit::audio_of(&p, 0, 0)
                .and_then(|a| a.flex.as_ref())
                .map(|f| f.pitch.clone())
                .unwrap_or_default();
            canvas(
                ui,
                &mut p,
                &mut drag,
                (0, 0),
                &[n],
                &pitch,
                WIDTH,
                &mut None,
            );
        };
        let moved = start - vec2(0.0, ROW_H * 5.0);
        harness.drag(
            &[start, moved, moved, moved],
            egui::PointerButton::Primary,
            &mut frame,
        );
        let f = flex_edit::audio_of(&p, 0, 0)
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert_eq!(shift_of(&f.pitch, &n), 5.0);
        assert!(drag.is_none());
    }

    #[test]
    fn switching_regions_in_an_open_editor_requests_analysis_and_keeps_failure_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = rig(dir.path());
        let mut missing = p.tracks[0].regions[0].clone();
        let path = dir.path().join("missing.wav");
        missing.audio.as_mut().unwrap().file.path = path.clone();
        p.tracks[0].regions.push(missing);
        s.tracks.select_only(0, 0);
        toggle(&p, &mut s);
        assert!(s.flex.busy());

        s.tracks.select_only(0, 1);
        let mut harness = crate::ui_test::Harness::new(900.0, 480.0);
        harness.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while s.flex.busy() {
            flex_edit::poll(&crate::waker::Waker::default(), false, &mut p, &mut s);
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(s.crest.heard_for((0, 1), &path).unwrap().result.is_err());
        harness.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        assert!(!s.flex.busy(), "the failed request was not restarted");
    }

    #[test]
    fn the_editor_works_on_the_selected_audio_region_only() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = rig(dir.path());
        assert!(!can_open(&p, &s), "nothing selected");
        s.tracks.select_only(0, 0);
        assert!(can_open(&p, &s));
        p.add_track(TrackKind::Instrument);
        let ri = p.add_empty_region(1, 1.0).unwrap();
        s.tracks.select_only(1, ri);
        assert!(!can_open(&p, &s), "a MIDI region has no audio");
        s.crest
            .set_notes(0, 0, PathBuf::from("x"), Ok(vec![note(0.0, 1.0, 60.0)]));
        assert!(s.crest.heard.is_some());
    }
}
